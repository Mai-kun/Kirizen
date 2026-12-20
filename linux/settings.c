/* GTK 3 preferences and opt-in XDG integration. Only a separate, confirmed
 * action can create a login entry. Reading defaults creates no directories. */
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "kz.h"
#include <gtk/gtk.h>
#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>

#define GROUP "Kirizen"
#define SETFILE "settings.ini"
#define LOGINFILE "kirizen-listener.desktop"
#define MAX_CONFIG 32768

Settings prefs;
int russian;
static const Settings defaults = {
    .retain=20, .quality=90, .motion=1, .accent="#14796c",
    .pattern="Kirizen-{date}-{time}", .hotkey="<Control><Shift>F8"
};
static char *snapshot;
static int writable;

/* Trust the user's XDG base, require ownership of the immediate directory
 * and pin it for the duration of a cooperating writer's transaction. */
static int directory(const char *subdir, int create) {
    const char *base = g_get_user_config_dir();
    if (!g_path_is_absolute(base)) return -1;
    g_autofree char *path = g_build_filename(base, subdir, NULL);
    if (create && g_mkdir_with_parents(path, 0700)) return -1;
    int fd = open(path, O_RDONLY|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW);
    if (fd < 0) return errno == ENOENT && !create ? -2 : -1;
    struct stat s;
    if (fstat(fd, &s) || s.st_uid != geteuid() || (s.st_mode & 0022) ||
        (create && flock(fd, LOCK_EX|LOCK_NB))) {
        close(fd);
        return -1;
    }
    return fd;
}

/* Returns 0 with NULL contents only for absence. Reject symlinks, pipes,
 * shared files, embedded NUL, invalid UTF-8 and unbounded input. */
static int read_local(int dir, const char *name, char **contents) {
    *contents = NULL;
    if (dir < 0) return dir == -2 ? 0 : -1;
    int fd = openat(dir, name, O_RDONLY|O_NONBLOCK|O_NOFOLLOW|O_CLOEXEC);
    if (fd < 0) return errno == ENOENT ? 0 : -1;
    struct stat s;
    int ok = !fstat(fd, &s) && S_ISREG(s.st_mode) && s.st_uid == geteuid()
        && !(s.st_mode & 0022) && s.st_nlink == 1 && s.st_size > 0 && s.st_size <= MAX_CONFIG;
    if (ok) {
        g_autofree char *data = g_malloc(s.st_size + 1);
        ssize_t n = read(fd, data, s.st_size + 1);
        ok = n == s.st_size && g_utf8_validate(data, n, NULL);
        if (ok) {
            data[n] = 0;
            *contents = g_steal_pointer(&data);
        }
    }
    close(fd);
    return ok ? 0 : -1;
}

/* Same-directory staging. Login creation must never replace a file.
 * The preference snapshot is compared under flock before rename. */
static int store(int dir, const char *name, const char *data, int replace) {
    g_autofree char *tmp = g_strdup_printf(".kirizen-%u-%08x.tmp",
                                            (unsigned)getpid(), g_random_int());
    int fd = openat(dir, tmp, O_CREAT|O_EXCL|O_WRONLY|O_CLOEXEC|O_NOFOLLOW, 0600);
    if (fd < 0) return -1;
    size_t n = strlen(data);
    int ok = n > 0 && n <= MAX_CONFIG && write(fd, data, n) == (ssize_t)n && !fsync(fd);
    if (close(fd)) ok = 0;
    if (ok && replace && !renameat(dir, tmp, dir, name)) return 0;
    int result = ok && !replace ? linkat(dir, tmp, dir, name, 0) : -1;
    return unlinkat(dir, tmp, 0) ? -1 : result;
}

