#define _GNU_SOURCE
#include "kz.h"
#include <gtk/gtk.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <unistd.h>
#include <stdlib.h>
#include <string.h>

// Shared by all running tools. Only Settings can request an exclusive
// installation after its last update worker has completed.
extern int kz_lease(void);
extern int kz_image_identity(void);
#ifndef KZ_RECORDER
extern int kz_update_commit(int policy);
#endif

// AppRun keeps its mount live until all launched Kirizen processes have
// closed this inherited writer. Only propagate it to known sibling programs.
static int lease, pins;
static void inherit_lease(void) {
    struct stat s;
    // The pinned loader opens its executable on 6 and its AppDir on 7
    // before either exec path. Only known sibling tools can inherit them.
    if(!g_strcmp0(g_getenv("KIRIZEN_APPIMAGE_PINNED"),"1")) {
        int image=fcntl(6,F_SETFD,FD_CLOEXEC),directory=fcntl(7,F_SETFD,FD_CLOEXEC);
        pins=!image && !directory && !fstat(6,&s) && S_ISREG(s.st_mode) &&
             !fstat(7,&s) && S_ISDIR(s.st_mode);
    }
    if(!g_strcmp0(g_getenv("KIRIZEN_APPIMAGE_LEASE"),"1") &&
       !fstat(4,&s) && S_ISFIFO(s.st_mode) && (fcntl(4,F_GETFL)&O_ACCMODE)==O_WRONLY &&
       fcntl(4,F_SETFD,FD_CLOEXEC)==0) lease=1;
}
static int diagnostics(void) {
    if(pins || g_getenv("APPIMAGE")) g_print("image_identity=%d\n",kz_image_identity());
    g_print("session=%s x11_root=%d Screenshot=%d ScreenCast=%d GlobalShortcuts=%d\n",
            wayland()?"wayland":(getenv("DISPLAY")?"x11":"headless"),x11_available(),
            portal_version("Screenshot"),portal_version("ScreenCast"),portal_version("GlobalShortcuts"));
#ifdef KZ_RECORDER
    Device devices[64];
    int n=audio_list(devices,64),inputs=0,monitors=0;
    for(int i=0;i<n;i++) {if(devices[i].monitor) monitors++;else inputs++;}
    const char *mp4=video_encoder(0),*gif=video_encoder(1);
    RecPrefs profile;
    g_print("aac=%d recorder_preferences=%s\n",audio_encoder(),rec_load(&profile)?"invalid":"valid");
    g_print("h264=%s gif=%s pulse=%d monitors=%d inputs=%d pipewire=requires-grant\n",
             mp4?mp4:"-",gif?gif:"-",n>=0,monitors,inputs);
    if(encoder_issue()) g_print("%s\n",encoder_issue());
#else
    g_print("ocr=%s required=/usr/bin/tesseract models=eng,rus\n",ocr_status());
    g_print("ocr_eng=%d ocr_rus=%d clipboard_display=%d preferences=%s\n",
            ocr_available("eng"),ocr_available("rus"),gtk_init_check(NULL,NULL),
            load_settings()?"invalid":"valid");
#endif
    return 0;
}
#ifndef KZ_RECORDER
static char *sibling(const char *name) {
    g_autofree char *exe=g_file_read_link("/proc/self/exe",NULL);
    if(!exe) return NULL;
    g_autofree char *dir=g_path_get_dirname(exe);
    return g_build_filename(dir,name,NULL);
}

// Only the running listener owns the previous rectangle. Exactly this fd
// crosses exec for its capture worker. It never contains screenshot data.
typedef struct {uint64_t id; int w,h; Box box;} Previous;
static int memory=-1;
static int resident;
int launch(const char *action) {
    g_autofree char *exe=sibling("kirizen");
    if(!exe) return -1;
    int pass=resident && memory>=0 && !strcmp(action,"--capture");
    const char *args[]={exe,pass?"--session-capture":action,NULL};
    int source[4]={0},dest[4]={0},n=0,ok=0;
    if(pass) dest[n++]=3;
    if(lease) dest[n++]=4;
    if(pins) {dest[n++]=6;dest[n++]=7;}
    int i=0;
    for(;i<n;i++) {
        source[i]=fcntl(dest[i]==3?memory:dest[i],F_DUPFD_CLOEXEC,8);
        if(source[i]<0) break;
    }
    if(i==n) ok=g_spawn_async_with_pipes_and_fds(NULL,args,NULL,G_SPAWN_DEFAULT,NULL,NULL,
        -1,-1,-1,source,dest,n,NULL,NULL,NULL,NULL,NULL);
    while(i>0) close(source[--i]);
    return ok?0:-1;
}

