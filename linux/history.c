/* Only an explicit opt-in creates this private store. No thumbnail files,
 * directory watcher or long-lived lock. As with ordinary exports, protect
 * the account itself and choose a trusted local, non-synchronized directory. */
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "kz.h"
#include <gtk/gtk.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>

enum { MAX_SCAN=512 };
#define MAX_BYTES (512LL << 20)
#define MAX_AGE (30LL * 86400 * G_USEC_PER_SEC)

typedef struct {
    char name[80];
    char label[96];
    gint64 time;
    struct stat id;
} Entry;

typedef struct {
    int fd;
    char prefix[48];
    char *dir;
    int count;
    Entry items[MAX_SCAN];
} Store;

static void release(Store *store) {
    if(store->fd>=0) close(store->fd);
    g_free(store->dir);
}
G_DEFINE_AUTO_CLEANUP_CLEAR_FUNC(Store,release)

static char *location(void) {
    const char *base=g_getenv("XDG_DATA_HOME");
    if(base && g_path_is_absolute(base))
        return g_build_filename(base,"kirizen","history",NULL);
    return g_build_filename(g_get_home_dir(),".local","share","kirizen","history",NULL);
}

static int ordinary(const struct stat *st) {
    return S_ISREG(st->st_mode) && st->st_uid==geteuid() &&
           st->st_nlink==1 && !(st->st_mode&0077);
}

/* Never adopt an existing unmarked store. The marker is a namespace token,
 * not a credential. The containing folder is locked between Kirizen peers. */
static int identify(Store *s,int fresh) {
    int fd=openat(s->fd,".kirizen-v1",O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC|
                  (fresh ? O_WRONLY|O_CREAT|O_EXCL : O_RDONLY),0600);
    if(fd<0) return -1;
    struct stat st;
    char token[37]={0};
    int ok=!fstat(fd,&st) && ordinary(&st);
    if(ok && fresh) {
        g_autofree char *uuid=g_uuid_string_random();
        memcpy(token,uuid,36);
        ok=write(fd,token,36)==36 && !fsync(fd);
    } else if(ok) {
        ok=st.st_size==36 && read(fd,token,36)==36 && g_uuid_string_is_valid(token);
    }
    if(close(fd) || !ok) return -1;
    g_snprintf(s->prefix,sizeof s->prefix,"kz-%s-",token);
    return 0;
}

/* Returns 1 for an absent store when opening read-only. */
static int acquire(Store *s,int create) {
    s->dir=location();
    if(!g_path_is_absolute(s->dir)) return -1;
    g_auto(GStrv) parts=g_strsplit(s->dir,"/",-1);
    int mode=O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC|O_RDONLY;
    s->fd=open("/",mode);
    if(s->fd<0) return -1;
    int fresh=0;
    for(int i=0;parts[i];i++) {
        if(!parts[i][0]) continue;
        if(!strcmp(parts[i],".") || !strcmp(parts[i],"..")) return -1;
        if(create) {
            fresh=!mkdirat(s->fd,parts[i],0700);
            if(!fresh && errno!=EEXIST) return -1;
        }
        int next=openat(s->fd,parts[i],mode);
        if(next<0) return !create && errno==ENOENT ? 1 : -1;
        close(s->fd);
        s->fd=next;
        struct stat st;
        // Even a mode 0755 ancestor can be replaced by its owner. Accept
        // private user directories and operating-system-owned parents.
        if(fstat(next,&st) || (st.st_uid!=geteuid() && st.st_uid!=0)) return -1;
        if(!parts[i+1] && (st.st_uid!=geteuid() || (st.st_mode&0077))) return -1;
        if((st.st_mode&0022) && !(st.st_mode&S_ISVTX)) return -1;
    }
    if(flock(s->fd,LOCK_EX|LOCK_NB)) return -1;
    return identify(s,fresh);
}

/* A document import/export enters Rust by absolute path. Reject a moved
 * store rather than accepting a successful operation on a different folder.
 * The account still must trust concurrent writers and mount points. */