static int valid(const Settings *p) {
    if (p->language < 0 || p->language > 2 || p->theme < 0 || p->theme > 2 ||
        p->action < COPY || p->action > OCR || p->delay < 0 || p->delay > 60 ||
        (unsigned)p->history > 1 || (unsigned)p->tray > 1 ||
        (unsigned)p->motion > 1 || (unsigned)p->sound > 1 ||
        p->retain < 1 || p->retain > 100 || p->quality < 1 || p->quality > 100 ||
        p->accent[0] != '#' || strlen(p->accent) != 7 ||
        strspn(p->accent+1,"0123456789AaBbCcDdEeFf") != 6 ||
        (*p->folder && (!g_path_is_absolute(p->folder) || strpbrk(p->folder,"\r\n"))) ||
        !name_valid(p->pattern)) return 0;
#ifndef KZ_RECORDER
    if (!hotkey_valid(p->hotkey)) return 0;
#endif
    return *p->hotkey != 0;
}

/* All keys except the version have defaults. Unknown and duplicate keys
 * fail closed so editing a newer preferences file cannot drop data. */
#define INTEGER_KEYS(F) F(language) F(theme) F(action) F(delay) F(history) \
                        F(retain) F(tray) F(quality) F(motion) F(sound)
#define STRING_KEYS(F) F(accent) F(folder) F(pattern) F(hotkey)

static int parse(const char *data, Settings *s) {
    g_autoptr(GKeyFile) key = g_key_file_new();
    if (!g_key_file_load_from_data(key, data, -1, G_KEY_FILE_NONE, NULL) ||
        g_key_file_get_integer(key, GROUP, "version", NULL) != 1) return -1;
    gsize n = 0;
    g_auto(GStrv) groups = g_key_file_get_groups(key, &n);
    if (!groups || n != 1) return -1;
    g_auto(GStrv) names = g_key_file_get_keys(key, GROUP, &n, NULL);
    if (!names || n > 15) return -1;
    for (gsize i = 0; i < n; ++i) {
        const char *name = names[i];
        for (gsize j=0; j<i; ++j) if (!strcmp(name,names[j])) return -1;
        if (!strcmp(name,"version")) continue;
        g_autoptr(GError) err = NULL;
#define GET_INT(field) if (!strcmp(name,#field)) { \
    s->field = g_key_file_get_integer(key, GROUP, name, &err); \
    if (err) { return -1; } continue; }
#define GET_STR(field) if (!strcmp(name,#field)) { \
    g_autofree char *v = g_key_file_get_string(key,GROUP,name,&err); \
    if (err || !v || g_strlcpy(s->field,v,sizeof s->field) >= sizeof s->field) { return -1; } \
    continue; }
        INTEGER_KEYS(GET_INT)
        STRING_KEYS(GET_STR)
#undef GET_INT
#undef GET_STR
        return -1;
    }
    return valid(s) ? 0 : -1;
}

int load_settings(void) {
    Settings s = defaults;
    int dir = directory("kirizen", 0);
    g_clear_pointer(&snapshot, g_free);
    writable = !read_local(dir, SETFILE, &snapshot) && (!snapshot || !parse(snapshot, &s));
    if (dir >= 0) close(dir);
    prefs = writable ? s : defaults;
    const char *locale = g_get_language_names()[0];
    russian = prefs.language == 2 || (!prefs.language && locale &&
        !g_ascii_strncasecmp(locale, "ru", 2) &&
        (!locale[2] || strchr("_.-@",locale[2])));
    return writable ? 0 : -1;
}

static int save_ini(const char *file, GKeyFile *k, char **expected) {
    g_autofree char *data = g_key_file_to_data(k, NULL, NULL);
    int dir = directory("kirizen", 1);
    if (dir < 0) return -1;
    g_autofree char *old = NULL;
    int ok = data && !read_local(dir, file, &old) && !g_strcmp0(old, *expected)
        && !store(dir, file, data, old != NULL);
    close(dir);
    if (!ok) return -1;
    g_free(*expected);
    *expected = g_steal_pointer(&data);
    return 0;
}

