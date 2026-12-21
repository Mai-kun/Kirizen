// GTK owns all controls on the main thread. No dynamic theme polling.
#include "kz.h"
#include <gtk/gtk.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>
#include <string.h>

int wayland(void) {
    const char *name=g_getenv("WAYLAND_DISPLAY");
    const char *session=g_getenv("XDG_SESSION_TYPE");
    return (name && *name) || g_getenv("WAYLAND_SOCKET") ||
           (session && !g_ascii_strcasecmp(session,"wayland"));
}

// An abstract namespace lock cannot leave a stale pidfile. No data protocol.
int take_lock(const char *name) {
    int fd=socket(AF_UNIX,SOCK_DGRAM|SOCK_CLOEXEC,0);
    if(fd<0) return -1;
    struct sockaddr_un a={.sun_family=AF_UNIX};
    int len=g_snprintf(a.sun_path+1,sizeof(a.sun_path)-1,"kirizen-%u-%s",getuid(),name);
    if(len<0 || (size_t)len>=sizeof(a.sun_path)-1 ||
       bind(fd,(struct sockaddr*)&a,offsetof(struct sockaddr_un,sun_path)+1+len)) {
        close(fd);
        return -1;
    }
    return fd;
}

static GtkWindow *owner(void) {
    GtkWindow *active=NULL;
    GList *list=gtk_window_list_toplevels();
    for(GList *p=list;p;p=p->next) if(gtk_window_is_active(p->data)) {active=p->data;break;}
    g_list_free(list);
    return active;
}
static int prompt(const char *message,int ask) {
    if(!gdk_display_get_default()) {g_printerr("%s\n",message);return 0;}
    GtkWidget *dialog=gtk_message_dialog_new(owner(),GTK_DIALOG_MODAL,
        ask?GTK_MESSAGE_QUESTION:GTK_MESSAGE_WARNING,
        ask?GTK_BUTTONS_YES_NO:GTK_BUTTONS_CLOSE,"%s",message);
    gtk_window_set_title(GTK_WINDOW(dialog),"Kirizen");
    if(ask) gtk_dialog_set_default_response(GTK_DIALOG(dialog),GTK_RESPONSE_NO);
    int answer=gtk_dialog_run(GTK_DIALOG(dialog));
    gtk_widget_destroy(dialog);
    return answer==GTK_RESPONSE_YES;
}
void fail(const char *message) {prompt(message,0);}
int confirm(const char *message) {return prompt(message,1);}

char *choose_path(const char *ext,int save) {
    GtkWidget *dialog=gtk_file_chooser_dialog_new(
        save?T("Save a new file","Сохранить новый файл"):T("Open PNG","Открыть PNG"),owner(),
        save?GTK_FILE_CHOOSER_ACTION_SAVE:GTK_FILE_CHOOSER_ACTION_OPEN,
        T("Cancel","Отмена"),GTK_RESPONSE_CANCEL,save?T("Save","Сохранить"):T("Open","Открыть"),
        GTK_RESPONSE_ACCEPT,NULL);
    GtkFileChooser *picker=GTK_FILE_CHOOSER(dialog);
    gtk_file_chooser_set_local_only(picker,TRUE);
    gtk_file_chooser_set_create_folders(picker,FALSE);
    g_autofree char *pattern=g_strdup_printf("*.%s",ext);
    GtkFileFilter *filter=gtk_file_filter_new();
    gtk_file_filter_add_pattern(filter,pattern);
    gtk_file_filter_set_name(filter,pattern);
    gtk_file_chooser_add_filter(picker,filter);
    if(save) {
        g_autofree char *name=g_strdup_printf("Kirizen.%s",ext);
        gtk_file_chooser_set_current_name(picker,name);
    }
    char *result=NULL;
    while(gtk_dialog_run(GTK_DIALOG(dialog))==GTK_RESPONSE_ACCEPT) {
        result=gtk_file_chooser_get_filename(picker);
        if(!result) break;
        if(!g_str_has_suffix(result,pattern+1)) {
            g_autofree char *old=result;
            result=g_strconcat(old,pattern+1,NULL);
        }
        if(!save || !g_file_test(result,G_FILE_TEST_EXISTS)) break;
        fail(T("Choose a new name. Existing files are never replaced.",
               "Выберите новое имя. Существующие файлы не заменяются."));
        g_clear_pointer(&result,g_free);
    }
    gtk_widget_destroy(dialog);
    return result;
}

