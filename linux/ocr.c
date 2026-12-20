/* On-demand offline Tesseract. Pass only an image and a fixed language code
 * to a system executable. No shell, image filename or persisted OCR result. */
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "kz.h"
#include <gtk/gtk.h>
#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <unistd.h>

#define ENGINE "/usr/bin/tesseract"
enum { MAX_TEXT = 256 * 1024, ENGLISH = 1, RUSSIAN = 2, SELECTION = 3, ALL = 4 };

/* Bound the child before exec, including any pathological recognition output.
 * The child's only regular output descriptor is an anonymous memory file. */
static void limits(gpointer unused) {
    (void)unused;
    struct rlimit size={MAX_TEXT,MAX_TEXT}, core={0,0}, memory={1U<<30,1U<<30};
    if(setrlimit(RLIMIT_FSIZE,&size) || setrlimit(RLIMIT_CORE,&core) ||
       setrlimit(RLIMIT_AS,&memory)) _exit(125);
}

static int send_bytes(int fd,const void *bytes,size_t n) {
    const unsigned char *p=bytes;
    while(n) {
        ssize_t sent=write(fd,p,n);
        if(sent<0 && errno==EINTR) continue;
        if(sent<=0) return 0;
        p+=sent;
        n-=(size_t)sent;
    }
    return 1;
}

/* P6 input is tightly packed RGB. Composite straight alpha on white so
 * invisible colour channels are never sent to recognition. */
static int ppm(int fd,Pixels img) {
    if(!img.pixels || img.w<1 || img.h<1 || img.w>16384 || img.h>16384 ||
       img.w*img.h>16*1024*1024) return 0;
    char header[64];
    int n=g_snprintf(header,sizeof header,"P6\n%d %d\n255\n",img.w,img.h);
    if(n<=0 || (size_t)n>=sizeof header || !send_bytes(fd,header,n)) return 0;
    g_autofree unsigned char *row=g_try_malloc_n(img.w,3);
    if(!row) return 0;
    const unsigned char *src=img.pixels;
    for(int y=0;y<img.h;y++) {
        for(int x=0;x<img.w;x++,src+=4) {
            unsigned a=img.alpha?src[3]:255;
            for(int c=0;c<3;c++)
                row[3*x+c]=(src[2-c]*a+255*(255-a)+127)/255;
        }
        if(!send_bytes(fd,row,3*img.w)) return 0;
    }
    return lseek(fd,0,SEEK_SET)==0 &&
           !fcntl(fd,F_ADD_SEALS,F_SEAL_WRITE|F_SEAL_SHRINK|F_SEAL_GROW|F_SEAL_SEAL);
}

typedef struct {
    GSubprocess *child;
    GtkDialog *progress;
    gboolean done,ok,expired;
} Request;

static gboolean expire(gpointer data) {
    Request *r=data;
    r->expired=TRUE;
    if(!r->done) g_subprocess_force_exit(r->child);
    return G_SOURCE_REMOVE;
}

static void finished(GObject *child,GAsyncResult *res,gpointer data) {
    Request *r=data;
    r->ok=g_subprocess_wait_check_finish(G_SUBPROCESS(child),res,NULL);
    r->done=TRUE;
    if(r->progress) gtk_dialog_response(r->progress,GTK_RESPONSE_APPLY);
}

static int run(GSubprocess *child,GtkWindow *parent,int *cancelled) {
    Request r={.child=child};
    if(parent) {
        r.progress=GTK_DIALOG(gtk_message_dialog_new(parent,GTK_DIALOG_MODAL,
            GTK_MESSAGE_INFO,GTK_BUTTONS_CANCEL,"%s",T("Reading text locally…","Распознавание текста…")));
        gtk_window_set_title(GTK_WINDOW(r.progress),"Kirizen · OCR");
    }
    guint timer=g_timeout_add(parent?30000:3000,expire,&r);
    g_subprocess_wait_check_async(child,NULL,finished,&r);
    if(r.progress) {
        if(gtk_dialog_run(r.progress)!=GTK_RESPONSE_APPLY) {
            *cancelled=1;
            if(!r.done) g_subprocess_force_exit(child);
        }
        gtk_widget_destroy(GTK_WIDGET(r.progress));
        r.progress=NULL;
    }
    /* Drain the one outstanding completion before its stack owner returns. */
    while(!r.done) g_main_context_iteration(NULL,TRUE);
    if(!r.expired) g_source_remove(timer);
    return r.ok && !r.expired && !*cancelled;
}