static int current_store(const Store *s) {
    struct stat pinned, named;
    return !fstat(s->fd,&pinned) && !lstat(s->dir,&named) &&
           pinned.st_dev==named.st_dev && pinned.st_ino==named.st_ino &&
           named.st_uid==geteuid() && !(named.st_mode&0077);
}

static int same_file(const Entry *e,const struct stat *st) {
    return ordinary(st) && st->st_dev==e->id.st_dev && st->st_ino==e->id.st_ino &&
           st->st_ctim.tv_sec==e->id.st_ctim.tv_sec && st->st_ctim.tv_nsec==e->id.st_ctim.tv_nsec;
}

static int matches(const Store *s,const Entry *e) {
    struct stat st;
    return g_str_has_prefix(e->name,s->prefix) &&
           !fstatat(s->fd,e->name,&st,AT_SYMLINK_NOFOLLOW) && same_file(e,&st);
}

static int remove_entry(const Store *s,const Entry *e) {
    return matches(s,e) ? unlinkat(s->fd,e->name,0) : -1;
}

static int newest(const void *a,const void *b) {
    return strcmp(((const Entry *)b)->name,((const Entry *)a)->name);
}

static int scan(Store *s,int prune) {
    int fd=openat(s->fd,".",O_DIRECTORY|O_RDONLY|O_CLOEXEC);
    if(fd<0) return -1;
    DIR *dir=fdopendir(fd);
    if(!dir) {close(fd);return -1;}
    int seen=0;
    s->count=0;
    for(;;) {
        errno=0;
        struct dirent *item=readdir(dir);
        if(!item) {
            if(errno) goto invalid;
            break;
        }
        if(!strcmp(item->d_name,".") || !strcmp(item->d_name,"..")) continue;
        if(++seen>MAX_SCAN) goto invalid;
        if(!g_str_has_prefix(item->d_name,s->prefix)) continue;
        const char *suffix=item->d_name+strlen(s->prefix);
        if(strspn(suffix,"0123456789")!=16 || strcmp(suffix+16,".png")) goto invalid;
        Entry *e=&s->items[s->count++];
        g_strlcpy(e->name,item->d_name,sizeof e->name);
        e->time=g_ascii_strtoll(suffix,NULL,10);
        if(fstatat(s->fd,e->name,&e->id,AT_SYMLINK_NOFOLLOW) || !ordinary(&e->id))
            goto invalid;
    }
    closedir(dir);
    qsort(s->items,s->count,sizeof(Entry),newest);
    if(prune) {
        gint64 oldest=g_get_real_time()-MAX_AGE, remaining=MAX_BYTES;
        int kept=0;
        for(int i=0;i<s->count;i++) {
            Entry *e=&s->items[i];
            if(kept>=prefs.retain || e->time<oldest || e->id.st_size>remaining) {
                if(remove_entry(s,e)) return -1;
            } else {
                remaining-=e->id.st_size;
                s->items[kept++]=*e;
            }
        }
        s->count=kept;
    }
    return 0;
invalid:
    closedir(dir);
    return -1;
}

static void warning(void) {
    fail(T("History unavailable or busy. Check private folder permissions and free space. "
           "Some files may remain.",
           "История недоступна или занята. Проверьте права на личную папку и место на диске. "
           "Часть файлов могла сохраниться."));
}

static int store_image(Doc *doc) {
    g_auto(Store) s={.fd=-1};
    if(prefs.retain<1 || prefs.retain>100 || acquire(&s,1) || scan(&s,1)) return -1;
    gint64 now=g_get_real_time();
    if(now<1000000000000000LL || now>=10000000000000000LL ||
       (s.count && s.items[0].time>=now)) return -1;
    g_autofree char *path=g_strdup_printf("%s/%s%" G_GINT64_FORMAT ".png",s.dir,s.prefix,now);
    if(!current_store(&s) || doc_save(doc,path,prefs.quality,0) || !current_store(&s)) return -1;
    return scan(&s,1);
}

