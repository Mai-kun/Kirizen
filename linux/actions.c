#include "kz.h"
#include <gtk/gtk.h>
#include <string.h>
#include <math.h>

static void feedback(void) {
    if(prefs.sound) gdk_display_beep(gdk_display_get_default());
}
// A provider can be asked for data after a dialog closes or its document
// changes. GTK holds a detached payload until it calls release_offer.
typedef struct {
    char *text;
    GdkPixbuf *image;
} Offer;

static void provide(GtkClipboard *cb,GtkSelectionData *selection,guint info,gpointer data) {
    (void)cb; (void)info;
    Offer *o=data;
    if(o->image) gtk_selection_data_set_pixbuf(selection,o->image);
    else gtk_selection_data_set_text(selection,o->text,-1);
}

static void release_offer(GtkClipboard *cb,gpointer data) {
    (void)cb;
    Offer *o=data;
    g_clear_object(&o->image);
    g_free(o->text);
    g_free(o);
}

static int handoff(Offer *offer) {
    GtkClipboard *cb=gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
    GtkTargetList *list=gtk_target_list_new(NULL,0);
    if(offer->image) gtk_target_list_add_image_targets(list,0,TRUE);
    else gtk_target_list_add_text_targets(list,0);
    gint count=0;
    GtkTargetEntry *targets=gtk_target_table_new_from_list(list,&count);
    gtk_target_list_unref(list);
    gboolean registered=cb && count>0 && gtk_clipboard_set_with_data(
        cb,targets,count,provide,release_offer,offer);
    if(targets) gtk_target_table_free(targets,count);
    if(!registered) {
        release_offer(NULL,offer);
        fail(T("Cannot offer data to the clipboard. Try again or save the image.",
               "Не удалось передать данные в буфер обмена. Повторите попытку или сохраните изображение."));
        return -1;
    }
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
    if(!text || !*text || !g_utf8_validate(text,-1,NULL)) {
        fail(T("No valid text to copy.","Нет текста для копирования."));
        return -1;
    }
    Offer *offer=g_new0(Offer,1);
    offer->text=g_strdup(text);
    return handoff(offer);
}
int copy_image(Doc *doc) {
    Pixels p=doc_view(doc);
    if(!p.pixels || p.w<1 || p.h<1 || (size_t)p.w*p.h>32*1024*1024) {
        fail(T("Invalid or oversized clipboard image.","Изображение повреждено или слишком велико."));
        return -1;
    }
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
    Offer *offer=g_new0(Offer,1);
    offer->image=pix;
    return handoff(offer);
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