int save_settings(const Settings *s) {
    if (!writable || !valid(s)) return -1;
    g_autoptr(GKeyFile) k = g_key_file_new();
    g_key_file_set_integer(k,GROUP,"version",1);
#define SET_INT(field) g_key_file_set_integer(k,GROUP,#field,s->field);
#define SET_STR(field) g_key_file_set_string(k,GROUP,#field,s->field);
    INTEGER_KEYS(SET_INT)
    STRING_KEYS(SET_STR)
#undef SET_INT
#undef SET_STR
    if (save_ini(SETFILE,k,&snapshot)) return -1;
    prefs = *s;
    return 0;
}

#ifdef KZ_RECORDER
/* Only the setup UI reads or writes preferences. A remembered mic ID is
 * a device hint. There is deliberately no field for recording consent. */
#define RECFILE "recorder.ini"
#define REC_GROUP "Recorder"
static char *rec_snapshot;
static int rec_writable;
static const RecPrefs rec_defaults = {
    .fps={30,10}, .seconds={300,10}, .kbps=8000, .countdown=3,
    .gain={100,100}, .pause_key="<Control><Shift>F10", .stop_key="<Control><Shift>F11"
};

static int endpoint(const char *id, size_t cap) {
    if (!memchr(id,0,cap) || id[0]=='@' || !g_utf8_validate(id,-1,NULL)) return 0;
    for (const char *p=id; *p; p=g_utf8_next_char(p))
        if (g_unichar_iscntrl(g_utf8_get_char(p))) return 0;
    return 1;
}

int rec_valid(const RecPrefs *p) {
    if (!p || (unsigned)p->gif > 1 || p->kbps < 500 || p->kbps > 50000 ||
        (unsigned)p->countdown > 30 || (p->fps[0]!=30 && p->fps[0]!=60) ||
        (p->fps[1]!=5 && p->fps[1]!=10 && p->fps[1]!=15)) return 0;
    for (int i=0; i<2; ++i) {
        int h=p->height[i];
        if (h!=0 && h!=360 && h!=480 && h!=720 &&
            (i || (h!=1080 && h!=1440 && h!=2160))) return 0;
        if ((unsigned)p->cursor[i] > 1 || (unsigned)p->gain[i] > 200 ||
            p->seconds[i] < 1 || p->seconds[i] > (i ? 30 : 7200)) return 0;
    }
    return endpoint(p->playback,sizeof p->playback) && endpoint(p->mic,sizeof p->mic) &&
        (!*p->mic || strcmp(p->mic,p->playback)) &&
        memchr(p->pause_key,0,sizeof p->pause_key) && memchr(p->stop_key,0,sizeof p->stop_key) &&
        hotkey_valid(p->pause_key) && hotkey_valid(p->stop_key) &&
        !hotkey_same(p->pause_key,p->stop_key);
}

/* A complete key set prevents truncated files from silently changing the
 * selected devices or recording format. Every required key is read once,
 * so a missing, repeated or unknown key fails either lookup or count. */
