#include "kz.h"
#include <gtk/gtk.h>
#include <string.h>
#include <math.h>

static void feedback(void) {
    if(prefs.sound) gdk_display_beep(gdk_display_get_default());
}
static int handoff(GtkClipboard *cb) {
    // X11 SAVE_TARGETS may let an external manager keep a copy. Wayland has
    // no portable promise. Keep the owner available in a visible, dismissible
    // window so a user can paste without a manager or background service.
    gtk_clipboard_set_can_store(cb,NULL,0);
    gtk_clipboard_store(cb);
    feedback();
    GtkWidget *dialog=gtk_message_dialog_new(NULL,GTK_DIALOG_MODAL,GTK_MESSAGE_INFO,GTK_BUTTONS_CLOSE,
        "%s",T("Paste now. Closing this window can end clipboard access unless your desktop keeps a copy.",
               "Вставьте сейчас. После закрытия буфер обмена может очиститься, если система не хранит копию."));
    gtk_window_set_title(GTK_WINDOW(dialog),T("Kirizen · Clipboard","Kirizen · Буфер обмена"));
    gtk_dialog_run(GTK_DIALOG(dialog));
    gtk_widget_destroy(dialog);
    return 0;
}
int copy_text(const char *text) {
    if(!text || !g_utf8_validate(text,-1,NULL)) return -1;
    GtkClipboard *cb=gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
    gtk_clipboard_set_text(cb,text,-1);
    return handoff(cb);
}
int copy_image(Doc *doc) {
    Pixels p=doc_view(doc);
    GdkPixbuf *pix=gdk_pixbuf_new(GDK_COLORSPACE_RGB,TRUE,8,p.w,p.h);
    if(!pix) {
        fail(T("Cannot allocate clipboard image","Не хватает памяти для буфера обмена"));
        return -1;
    }
    for(int y=0;y<p.h;y++) {
        unsigned char *dst=gdk_pixbuf_get_pixels(pix)+y*gdk_pixbuf_get_rowstride(pix);
        const unsigned char *src=p.pixels+4*p.w*y;
        for(int x=0;x<p.w;x++,src+=4,dst+=4) {
            dst[3]=p.alpha?src[3]:255;
            for(int i=0;i<3;i++) dst[i]=dst[3]?src[2-i]:0;
        }
    }
    GtkClipboard *cb=gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
    gtk_clipboard_set_image(cb,pix);
    g_object_unref(pix);
    return handoff(cb);
}

int save_image(Doc *doc,const char *ext,int automatic,const char *mode) {
    Pixels p=doc_view(doc);
    if(p.alpha && !strcmp(ext,"jpg") &&
       !confirm(T("JPEG replaces transparency with white. Continue?",
                  "В JPEG прозрачность заменится белым цветом. Продолжить?"))) return 1;
    if(automatic && *prefs.folder && !strcmp(ext,"png")) {
        GDateTime *now=g_date_time_new_now_utc();
        g_autofree char *date=g_date_time_format(now,"%Y%m%d");
        g_autofree char *time=g_date_time_format(now,"%H%M%S-%fZ");
        g_date_time_unref(now);
        for(int seq=1;seq<=999;seq++) {
            char name[520];
            if(make_name(name,sizeof name,prefs.pattern,date,time,p.w,p.h,mode,seq)) break;
            g_autofree char *leaf=g_strconcat(name,".png",NULL);
            g_autofree char *path=g_build_filename(prefs.folder,leaf,NULL);
            int rc=doc_save(doc,path,prefs.quality,1);
            if(rc==2){fail(T("Saved. Check the folder for a leftover stage.","Сохранено. Проверьте папку на наличие временного файла."));return 0;}
            if(!rc){feedback();return 0;}
            if(rc!=1||!strstr(prefs.pattern,"{seq}")) break;
        }
        fail(T("Automatic save failed. Choose a new file.","Автосохранение не удалось. Выберите новый файл."));
    }
    for(;;) {
        g_autofree char *path=choose_path(ext,1);
        if(!path) return 1;
        int rc=doc_save(doc,path,prefs.quality,1);
        if(rc==2){fail(T("Saved. Check the folder for a leftover stage.","Сохранено. Проверьте папку на наличие временного файла."));return 0;}
            if(!rc){feedback();return 0;}
        if(rc!=1) {
            fail(T("Could not save. Check the image size, folder, free space and hard-link support.",
                   "Не удалось сохранить. Проверьте размер, папку, место и поддержку жёстких ссылок."));
            return -1;
        }
        fail(T("Name taken. Choose another.","Имя занято. Выберите другое."));
    }
}
void color_info(unsigned rgb) {
    unsigned r=rgb>>16,g=(rgb>>8)&255,b=rgb&255;
    double h,s,v;
    gtk_rgb_to_hsv(r/255.,g/255.,b/255.,&h,&s,&v);
    char labels[3][64];
    g_snprintf(labels[0],64,"#%06X",rgb);
    g_snprintf(labels[1],64,"RGB(%u, %u, %u)",r,g,b);
    g_snprintf(labels[2],64,"HSV(%ld°, %ld%%, %ld%%)",lround(h*360)%360,lround(s*100),lround(v*100));
    GtkWidget *dlg=gtk_dialog_new_with_buttons(T("Copy color","Копировать цвет"),NULL,GTK_DIALOG_MODAL,
        T("Cancel","Отмена"),GTK_RESPONSE_CANCEL,NULL);
    for(int i=0;i<3;i++) gtk_dialog_add_button(GTK_DIALOG(dlg),labels[i],i);
    int which=gtk_dialog_run(GTK_DIALOG(dlg));
    gtk_widget_destroy(dlg);
    if(which>=0 && which<3) copy_text(labels[which]);
}