void style_init(void) {
    GtkSettings *s=gtk_settings_get_default();
    g_object_set(s,"gtk-recent-files-enabled",FALSE,NULL);
    if(!prefs.motion) g_object_set(s,"gtk-enable-animations",FALSE,NULL);
    g_autofree char *theme=NULL;
    g_object_get(s,"gtk-theme-name",&theme,NULL);
    if(theme&&strstr(theme,"HighContrast")) return;
    if(prefs.theme) g_object_set(s,"gtk-application-prefer-dark-theme",prefs.theme==2,NULL);
    GdkRGBA c;
    if(!gdk_rgba_parse(&c,prefs.accent)) return;
    const char *ink=0.2126*c.red+0.7152*c.green+0.0722*c.blue>0.57?"#111111":"white";
    g_autofree char *style=g_strdup_printf(
       "button, entry, spinbutton {border-radius: 6px; min-height: 24px;}"
       "button:checked, .suggested-action {background-image:none;background-color:%s;color:%s;}"
       "button:focus, entry:focus, combobox:focus, scale:focus, checkbutton:focus {"
       "outline-style:solid;outline-width:2px;outline-color:%s;outline-offset:-2px;}"
       "notebook tab:checked {box-shadow:inset 0 -2px %s;}",prefs.accent,ink,prefs.accent,prefs.accent);
    GtkCssProvider *provider=gtk_css_provider_new();
    gtk_css_provider_load_from_data(provider,style,-1,NULL);
    gtk_style_context_add_provider_for_screen(gdk_screen_get_default(),GTK_STYLE_PROVIDER(provider),
                                              GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
    g_object_unref(provider);
}

#ifdef KZ_LISTENER
// Rust writes at most 2048 bytes including NUL and holds no GTK pointers.
// 0 manual check, 1 notify, 2 unattended, 3 accept an offered release.
extern void kz_update_check(int ru,int mode,char *out);
extern size_t kz_transfer(int cancel);
void updates_show(GtkWindow *owner,int mode);
static void check_worker(GTask *task,gpointer object,gpointer data,GCancellable *cancel) {
    (void)object; (void)cancel;
    char *result=g_malloc0(2048);
    int flags=GPOINTER_TO_INT(data);
    kz_update_check(flags&1,flags>>1,result);
    g_task_return_pointer(task,result,g_free);
}
static gboolean checking;
void updates_drain(void) {
    // Let the bounded check or download finish before re-reading policy.
    while(checking) g_main_context_iteration(NULL,TRUE);
}
static void check_done(GObject *owner,GAsyncResult *res,gpointer data) {
    (void)data;
    int mode=GPOINTER_TO_INT(g_task_get_task_data(G_TASK(res)))>>1;
    g_autofree char *text=g_task_propagate_pointer(G_TASK(res),NULL);
    gboolean visible=gtk_widget_get_visible(GTK_WIDGET(owner));
    gboolean offer=text && *text=='+';
    gboolean accepted=FALSE;
    // Closing Settings dismisses a pending offer. Still report a download
    // result when the user has already authorized it.
    if(text && *text && (visible || (!offer && mode>=2))) {
        g_autoptr(GtkWidget) dialog=g_object_ref_sink(gtk_message_dialog_new(visible?GTK_WINDOW(owner):NULL,
            GTK_DIALOG_MODAL|GTK_DIALOG_DESTROY_WITH_PARENT,
            offer?GTK_MESSAGE_QUESTION:GTK_MESSAGE_INFO,offer?GTK_BUTTONS_YES_NO:GTK_BUTTONS_CLOSE,
            "%s",offer?text+1:text));
        gtk_window_set_title(GTK_WINDOW(dialog),T("Kirizen · Updates","Kirizen · Обновления"));
        if(offer) gtk_dialog_set_default_response(GTK_DIALOG(dialog),GTK_RESPONSE_NO);
        accepted=gtk_dialog_run(GTK_DIALOG(dialog))==GTK_RESPONSE_YES;
        gtk_widget_destroy(dialog);
    }
    checking=FALSE;
    if(offer && accepted && gtk_widget_get_visible(GTK_WIDGET(owner)))
        updates_show(GTK_WINDOW(owner),3);
}
void updates_show(GtkWindow *owner,int mode) {
    if(checking) {
        if(!mode) {
            g_autofree char *msg=g_strdup_printf(T("Received %zu KiB. Cancel this update?",
                "Получено %zu КиБ. Отменить обновление?"),kz_transfer(0)/1024);
            if(confirm(msg)) kz_transfer(1);
        }
        return;
    }
    kz_transfer(-1);
    checking=TRUE;
    GTask *task=g_task_new(owner,NULL,check_done,NULL);
    g_task_set_task_data(task,GINT_TO_POINTER((!!russian)|(mode<<1)),NULL);
    g_task_run_in_thread(task,check_worker);
    g_object_unref(task);
}
#endif