static int rec_fields(GKeyFile *k, RecPrefs *p, int saving) {
    int version=1;
    const struct { const char *name; int *value; } numbers[] = {
        {"version",&version}, {"gif",&p->gif}, {"kbps",&p->kbps},
        {"countdown",&p->countdown}, {"mp4_fps",&p->fps[0]}, {"gif_fps",&p->fps[1]},
        {"mp4_seconds",&p->seconds[0]}, {"gif_seconds",&p->seconds[1]},
        {"mp4_height",&p->height[0]}, {"gif_height",&p->height[1]},
        {"mp4_cursor",&p->cursor[0]}, {"gif_cursor",&p->cursor[1]},
        {"playback_gain",&p->gain[0]}, {"mic_gain",&p->gain[1]}
    };
    const struct { const char *name; char *value; size_t cap; } strings[] = {
        {"playback",p->playback,sizeof p->playback}, {"mic",p->mic,sizeof p->mic},
        {"pause_key",p->pause_key,sizeof p->pause_key}, {"stop_key",p->stop_key,sizeof p->stop_key}
    };
    if (!saving) {
        gsize n=0;
        g_auto(GStrv) groups=g_key_file_get_groups(k,&n);
        if (!groups || n!=1) return -1;
        g_auto(GStrv) keys=g_key_file_get_keys(k,REC_GROUP,&n,NULL);
        if (!keys || n!=G_N_ELEMENTS(numbers)+G_N_ELEMENTS(strings)) return -1;
    }
    for (size_t i=0; i<G_N_ELEMENTS(numbers); ++i) {
        const char *name=numbers[i].name;
        if (saving) g_key_file_set_integer(k,REC_GROUP,name,*numbers[i].value);
        else {
            g_autofree char *raw=g_key_file_get_value(k,REC_GROUP,name,NULL);
            gint64 v;
            if (!raw || !g_ascii_string_to_signed(raw,10,G_MININT,G_MAXINT,&v,NULL)) return -1;
            *numbers[i].value=(int)v;
        }
    }
    if (version!=1) return -1;
    for (size_t i=0; i<G_N_ELEMENTS(strings); ++i) {
        const char *name=strings[i].name;
        if (saving) g_key_file_set_string(k,REC_GROUP,name,strings[i].value);
        else {
            g_autoptr(GError) err=NULL;
            g_autofree char *v=g_key_file_get_string(k,REC_GROUP,name,&err);
            size_t cap=strings[i].cap;
            if (err || !v || g_strlcpy(strings[i].value,v,cap)>=cap) return -1;
        }
    }
    return 0;
}

int rec_load(RecPrefs *p) {
    RecPrefs next=rec_defaults;
    int dir=directory("kirizen",0);
    g_clear_pointer(&rec_snapshot,g_free);
    rec_writable=!read_local(dir,RECFILE,&rec_snapshot);
    if (dir>=0) close(dir);
    if (rec_writable && rec_snapshot) {
        g_autoptr(GKeyFile) k=g_key_file_new();
        rec_writable=g_key_file_load_from_data(k,rec_snapshot,-1,G_KEY_FILE_KEEP_TRANSLATIONS,NULL)
            && !rec_fields(k,&next,0) && rec_valid(&next);
    }
    *p=rec_writable ? next : rec_defaults;
    return rec_writable ? 0 : -1;
}

int rec_save(const RecPrefs *p) {
    if (!rec_writable || !rec_valid(p)) return -1;
    RecPrefs next=*p;
    g_autoptr(GKeyFile) k=g_key_file_new();
    if (rec_fields(k,&next,1)) return -1;
    return save_ini(RECFILE,k,&rec_snapshot);
}
#endif

#ifndef KZ_RECORDER
/* Keep startup separate from preferences and refuse ambiguous desktop-entry
 * characters. Never install a reference to a temporary mounted AppImage. */
static char *login_entry(void) {
    if (g_getenv("APPIMAGE") || g_getenv("APPDIR")) return NULL;
    g_autofree char *exe = g_file_read_link("/proc/self/exe", NULL);
    struct stat s;
    if (!exe || !g_path_is_absolute(exe) || !g_utf8_validate(exe,-1,NULL) ||
        strpbrk(exe,"\r\n\t%$\x60\"\\") || stat(exe,&s) ||
        !S_ISREG(s.st_mode) || (s.st_uid && s.st_uid != geteuid()) ||
        (s.st_mode & 0022) || access(exe,X_OK)) return NULL;
    g_autofree char *parent=g_path_get_dirname(exe);
    while(strcmp(parent,"/")) {
        if(lstat(parent,&s) || !S_ISDIR(s.st_mode) || (s.st_uid && s.st_uid!=geteuid()) ||
           (s.st_mode&0022)) return NULL;
        char *up=g_path_get_dirname(parent);
        g_free(parent);
        parent=up;
    }
    return g_strdup_printf("[Desktop Entry]\nType=Application\nName=Kirizen\n"
                           "Exec=\"%s\" --listen\nTerminal=false\n",exe);
}