static int choose_action(void) {
    GtkWidget *dialog=gtk_dialog_new_with_buttons(T("Use selection","Действие"),NULL,
        GTK_DIALOG_MODAL,T("Cancel","Отмена"),GTK_RESPONSE_CANCEL,NULL);
    const char *commands[]={T("Copy","Копировать"),T("Save","Сохранить"),T("Both","Оба"),
                            NULL,T("Edit","Изменить"),T("OCR","Распознать")};
    for(int i=0;i<=OCR;i++) if(commands[i]) gtk_dialog_add_button(GTK_DIALOG(dialog),commands[i],i);
    int choice=gtk_dialog_run(GTK_DIALOG(dialog));
    gtk_widget_destroy(dialog);
    return choice;
}
static gboolean ready(gpointer data) {
    gtk_dialog_response(GTK_DIALOG(data),GTK_RESPONSE_ACCEPT);
    return G_SOURCE_REMOVE;
}
static int delay(int seconds) {
    if(!seconds)return 1;
    GtkWidget *dlg=gtk_message_dialog_new(NULL,GTK_DIALOG_MODAL,GTK_MESSAGE_INFO,GTK_BUTTONS_CANCEL,
        T("Capture in %d s","Снимок через %d с"),seconds);
    guint timer=g_timeout_add(1000*seconds,ready,dlg);
    int ok=gtk_dialog_run(GTK_DIALOG(dlg))==GTK_RESPONSE_ACCEPT;
    if(!ok)g_source_remove(timer);
    gtk_widget_destroy(dlg);
    gdk_display_sync(gdk_display_get_default());
    return ok;
}

// Fail closed if a new top-level rectangle obscures any part of the target.
static int covering(const Frame *f,Box b) {
    for(int i=0;i<f->nw;i++) {
        Box a=f->windows[i];
        if(a.x+a.w<=b.x || a.y+a.h<=b.y || b.x+b.w<=a.x || b.y+b.h<=a.y) continue;
        return a.x<=b.x && a.y<=b.y && a.x+a.w>=b.x+b.w && a.y+a.h>=b.y+b.h ? i : -1;
    }
    return -1;
}
// Only the user scrolls. Each new read needs an explicit action.
static int scrolling(Doc *doc,const Frame *original,Box box) {
    int target=covering(original,box);
    if(target<0) {
        fail(T("Choose an unobscured region inside one window.",
               "Выберите видимую область внутри одного окна."));
        return 0;
    }
    gint64 end=g_get_monotonic_time()+120*G_USEC_PER_SEC;
    for(int n=1;n<32;n++) {
        GtkWidget *dlg=gtk_dialog_new_with_buttons(T("Scroll a little, then add a view","Прокрутите немного и добавьте кадр"),
            NULL,GTK_DIALOG_MODAL,T("Discard","Отменить"),GTK_RESPONSE_CANCEL,
            T("Finish","Завершить"),GTK_RESPONSE_OK,T("Add view","Добавить"),GTK_RESPONSE_APPLY,NULL);
        int next=gtk_dialog_run(GTK_DIALOG(dlg));
        gtk_widget_destroy(dlg);
        if(next!=GTK_RESPONSE_APPLY) return next==GTK_RESPONSE_OK;
        gdk_display_sync(gdk_display_get_default());
        g_usleep(150000);
        Frame f={0};
        int ok=g_get_monotonic_time()<end && !x11_grab(&f,0) && f.w==original->w &&
            f.h==original->h && f.topology==original->topology;
        int top=ok?covering(&f,box):-1;
        ok=top>=0 && original->ids[target]==f.ids[top] &&
           !memcmp(&original->windows[target],&f.windows[top],sizeof(Box));
        int rc=ok?doc_append(doc,f.data,f.bytes,f.w,f.h,box):-1;
        free(f.data);
        if(rc<0) return confirm(T("Cannot verify the join. Keep only the previous views?",
                                   "Стык не подтверждён. Оставить только предыдущие кадры?"));
        if(rc>0) break;
    }
    return 1;
}