static char *execute(Doc *doc,const char *lang,GtkWindow *parent,int *cancelled) {
    if(access(ENGINE,X_OK)) return NULL;
    g_autoptr(GSubprocessLauncher) launcher=g_subprocess_launcher_new(G_SUBPROCESS_FLAGS_STDERR_SILENCE);
    g_subprocess_launcher_set_cwd(launcher,"/");
    g_subprocess_launcher_unsetenv(launcher,"TESSDATA_PREFIX");
    g_subprocess_launcher_setenv(launcher,"OMP_THREAD_LIMIT","2",TRUE);
    g_subprocess_launcher_set_child_setup(launcher,limits,NULL,NULL);
    if(doc) {
        int input=memfd_create("kirizen-ocr-in",MFD_CLOEXEC|MFD_ALLOW_SEALING);
        if(input<0) return NULL;
        g_subprocess_launcher_take_stdin_fd(launcher,input);
        if(!ppm(input,doc_view(doc))) return NULL;
    }
    int output=memfd_create("kirizen-ocr-out",MFD_CLOEXEC);
    if(output<0) return NULL;
    g_subprocess_launcher_take_stdout_fd(launcher,output);
    g_autoptr(GSubprocess) child=doc
        ?g_subprocess_launcher_spawn(launcher,NULL,ENGINE,"stdin","stdout","-l",lang,NULL)
        :g_subprocess_launcher_spawn(launcher,NULL,ENGINE,"--list-langs",NULL);
    if(!child || !run(child,parent,cancelled)) return NULL;
    /* The launcher still owns output. Accept only complete, bounded UTF-8. */
    struct stat s;
    if(fstat(output,&s) || s.st_size<0 || s.st_size>=MAX_TEXT) return NULL;
    g_autofree char *data=g_try_malloc(s.st_size+1);
    if(!data || pread(output,data,s.st_size,0)!=s.st_size ||
       !g_utf8_validate(data,s.st_size,NULL)) return NULL;
    data[s.st_size]=0;
    return g_steal_pointer(&data);
}

/* The UI and --diagnose share a single main-thread probe. A listed model
 * still needs to load successfully when recognition actually runs. */
static int models;
const char *ocr_status(void) {
    static const char *status;
    if(status) return status;
    if(access(ENGINE,X_OK)) return status="engine-missing";
    status="probe-failed";
    int cancelled=0;
    g_autofree char *list=execute(NULL,NULL,NULL,&cancelled);
    if(!list) return status;
    g_auto(GStrv) names=g_strsplit(list,"\n",-1);
    for(int i=0;names[i];i++) {
        char *name=g_strstrip(names[i]);
        if(!strcmp(name,"eng")) models|=ENGLISH;
        if(!strcmp(name,"rus")) models|=RUSSIAN;
    }
    return status=models ? "available" : "models-missing";
}

int ocr_available(const char *lang) {
    ocr_status();
    return lang && ((!strcmp(lang,"eng") && (models&ENGLISH)) ||
                    (!strcmp(lang,"rus") && (models&RUSSIAN)));
}

static void selection_changed(GtkTextBuffer *buf,GParamSpec *spec,GtkDialog *dialog) {
    (void)spec;
    gtk_dialog_set_response_sensitive(dialog,SELECTION,gtk_text_buffer_get_has_selection(buf));
}

static void read_clicked(GtkButton *button,GtkDialog *dialog) {
    (void)button;
    gtk_dialog_response(dialog,GTK_RESPONSE_APPLY);
}

static void copy_selection(GtkTextView *view,GtkDialog *dialog) {
    // Keep keyboard and menu copies on the same visible ownership path.
    g_signal_stop_emission_by_name(view,"copy-clipboard");
    gtk_dialog_response(dialog,SELECTION);
}