/* 1 enabled, 0 absent, -1 unsafe or managed elsewhere. */
static int login_state(int dir, const char *entry) {
    g_autofree char *old = NULL;
    if (!entry || read_local(dir, LOGINFILE, &old)) return -1;
    return !old ? 0 : !strcmp(old,entry) ? 1 : -1;
}

static void login_action(GtkButton *button, gpointer change) {
    g_autofree char *entry = login_entry();
    int dir = directory("autostart", 0);
    int enabled = login_state(dir, entry);
    if (dir >= 0) close(dir);
    if (change && enabled >= 0 && confirm(enabled ?
        T("Remove Kirizen's login entry?", "Удалить запись автозапуска Kirizen?") :
        T("Start this listener at every login?", "Запускать слушатель Kirizen при каждом входе?"))) {
        dir = directory("autostart", 1);
        if (dir < 0 || login_state(dir, entry) != enabled ||
            (enabled ? unlinkat(dir, LOGINFILE, 0) : store(dir,LOGINFILE,entry,0)))
            fail(T("Cannot update the login entry.", "Не удалось изменить запись автозапуска."));
        enabled = login_state(dir, entry);
        if (dir >= 0) close(dir);
    }
    gtk_widget_set_sensitive(GTK_WIDGET(button),enabled >= 0);
    gtk_button_set_label(button, enabled < 0 ?
        T("Unavailable or managed elsewhere","Недоступно или управляется извне") :
        enabled ? T("Disable at login","Отключить автозапуск") :
                  T("Enable at login…","Включить автозапуск…"));
}

static GtkWidget *page(GtkStack *stack, const char *id, const char *title) {
    GtkWidget *scroller = gtk_scrolled_window_new(NULL,NULL);
    gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(scroller),
                                   GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
    GtkWidget *grid = gtk_grid_new();
    gtk_container_set_border_width(GTK_CONTAINER(grid),20);
    gtk_grid_set_row_spacing(GTK_GRID(grid),12);
    gtk_grid_set_column_spacing(GTK_GRID(grid),14);
    gtk_container_add(GTK_CONTAINER(scroller),grid);
    gtk_stack_add_titled(stack,scroller,id,title);
    return grid;
}

static void row(GtkWidget *grid, int i, const char *name, GtkWidget *field) {
    GtkWidget *label = gtk_label_new(name);
    gtk_label_set_xalign(GTK_LABEL(label),0);
    gtk_label_set_mnemonic_widget(GTK_LABEL(label),field);
    gtk_grid_attach(GTK_GRID(grid),label,0,i,1,1);
    gtk_widget_set_hexpand(field,TRUE);
    gtk_grid_attach(GTK_GRID(grid),field,1,i,1,1);
}

static void note(GtkWidget *grid,int i,const char *text) {
    GtkWidget *l = gtk_label_new(text);
    gtk_label_set_line_wrap(GTK_LABEL(l),TRUE);
    gtk_label_set_line_wrap_mode(GTK_LABEL(l),PANGO_WRAP_WORD_CHAR);
    gtk_label_set_max_width_chars(GTK_LABEL(l),50);
    gtk_label_set_xalign(GTK_LABEL(l),0);
    gtk_grid_attach(GTK_GRID(grid),l,0,i,2,1);
}

static GtkWidget *text_field(GtkWidget *g,int i,const char *name,const char *v) {
    GtkWidget *entry = gtk_entry_new();
    gtk_entry_set_text(GTK_ENTRY(entry),v);
    row(g,i,name,entry);
    return entry;
}

static GtkWidget *choice(GtkWidget *g,int i,const char *name,int v,const char **labels) {
    GtkWidget *field = gtk_combo_box_text_new();
    for (int j=0;labels[j];++j)
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(field),labels[j]);
    gtk_combo_box_set_active(GTK_COMBO_BOX(field),v);
    row(g,i,name,field);
    return field;
}