void remember(Doc *doc) {
    // A selector may remain open across a privacy change. Require opt-in
    // both when the request began and again just before writing. Retain
    // the original output destination and language for this invocation.
    if(!prefs.history) return;
    Settings initial=prefs;
    int lang=russian;
    int invalid=load_settings();
    int failed=invalid || (prefs.history && store_image(doc));
    prefs=initial;
    russian=lang;
    if(failed) warning();
}

static Doc *load_entry(const Entry *e) {
    g_auto(Store) s={.fd=-1};
    if(acquire(&s,0) || !current_store(&s) || !matches(&s,e)) return NULL;
    g_autofree char *path=g_build_filename(s.dir,e->name,NULL);
    Doc *doc=doc_open(path);
    if(!current_store(&s) || !matches(&s,e)) {doc_drop(doc);return NULL;}
    return doc;
}

/* Only remove entries in the confirmed snapshot. A concurrent capture added
 * after the confirmation dialog appeared must survive a clear operation. */
static int erase(const Entry *items,int n) {
    g_auto(Store) s={.fd=-1};
    if(acquire(&s,0) || !current_store(&s)) return -1;
    for(int i=0;i<n;i++) if(!matches(&s,&items[i])) return -1;
    for(int i=0;i<n;i++) if(remove_entry(&s,&items[i])) return -1;
    return 0;
}

// Read only the PNG dimension hint while holding the scan lock. Loading
// a selected document still requires a fresh identity check and full decode.
static void describe(const Store *store,Entry *entry) {
    g_autoptr(GDateTime) date=g_date_time_new_from_unix_local(entry->time/G_USEC_PER_SEC);
    g_autofree char *stamp=g_date_time_format(date,"%Y-%m-%d %H:%M:%S");
    g_snprintf(entry->label,sizeof entry->label,"%s.%06d",stamp,(int)(entry->time%G_USEC_PER_SEC));
    int fd=openat(store->fd,entry->name,O_RDONLY|O_CLOEXEC|O_NOFOLLOW|O_NONBLOCK|O_NOCTTY);
    if(fd<0) return;
    unsigned char header[24];
    struct stat st;
    int ok=!fstat(fd,&st) && same_file(entry,&st) && read(fd,header,sizeof header)==(ssize_t)sizeof header;
    close(fd);
    if(!ok || memcmp(header,"\211PNG\r\n\032\n\000\000\000\rIHDR",16)) return;
    guint32 w,h;
    memcpy(&w,header+16,4);
    memcpy(&h,header+20,4);
    size_t off=strlen(entry->label);
    g_snprintf(entry->label+off,sizeof entry->label-off,"   %u × %u",GUINT32_FROM_BE(w),GUINT32_FROM_BE(h));
}

typedef struct {
    Store *store;
    GtkWidget *dialog,*image,*details,*filter,*combo,*clear;
    const Entry *selected;
    int changing;
} Browser;

enum { OPEN=1, CLIPBOARD, EXPORT, DELETE_ONE, CLEAR, SETTINGS, RELOAD };