void recognize(Doc *doc) {
    const char *status=ocr_status();
    int eng=ocr_available("eng"),rus=ocr_available("rus");
    if(!eng && !rus) {
        if(!strcmp(status,"engine-missing"))
            fail(T("Local OCR requires an executable /usr/bin/tesseract.",
                   "Для локального распознавания нужен доступный для запуска /usr/bin/tesseract."));
        else if(!strcmp(status,"probe-failed"))
            fail(T("Could not query local languages. Check /usr/bin/tesseract --list-langs.",
                   "Не удалось получить список языков. Проверьте /usr/bin/tesseract --list-langs."));
        else fail(T("Tesseract needs English (eng) or Russian (rus) data in its system model directory.",
                    "В системном каталоге Tesseract нужны модели английского (eng) или русского (rus) языка."));
        return;
    }
    GtkWidget *dialog=gtk_dialog_new_with_buttons("Kirizen · OCR",NULL,GTK_DIALOG_MODAL,
        T("Copy selected","Копировать выделенное"),SELECTION,
        T("Copy all","Копировать всё"),ALL,T("Close","Закрыть"),GTK_RESPONSE_CLOSE,NULL);
    GtkDialog *d=GTK_DIALOG(dialog);
    gtk_window_set_default_size(GTK_WINDOW(dialog),620,400);
    GtkWidget *box=gtk_dialog_get_content_area(d);
    gtk_container_set_border_width(GTK_CONTAINER(box),12);
    gtk_box_set_spacing(GTK_BOX(box),8);
    GtkWidget *row=gtk_box_new(GTK_ORIENTATION_HORIZONTAL,8);
    GtkWidget *languages=gtk_combo_box_text_new();
    if(eng) gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(languages),"eng","English");
    if(rus) gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(languages),"rus","Русский");
    gtk_combo_box_set_active_id(GTK_COMBO_BOX(languages),rus && (russian || !eng)?"rus":"eng");
    GtkWidget *label=gtk_label_new_with_mnemonic(T("_Language","_Язык"));
    gtk_label_set_mnemonic_widget(GTK_LABEL(label),languages);
    GtkWidget *read=gtk_button_new_with_mnemonic(T("_Recognize","_Распознать"));
    gtk_style_context_add_class(gtk_widget_get_style_context(read),"suggested-action");
    g_signal_connect(read,"clicked",G_CALLBACK(read_clicked),d);
    gtk_box_pack_start(GTK_BOX(row),label,FALSE,FALSE,0);
    gtk_box_pack_start(GTK_BOX(row),languages,FALSE,FALSE,0);
    gtk_box_pack_end(GTK_BOX(row),read,FALSE,FALSE,0);
    gtk_box_pack_start(GTK_BOX(box),row,FALSE,FALSE,0);
    GtkWidget *hint=gtk_label_new(eng&&rus?T("Offline · Select a language and recognize","Локально · Выберите язык и запустите распознавание"):
        (eng?T("Russian data unavailable (rus)","Нет русской модели (rus)"):
             T("English data unavailable (eng)","Нет английской модели (eng)")));
    gtk_box_pack_start(GTK_BOX(box),hint,FALSE,FALSE,0);
    GtkWidget *scroll=gtk_scrolled_window_new(NULL,NULL);
    GtkWidget *view=gtk_text_view_new();
    g_signal_connect_object(view,"copy-clipboard",G_CALLBACK(copy_selection),d,0);
    gtk_text_view_set_editable(GTK_TEXT_VIEW(view),FALSE);
    gtk_text_view_set_accepts_tab(GTK_TEXT_VIEW(view),FALSE);
    gtk_text_view_set_wrap_mode(GTK_TEXT_VIEW(view),GTK_WRAP_WORD_CHAR);
    gtk_text_view_set_left_margin(GTK_TEXT_VIEW(view),10);
    gtk_text_view_set_right_margin(GTK_TEXT_VIEW(view),10);
    gtk_container_add(GTK_CONTAINER(scroll),view);
    gtk_box_pack_start(GTK_BOX(box),scroll,TRUE,TRUE,0);
    GtkTextBuffer *buf=gtk_text_view_get_buffer(GTK_TEXT_VIEW(view));
    g_signal_connect_object(buf,"notify::has-selection",G_CALLBACK(selection_changed),d,0);
    gtk_dialog_set_response_sensitive(d,ALL,FALSE);
    gtk_dialog_set_response_sensitive(d,SELECTION,FALSE);
    gtk_widget_show_all(dialog);
    gtk_widget_grab_focus(read);
    for(;;) {
        int action=gtk_dialog_run(d);
        if(action==GTK_RESPONSE_APPLY) {
            int cancelled=0;
            const char *lang=gtk_combo_box_get_active_id(GTK_COMBO_BOX(languages));
            g_autofree char *text=execute(doc,lang,GTK_WINDOW(dialog),&cancelled);
            if(cancelled) continue;
            if(!text) {
                fail(T("Local recognition failed or exceeded its limit. Try a smaller region.",
                       "Ошибка или превышен лимит распознавания. Выберите меньшую область."));
                continue;
            }
            gtk_text_buffer_set_text(buf,text,-1);
            gtk_dialog_set_response_sensitive(d,ALL,*text!=0);
            gtk_label_set_text(GTK_LABEL(hint),*text?T("Recognized text","Распознанный текст"):
                               T("No text detected","Текст не найден"));
            gtk_widget_grab_focus(view);
        } else if(action==SELECTION || action==ALL) {
            GtkTextIter start,end;
            if(action==ALL) gtk_text_buffer_get_bounds(buf,&start,&end);
            else if(!gtk_text_buffer_get_selection_bounds(buf,&start,&end)) continue;
            g_autofree char *text=gtk_text_buffer_get_text(buf,&start,&end,FALSE);
            if(*text) copy_text(text);
        } else break;
    }
    gtk_widget_destroy(dialog);
}