static GtkWidget *toggle(GtkWidget *g,int i,const char *name,int v) {
    GtkWidget *field = gtk_switch_new();
    gtk_switch_set_active(GTK_SWITCH(field),v);
    gtk_widget_set_halign(field,GTK_ALIGN_END);
    row(g,i,name,field);
    return field;
}

static GtkWidget *number(GtkWidget *g,int i,const char *name,int v,int min,int max) {
    GtkWidget *field = gtk_spin_button_new_with_range(min,max,1);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(field),v);
    row(g,i,name,field);
    return field;
}

static void run_action(GtkButton *button,gpointer action) {
    if (action && !strcmp(action,"--capture"))
        gtk_window_iconify(GTK_WINDOW(gtk_widget_get_toplevel(GTK_WIDGET(button))));
    if (action ? launch(action) : listener_quit())
        fail(T("Could not start the action or reach the listener.",
               "Не удалось запустить действие или связаться со слушателем."));
}

static void command(GtkWidget *g,int i,int col,const char *label,const char *action) {
    GtkWidget *b = gtk_button_new_with_label(label);
    g_signal_connect(b,"clicked",G_CALLBACK(run_action),(gpointer)action);
    gtk_grid_attach(GTK_GRID(g),b,col,i,1,1);
}

static void browse(GtkButton *button,gpointer entry) {
    GtkWidget *pick = gtk_file_chooser_dialog_new(
        T("Local folder","Локальная папка"),
        GTK_WINDOW(gtk_widget_get_toplevel(GTK_WIDGET(button))),
        GTK_FILE_CHOOSER_ACTION_SELECT_FOLDER,
        T("Cancel","Отмена"), GTK_RESPONSE_CANCEL,
        T("Select","Выбрать"), GTK_RESPONSE_ACCEPT, NULL);
    gtk_file_chooser_set_local_only(GTK_FILE_CHOOSER(pick),TRUE);
    gtk_file_chooser_set_create_folders(GTK_FILE_CHOOSER(pick),FALSE);
    if (gtk_dialog_run(GTK_DIALOG(pick)) == GTK_RESPONSE_ACCEPT) {
        g_autofree char *path = gtk_file_chooser_get_filename(GTK_FILE_CHOOSER(pick));
        if (path && g_utf8_validate(path,-1,NULL)) gtk_entry_set_text(GTK_ENTRY(entry),path);
    }
    gtk_widget_destroy(pick);
}