static int capture(void) {
    int lock=take_lock("select");
    if(lock<0){g_printerr("%s\n",T("Selection busy","Выбор уже активен"));return 1;}
    Frame f={0};
    int result=0;
    if(!delay(prefs.delay)) goto end;
    if(wayland()&&!confirm(T("Your desktop portal may retain a screenshot file even with history disabled. Continue?",
        "Портал может оставить файл снимка даже при выключенной истории. Продолжить?"))) goto end;
    int rc=wayland()?portal_grab(&f):x11_grab(&f,0);
    if(rc) {
        if(rc<0) fail(wayland()?T("An interactive Screenshot portal and readable local PNG are required.",
                                 "Требуются портал Screenshot с выбором и доступный локальный PNG."):
                               T("A local 24-bit X11 desktop is required.","Требуется локальный 24-битный экран X11."));
        result=rc<0;
        goto end;
    }
    Point points[8192];
    int count=0;
    Box box={0};
    Previous prev;
    if(memory>=0 && !wayland() && pread(memory,&prev,sizeof prev,0)==sizeof prev &&
        prev.id==f.topology && prev.w==f.w && prev.h==f.h) box=prev.box;
    int action=select_region(&f,&box,points,&count,0);
    if(action<0) goto end;
    if(action==PICK) {
        const unsigned char *p=f.data+4*((size_t)box.y*f.w+box.x);
        unsigned rgb=(p[2]<<16)|(p[1]<<8)|p[0];
        free(f.data);f.data=NULL;
        color_info(rgb);
        goto end;
    }
    if(!count && memory>=0 && !wayland()) {
        prev=(Previous){f.topology,f.w,f.h,box};
        if(pwrite(memory,&prev,sizeof prev,0)!=sizeof prev)g_printerr("Region recall unavailable\n");
    }
    Doc *doc=doc_crop(f.data,f.bytes,f.w,f.h,box,points,count);
    free(f.data);f.data=NULL;
    if(!doc){fail(T("Invalid or oversized crop","Недопустимый или слишком большой фрагмент"));result=1;goto end;}
    int scroll=action==SCROLL;
    if(scroll) action=!wayland()&&!count&&scrolling(doc,&f,box)?EDIT:-1;
    close(lock);lock=-1;
    if(action==ASK)action=choose_action();
    if(action>=0)remember(doc);
    if(action==COPY||action==BOTH)result=copy_image(doc)!=0;
    if(action==SAVE||action==BOTH)
        result|=save_image(doc,"png",1,count?"freeform":box.w==f.w&&box.h==f.h?"desktop":"region")<0;
    if(action==EDIT)edit_window(doc);
    if(action==OCR)recognize(doc);
    doc_drop(doc);
end:
    free(f.data);
    if(lock>=0)close(lock);
    return result;
}
#endif