/* Downsample directly into one bounded display-only image. */
static void preview(GtkComboBox *combo,gpointer data) {
    Browser *b=data;
    if(b->changing) return;
    // The row position changes whenever the filter changes. Use only a
    // stable ID from this snapshot and revalidate it before each action.
    const char *id=gtk_combo_box_get_active_id(combo);
    const Entry *entry=NULL;
    for(int i=0;id && i<b->store->count;i++)
        if(!strcmp(id,b->store->items[i].name)) {entry=&b->store->items[i];break;}
    if(entry && entry==b->selected) return;
    b->selected=entry;
    Doc *doc=entry?load_entry(entry):NULL;
    for(int i=OPEN;i<=EXPORT;i++)
        gtk_dialog_set_response_sensitive(GTK_DIALOG(b->dialog),i,doc!=NULL);
    gtk_dialog_set_response_sensitive(GTK_DIALOG(b->dialog),DELETE_ONE,entry!=NULL);
    gtk_image_clear(GTK_IMAGE(b->image));
    if(!entry) {
        gtk_label_set_text(GTK_LABEL(b->details),T("No matching captures","Нет подходящих снимков"));
        return;
    }
    if(!doc) {
        gtk_label_set_text(GTK_LABEL(b->details),
            T("Missing or damaged image. Refresh or delete this entry.",
              "Изображение отсутствует или повреждено. Обновите список или удалите запись."));
        return;
    }
    Pixels p=doc_view(doc);
    g_autofree char *size=g_strdup_printf("%d × %d",p.w,p.h);
    gtk_label_set_text(GTK_LABEL(b->details),size);
    double ratio=MIN(1.0,MIN(520.0/p.w,270.0/p.h));
    int w=MAX(1,(int)(ratio*p.w)), h=MAX(1,(int)(ratio*p.h));
    GdkPixbuf *thumb=gdk_pixbuf_new(GDK_COLORSPACE_RGB,TRUE,8,w,h);
    if(thumb) {
        for(int y=0;y<h;y++) {
            guchar *pixel=gdk_pixbuf_get_pixels(thumb)+y*gdk_pixbuf_get_rowstride(thumb);
            for(int x=0;x<w;x++,pixel+=4) {
                const unsigned char *src=p.pixels+4*((y*p.h/h)*p.w+x*p.w/w);
                pixel[0]=src[2];pixel[1]=src[1];pixel[2]=src[0];pixel[3]=p.alpha?src[3]:255;
            }
        }
        gtk_image_set_from_pixbuf(GTK_IMAGE(b->image),thumb);
        g_object_unref(thumb);
    }
    doc_drop(doc);
}

static char *normalized(const char *text) {
    GString *result=g_string_new(NULL);
    for(;*text;text=g_utf8_next_char(text)) {
        gunichar c=g_unichar_tolower(g_utf8_get_char(text));
        // Accept multiplication sign, Latin x and Cyrillic kha.
        if(!g_unichar_isspace(c)) g_string_append_unichar(result,c==0x00d7||c==0x0445?'x':c);
    }
    return g_string_free(result,FALSE);
}

static void filter_changed(GtkEditable *filter,gpointer data) {
    Browser *b=data;
    const char *text=gtk_entry_get_text(GTK_ENTRY(filter));
    g_autofree char *needle=normalized(text);
    gtk_widget_set_sensitive(b->clear,!*text);
    b->changing=1;
    gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(b->combo));
    int rows=0,active=0;
    for(int i=0;i<b->store->count;i++) {
        const Entry *entry=&b->store->items[i];
        g_autofree char *label=normalized(entry->label);
        if(!strstr(label,needle)) continue;
        if(entry==b->selected) active=rows;
        gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(b->combo),entry->name,entry->label);
        rows++;
    }
    gtk_combo_box_set_active(GTK_COMBO_BOX(b->combo),rows?active:-1);
    b->changing=0;
    preview(GTK_COMBO_BOX(b->combo),b);
}

static gboolean history_key(GtkWidget *dialog,GdkEventKey *key,gpointer data) {
    Browser *b=data;
    guint mods=key->state & gtk_accelerator_get_default_mod_mask();
    guint symbol=gdk_keyval_to_lower(key->keyval);
    if(mods==GDK_CONTROL_MASK && (symbol==GDK_KEY_f || symbol==GDK_KEY_Cyrillic_a)) {
        gtk_widget_grab_focus(b->filter);
        gtk_editable_select_region(GTK_EDITABLE(b->filter),0,-1);
        return TRUE;
    }
    if(mods || gtk_window_get_focus(GTK_WINDOW(dialog))!=b->filter) return FALSE;
    if(symbol==GDK_KEY_Escape && *gtk_entry_get_text(GTK_ENTRY(b->filter))) {
        gtk_entry_set_text(GTK_ENTRY(b->filter),"");
        return TRUE;
    }
    if(symbol==GDK_KEY_Return || symbol==GDK_KEY_KP_Enter) {
        if(b->selected && gtk_widget_get_sensitive(gtk_dialog_get_widget_for_response(GTK_DIALOG(dialog),OPEN)))
            gtk_dialog_response(GTK_DIALOG(dialog),OPEN);
        return TRUE;
    }
    return FALSE;
}