void settings_window(void) {
    GtkWidget *w = gtk_dialog_new_with_buttons(T("Kirizen · Settings","Kirizen · Настройки"),
        NULL,0,T("Close","Закрыть"),GTK_RESPONSE_CLOSE,T("Apply","Применить"),
        GTK_RESPONSE_APPLY,NULL);
    gtk_window_set_default_size(GTK_WINDOW(w),760,500);
    gtk_dialog_set_default_response(GTK_DIALOG(w),GTK_RESPONSE_APPLY);
    gtk_dialog_set_response_sensitive(GTK_DIALOG(w),GTK_RESPONSE_APPLY,writable);
    GtkWidget *apply = gtk_dialog_get_widget_for_response(GTK_DIALOG(w),GTK_RESPONSE_APPLY);
    gtk_style_context_add_class(gtk_widget_get_style_context(apply),"suggested-action");
    GtkWidget *body = gtk_box_new(GTK_ORIENTATION_HORIZONTAL,0);
    gtk_container_set_border_width(GTK_CONTAINER(body),10);
    gtk_box_pack_start(GTK_BOX(gtk_dialog_get_content_area(GTK_DIALOG(w))),body,TRUE,TRUE,0);
    GtkStack *stack = GTK_STACK(gtk_stack_new());
    if (prefs.motion) gtk_stack_set_transition_type(stack,GTK_STACK_TRANSITION_TYPE_CROSSFADE);
    GtkWidget *nav = gtk_stack_sidebar_new();
    gtk_stack_sidebar_set_stack(GTK_STACK_SIDEBAR(nav),stack);
    gtk_box_pack_start(GTK_BOX(body),nav,FALSE,FALSE,0);
    gtk_box_pack_start(GTK_BOX(body),GTK_WIDGET(stack),TRUE,TRUE,0);

    GtkWidget *g = page(stack,"general",T("General","Общие"));
    GtkWidget *language = choice(g,0,T("Language","Язык"),prefs.language,
        (const char *[]){T("System","Системный"),"English","Русский",NULL});
    command(g,1,0,T("Capture","Снимок"),"--capture");
    command(g,1,1,T("Open PNG","Открыть PNG"),"--open");
    command(g,2,0,T("Screen recording","Запись экрана"),"--record");
    command(g,2,1,T("History","История"),"--history");
    note(g,3,T("Apply saves changes and closes Settings. New windows use the saved preferences.",
               "Кнопка «Применить» сохраняет изменения и закрывает настройки. Они действуют для новых окон."));
    if (!writable)
        note(g,4,T("Settings are damaged, newer or inaccessible. Defaults are active. The original file is preserved.",
                   "Файл настроек недоступен, повреждён или имеет новую версию. Включены исходные настройки. Файл сохранён."));

    g = page(stack,"capture",T("Capture","Снимок"));
    GtkWidget *action = choice(g,0,T("Enter action","Действие Enter"),prefs.action,
        (const char *[]){T("Copy","Копировать"),T("Save PNG","Сохранить PNG"),
            T("Copy and save","Копировать и сохранить"),T("Ask","Спросить"),
            T("Edit","Редактировать"),T("Recognize text","Распознать текст"),NULL});
    GtkWidget *delay = number(g,1,T("Delay in seconds","Задержка в секундах"),prefs.delay,0,60);
    GtkWidget *folder = text_field(g,2,T("PNG folder","Папка PNG"),prefs.folder);
    gtk_entry_set_placeholder_text(GTK_ENTRY(folder),T("Ask each time","Спрашивать каждый раз"));
    GtkWidget *select = gtk_button_new_with_label(T("Browse…","Выбрать…"));
    g_signal_connect(select,"clicked",G_CALLBACK(browse),folder);
    gtk_grid_attach(GTK_GRID(g),select,1,3,1,1);
    GtkWidget *pattern = text_field(g,4,T("Filename","Имя файла"),prefs.pattern);
    note(g,5,T("Use a trusted local folder. Name tokens include {date}, {time}, {mode}, {width}, {height}, {seq}.",
        "Выберите надёжную локальную папку. Шаблон имени может включать {date}, {time}, {mode}, {width}, {height}, {seq}."));
    GtkWidget *quality = number(g,6,T("JPEG quality","Качество JPEG"),prefs.quality,1,100);

    g = page(stack,"appearance",T("Appearance","Оформление"));
    GtkWidget *theme = choice(g,0,T("Theme","Тема"),prefs.theme,
        (const char *[]){T("System","Системная"),T("Light","Светлая"),T("Dark","Тёмная"),NULL});
    GdkRGBA color;
    gdk_rgba_parse(&color,prefs.accent);
    GtkWidget *accent = gtk_color_button_new_with_rgba(&color);
    row(g,1,T("Accent","Акцент"),accent);
    GtkWidget *motion = toggle(g,2,T("Interface animations","Анимации интерфейса"),prefs.motion);
    GtkWidget *sound = toggle(g,3,T("Output sound","Звук при выводе"),prefs.sound);

    g = page(stack,"history",T("History","История"));
    GtkWidget *history = toggle(g,0,T("Keep local screenshots","Хранить снимки локально"),prefs.history);
    GtkWidget *retain = number(g,1,T("Entry limit","Лимит записей"),prefs.retain,1,100);
    note(g,2,T("History can keep originals before editing or redaction. Turning it off leaves saved entries intact. Delete them separately.",
        "История может хранить оригиналы до редактирования или скрытия данных. Выключение истории не удаляет снимки. Удалите их отдельно."));
    g_autofree char *storage = g_build_filename(g_get_user_data_dir(),"kirizen","history",NULL);
    note(g,3,storage);
    command(g,4,0,T("Browse history","Открыть историю"),"--history");

    g = page(stack,"listener",T("Shortcuts & login","Клавиши и вход"));
    GtkWidget *hotkey = text_field(g,0,T("Capture shortcut","Клавиши снимка"),prefs.hotkey);
    note(g,1,T("Example <Control><Shift>F8. Ctrl+Shift+F9 quits. Wayland may ask you to choose shortcuts. Restart the listener after changes.",
        "Пример <Control><Shift>F8. Выход — Ctrl+Shift+F9. Wayland может предложить выбор клавиш. Перезапустите слушатель после изменений."));
    GtkWidget *tray = toggle(g,2,T("Tray icon when available","Значок в трее при наличии"),prefs.tray);
    command(g,3,0,T("Start listener","Запустить слушатель"),"--listen");
    command(g,3,1,T("Stop listener","Остановить слушатель"),NULL);
    GtkWidget *login = gtk_button_new();
    login_action(GTK_BUTTON(login),NULL);
    row(g,4,T("Autostart","Автозапуск"),login);
    g_signal_connect(login,"clicked",G_CALLBACK(login_action),GINT_TO_POINTER(1));
    note(g,5,T("Login changes take effect immediately after confirmation. Use the native binary in a trusted, permanent location.",
               "Изменения автозапуска действуют сразу после подтверждения. Используйте обычный исполняемый файл в постоянной надёжной папке."));

    gtk_widget_show_all(w);
    while (gtk_dialog_run(GTK_DIALOG(w)) == GTK_RESPONSE_APPLY) {
        Settings next = prefs;
        next.language = gtk_combo_box_get_active(GTK_COMBO_BOX(language));
        next.action = gtk_combo_box_get_active(GTK_COMBO_BOX(action));
        next.delay = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(delay));
        next.quality = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(quality));
        next.theme = gtk_combo_box_get_active(GTK_COMBO_BOX(theme));
        gtk_color_chooser_get_rgba(GTK_COLOR_CHOOSER(accent),&color);
        g_snprintf(next.accent,sizeof next.accent,"#%02x%02x%02x",
            (unsigned)(color.red*255+.5),(unsigned)(color.green*255+.5),(unsigned)(color.blue*255+.5));
        next.sound = gtk_switch_get_active(GTK_SWITCH(sound));
        next.motion = gtk_switch_get_active(GTK_SWITCH(motion));
        next.tray = gtk_switch_get_active(GTK_SWITCH(tray));
        next.history = gtk_switch_get_active(GTK_SWITCH(history));
        next.retain = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(retain));
#define TOO_LONG(field) (g_strlcpy(next.field,gtk_entry_get_text(GTK_ENTRY(field)),sizeof next.field) >= sizeof next.field)
        if (TOO_LONG(hotkey) || !hotkey_valid(next.hotkey)) {
            fail(T("Choose two modifiers and a letter, digit or function key.",
                   "Выберите два модификатора и букву, цифру или функциональную клавишу."));
        } else if (TOO_LONG(folder) || TOO_LONG(pattern) || !valid(&next) ||
                   (*next.folder && !g_file_test(next.folder,G_FILE_TEST_IS_DIR))) {
            fail(T("Check the existing folder and filename template.",
                   "Проверьте путь к существующей папке и шаблон имени файла."));
        } else if (save_settings(&next)) {
            fail(T("Settings changed elsewhere or could not be saved. Reopen Settings.",
                   "Настройки изменились или не сохранены. Откройте настройки заново."));
        } else break;
#undef TOO_LONG
    }
    gtk_widget_destroy(w);
}
#endif