int main(int argc,char **argv) {
    const char *arg=argc>1?argv[1]:"--capture";
    inherit_lease();
    g_set_prgname("kirizen");
    if(kz_lease()) {
        load_settings();
        const char *reason=T("Cannot lock this installation. Wait for any update to finish and check file permissions.",
                             "Не удалось заблокировать файлы программы. Дождитесь завершения обновления и проверьте права доступа.");
        if(gtk_init_check(NULL,NULL)) fail(reason);
        else g_printerr("%s\n",reason);
        return 1;
    }
    if(!strcmp(arg,"--diagnose"))return diagnostics();
#ifndef KZ_RECORDER
    if(!strcmp(arg,"--quit"))return listener_quit()!=0;
    if(!strcmp(arg,"--record")) {
#ifdef KZ_STILLS_ONLY
        load_settings();
        g_printerr("%s\n",T("This edition does not include screen recording.",
                           "В этой версии нет записи экрана."));
        return 2;
#else
        g_autofree char *file=sibling("kirizen-recorder");
        if(file && (!lease || fcntl(4,F_SETFD,0)==0) &&
           (!pins || (!fcntl(6,F_SETFD,0) && !fcntl(7,F_SETFD,0))))
            execl(file,file,(char*)NULL);
        inherit_lease(); // Restore close-on-exec if exec failed.
        load_settings();
        const char *why=T("Cannot start the recorder. For a migrated archive, choose Check for updates in Settings to add it. Otherwise check the host libraries.",
                          "Не удалось запустить запись. После перехода со старого архива выберите проверку обновлений в настройках для установки записи. Также проверьте системные библиотеки.");
        if(gtk_init_check(NULL,NULL))fail(why);
        else g_printerr("%s\n",why);
        return 1;
#endif
    }
    if(!strcmp(arg,"--session-capture")) {
        int seals=fcntl(3,F_GET_SEALS);
        if(seals!=(F_SEAL_SHRINK|F_SEAL_GROW|F_SEAL_SEAL)) return 1;
        memory=3;
        fcntl(memory,F_SETFD,FD_CLOEXEC);
    }
    resident=!strcmp(arg,"--listen") || !strcmp(arg,"--listen-settings");
#endif
    int invalid=load_settings();
#ifndef KZ_RECORDER
    if(!invalid&&resident&&!prefs.tray)goto listen;
#endif
    if(!gtk_init_check(NULL,NULL)) {
        g_printerr("%s\n",T("No local graphical session","Нет локального графического сеанса"));
        return 1;
    }
    style_init();
#ifndef KZ_RECORDER
    if(invalid&&!strcmp(arg,"--settings")) {settings_window();return 1;}
#endif
    if(invalid) {
        fail(T("Invalid or inaccessible settings. Preserve the file and restore a valid configuration.",
               "Настройки повреждены или недоступны. Сохраните файл и восстановите рабочие настройки."));
        return 1;
    }
#ifdef KZ_RECORDER
    int lock=take_lock("record");
    if(lock<0){fail(T("Recorder already open","Запись уже открыта"));return 1;}
    int code=recording_window();
    close(lock);
    return code;
#else
    if(!strcmp(arg,"--capture") || !strcmp(arg,"--session-capture"))return capture();
    if(!strcmp(arg,"--settings")) {
        settings_window();
        // Never install with stale consent or a fallback policy after a
        // concurrent change, including one made while downloading.
        if(load_settings()) {
            fail(T("Could not read the saved update policy. No update was installed.",
                   "Не удалось прочитать сохранённые настройки обновлений. Обновление не установлено."));
            return 1;
        }
        if(kz_update_commit(prefs.updates)) {
            fail(T("Could not install the update. Close other Kirizen windows, stop the listener, check folder permissions and try again.",
                   "Не удалось установить обновление. Закройте другие окна Kirizen, остановите слушатель, проверьте права доступа к папке и повторите попытку."));
            return 1;
        }
    }
    else if(!strcmp(arg,"--history"))history_window();
    else if(!strcmp(arg,"--open")) {
        g_autofree char *file=argc==3?g_canonicalize_filename(argv[2],NULL):choose_path("png",0);
        if(file) {
            Doc *doc=doc_open(file);
            if(!doc){fail(T("Cannot open this PNG","Не удалось открыть PNG"));return 1;}
            edit_window(doc);
            doc_drop(doc);
        }
    } else if(resident) {
listen:
        memory=memfd_create("kirizen-region",MFD_CLOEXEC|MFD_ALLOW_SEALING);
        if(memory>=0&&(ftruncate(memory,sizeof(Previous))||
           fcntl(memory,F_ADD_SEALS,F_SEAL_SHRINK|F_SEAL_GROW|F_SEAL_SEAL)<0)){
            close(memory);memory=-1;
        }
        int code=listener(!strcmp(arg,"--listen-settings"));
        if(memory>=0)close(memory);
        return code;
    } else {
        g_printerr("kirizen [--capture | --listen | --quit | --settings | "
#ifndef KZ_STILLS_ONLY
                   "--record | "
#endif
                   "--history | --open [PNG] | --diagnose]\n");
        return 2;
    }
    return 0;
#endif
}