static void action(GtkDialog *d,int id,const char *label) {
    GtkWidget *button=gtk_dialog_add_button(d,label,id);
    gtk_widget_set_tooltip_text(button,label);
}

static void request(GtkButton *button,gpointer id) {
    gtk_dialog_response(GTK_DIALOG(gtk_widget_get_toplevel(GTK_WIDGET(button))),GPOINTER_TO_INT(id));
}

static GtkWidget *toolbar(GtkWidget *bar,int id,const char *label) {
    GtkWidget *button=gtk_button_new_with_mnemonic(label);
    g_signal_connect(button,"clicked",G_CALLBACK(request),GINT_TO_POINTER(id));
    gtk_container_add(GTK_CONTAINER(bar),button);
    return button;
}

typedef struct {
    char query[64*4+1];
    Entry selected;
} Selection;

static int browse(Store *store,Selection *last) {
    Browser b={.store=store,.dialog=gtk_dialog_new()};
    GtkDialog *dialog=GTK_DIALOG(b.dialog);
    gtk_window_set_title(GTK_WINDOW(dialog),T("Kirizen · History","Kirizen · История"));
    GtkWidget *box=gtk_dialog_get_content_area(dialog);
    gtk_box_set_spacing(GTK_BOX(box),8);
    gtk_container_set_border_width(GTK_CONTAINER(box),14);
    const char *status=prefs.history?
        T("History is on. Originals are kept before editing or redaction.",
          "История включена. Оригиналы сохраняются до правки и скрытия данных."):
        T("History is off. Existing entries remain available.",
          "История выключена. Сохранённые ранее записи доступны.");
    GtkWidget *bar=gtk_box_new(GTK_ORIENTATION_HORIZONTAL,6);
    toolbar(bar,SETTINGS,T("Settings","Настройки"));
    toolbar(bar,RELOAD,T("Refresh","Обновить"));
    if(store->count) b.clear=toolbar(bar,CLEAR,T("Clear _all","Очистить _всё"));
    gtk_container_add(GTK_CONTAINER(box),bar);
    gtk_container_add(GTK_CONTAINER(box),gtk_label_new(status));
    if(prefs.history) {
        g_autofree char *retention=g_strdup_printf(
            T("Up to %d captures · 30 days · 512 MiB · Pruned on use",
              "До %d снимков · 30 дней · 512 МиБ · Очистка при использовании"),prefs.retain);
        gtk_container_add(GTK_CONTAINER(box),gtk_label_new(retention));
    }
    g_autofree char *dir=g_filename_display_name(store->dir);
    GtkWidget *path=gtk_label_new(dir);
    gtk_label_set_selectable(GTK_LABEL(path),TRUE);
    gtk_label_set_ellipsize(GTK_LABEL(path),PANGO_ELLIPSIZE_MIDDLE);
    gtk_label_set_max_width_chars(GTK_LABEL(path),64);
    gtk_container_add(GTK_CONTAINER(box),path);
    if(store->count) {
        b.filter=gtk_entry_new();
        const char *hint=T("Filter by date, time or size (Ctrl+F)","Фильтр по дате, времени или размеру (Ctrl+F)");
        gtk_entry_set_placeholder_text(GTK_ENTRY(b.filter),hint);
        atk_object_set_name(gtk_widget_get_accessible(b.filter),hint);
        gtk_entry_set_max_length(GTK_ENTRY(b.filter),64);
        gtk_entry_set_text(GTK_ENTRY(b.filter),last->query);
        gtk_widget_set_tooltip_text(b.filter,T("Enter edits the selected capture. Esc clears the filter.",
                                                "Enter открывает выбранный снимок. Esc сбрасывает фильтр."));
        b.combo=gtk_combo_box_text_new();
        atk_object_set_name(gtk_widget_get_accessible(b.combo),T("Capture time and size","Время и размер снимка"));
        b.image=gtk_image_new();
        gtk_widget_set_size_request(b.image,520,270);
        b.details=gtk_label_new(NULL);
        gtk_container_add(GTK_CONTAINER(box),b.filter);
        gtk_container_add(GTK_CONTAINER(box),b.combo);
        gtk_container_add(GTK_CONTAINER(box),b.image);
        gtk_container_add(GTK_CONTAINER(box),b.details);
        action(dialog,OPEN,T("Edit","Править"));
        action(dialog,CLIPBOARD,T("Copy","Копировать"));
        action(dialog,EXPORT,T("Export PNG","Экспорт PNG"));
        action(dialog,DELETE_ONE,T("Delete","Удалить"));
        g_signal_connect(b.combo,"changed",G_CALLBACK(preview),&b);
        g_signal_connect(b.filter,"changed",G_CALLBACK(filter_changed),&b);
        g_signal_connect(dialog,"key-press-event",G_CALLBACK(history_key),&b);
        filter_changed(GTK_EDITABLE(b.filter),&b);
        for(int i=0;i<store->count;i++) {
            const Entry *e=&store->items[i];
            if(!strcmp(e->name,last->selected.name) && same_file(&last->selected,&e->id))
                gtk_combo_box_set_active_id(GTK_COMBO_BOX(b.combo),e->name);
        }
    } else {
        gtk_container_add(GTK_CONTAINER(box),gtk_label_new(T("No saved captures","Нет сохранённых снимков")));
    }
    action(dialog,GTK_RESPONSE_CLOSE,T("Close","Закрыть"));
    gtk_widget_show_all(b.dialog);
    int again=0;
    for(;;) {
        int response=gtk_dialog_run(dialog);
        if(response<=0) break;
        if(response==RELOAD) {again=1;break;}
        if(response==SETTINGS) {
            if(launch("--settings")) fail(T("Cannot open settings.","Не удалось открыть настройки."));
            break;
        }
        const Entry *entry=b.selected;
        if(!entry || (response==CLEAR && *gtk_entry_get_text(GTK_ENTRY(b.filter)))) continue;
        if(response==CLEAR || response==DELETE_ONE) {
            if(!confirm(response==CLEAR?
                T("Delete all listed originals? This cannot be undone.",
                  "Удалить все оригиналы из списка? Это действие необратимо."):
                T("Delete this original? This cannot be undone.",
                  "Удалить оригинал? Это действие необратимо."))) continue;
            if(erase(response==CLEAR?store->items:entry,response==CLEAR?store->count:1)) warning();
            again=1;break;
        }
        Doc *doc=load_entry(entry);
        if(!doc) {warning();again=1;break;}
        if(response==CLIPBOARD) copy_image(doc);
        if(response==EXPORT) save_image(doc,"png",0,"history");
        if(response==OPEN) {
            gtk_widget_hide(b.dialog);
            edit_window(doc);
            gtk_widget_show(b.dialog);
        }
        doc_drop(doc);
    }
    if(b.filter) g_strlcpy(last->query,gtk_entry_get_text(GTK_ENTRY(b.filter)),sizeof last->query);
    last->selected=b.selected?*b.selected:(Entry){0};
    b.changing=1;
    gtk_widget_destroy(b.dialog);
    return again;
}

void history_window(void) {
    Selection last={0};
    for(;;) {
        g_auto(Store) s={.fd=-1};
        int rc=acquire(&s,0);
        if(rc<0 || (!rc && scan(&s,prefs.history))) {warning();return;}
        for(int i=0;i<s.count;i++) describe(&s,&s.items[i]);
        if(s.fd>=0) {close(s.fd);s.fd=-1;}
        if(!browse(&s,&last)) return;
        // Refresh also observes disabled storage and new retention policy.
        if(load_settings()) {warning();return;}
    }
}
