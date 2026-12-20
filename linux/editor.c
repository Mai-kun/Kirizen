/* GTK borrows one Rust document until the window closes. The Cairo preview
 * owns a premultiplied display copy. Never expose it to output operations. */
#include "kz.h"
#include <gtk/gtk.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

enum { UNDO, REDO, ROTATE, SCALE, FIT, ACTUAL, MINUS, PLUS, CLIP, PNG, JPG, WEBP, READ };
typedef struct {
    Doc *doc;
    GtkWidget *win, *canvas, *status, *buttons[READ + 1];
    GtkWidget *color, *width, *opacity, *fill, *text, *size, *hint;
    cairo_surface_t *surface;
    int iw, ih, cw, ch, tool, count, button;
    Point points[8192], cursor;
    double x, y, scale, last_x, last_y;
    gboolean fit, actual, keyboard, busy;
    GMainLoop *loop;
} Editor;

static void pack(GtkWidget *box, GtkWidget *child, gboolean expand) {
    gtk_box_pack_start(GTK_BOX(box),child,expand,expand,0);
}

static void name_control(GtkWidget *widget, const char *name) {
    gtk_widget_set_tooltip_text(widget,name);
    atk_object_set_name(gtk_widget_get_accessible(widget),name);
}

static GtkWidget *spin(int value, int lo, int hi, const char *name) {
    GtkWidget *s = gtk_spin_button_new_with_range(lo,hi,1);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(s),value);
    gtk_spin_button_set_numeric(GTK_SPIN_BUTTON(s),TRUE);
    name_control(s,name);
    return s;
}

static int number(GtkWidget *s) {
    return gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(s));
}

static void refresh(Editor *e) {
    int flags = doc_history(e->doc);
    gtk_widget_set_sensitive(e->buttons[UNDO],flags & 1);
    gtk_widget_set_sensitive(e->buttons[REDO],(flags & 2)!=0);
    gtk_window_set_title(GTK_WINDOW(e->win),doc_dirty(e->doc)
        ? T("* Kirizen · Editor","* Kirizen · Редактор")
        : T("Kirizen · Editor","Kirizen · Редактор"));
    char msg[256];
    g_snprintf(msg,sizeof msg,"%d × %d   ·   %s %.1f%%   ·   %s",e->iw,e->ih,
               e->fit ? T("Fit","По размеру") : e->actual ? T("Actual","Масштаб") : "",
               e->scale * gtk_widget_get_scale_factor(e->canvas) * 100,
               T("F6 canvas   ·   Wheel zoom   ·   Middle-drag pan",
                 "F6 холст   ·   Колесо масштаб   ·   Средняя кнопка сдвиг"));
    gtk_label_set_text(GTK_LABEL(e->status),msg);
    gtk_widget_queue_draw(e->canvas);
}

/* GTK passes window-local logical coordinates. A 100% image pixel occupies
 * one backing-store pixel, subject to any later compositor resampling. */
static void position(Editor *e, gboolean center) {
    if (e->cw <= 0 || e->ch <= 0 || e->iw <= 0 || e->ih <= 0) return;
    if (e->fit)
        e->scale = MIN(8.,MIN(MAX(1,e->cw-32)/(double)e->iw,MAX(1,e->ch-32)/(double)e->ih));
    if (e->actual) e->scale = 1. / gtk_widget_get_scale_factor(e->canvas);
    double w = e->iw * e->scale, h = e->ih * e->scale;
    if (center || e->fit) {
        e->x = floor((e->cw - w)/2);
        e->y = floor((e->ch - h)/2);
    }
    double dx = MIN(32.,MIN(w,e->cw)), dy = MIN(32.,MIN(h,e->ch));
    e->x = CLAMP(e->x,dx-w,e->cw-dx);
    e->y = CLAMP(e->y,dy-h,e->ch-dy);
    refresh(e);
}

static void allocate(GtkWidget *widget, GtkAllocation *rect, Editor *e) {
    (void)widget;
    if (rect->width <= 0 || rect->height <= 0) return;
    e->x += (rect->width-e->cw)*.5;
    e->y += (rect->height-e->ch)*.5;
    e->cw = rect->width;
    e->ch = rect->height;
    position(e,FALSE);
}

static void dpi_change(GtkWidget *w, GParamSpec *prop, Editor *e) {
    (void)w; (void)prop;
    position(e,e->actual);
}

static void zoom(Editor *e, double x, double y, gboolean more) {
    double old = e->scale;
    e->fit = e->actual = FALSE;
    e->scale = CLAMP(old * (more ? 1.25 : .8),.001,32.);
    e->x = x - (x-e->x)*e->scale/old;
    e->y = y - (y-e->y)*e->scale/old;
    position(e,FALSE);
}

static gboolean wheel(GtkWidget *w, GdkEventScroll *event, Editor *e) {
    (void)w;
    double x,y;
    if (!gdk_event_get_scroll_deltas((GdkEvent*)event,&x,&y))
        y = event->direction == GDK_SCROLL_UP ? -1 : 1;
    if (y != 0) zoom(e,event->x,event->y,y < 0);
    return TRUE;
}

/* Rebuild only on committed changes, never during zoom, pan or resizing. */
static void sync_canvas(Editor *e) {
    Pixels image = doc_view(e->doc);
    gboolean resize = image.w != e->iw || image.h != e->ih;
    if (resize || !e->surface) {
        if (e->surface) cairo_surface_destroy(e->surface);
        e->iw = image.w;
        e->ih = image.h;
        e->cursor = (Point){e->iw/2,e->ih/2};
        e->surface = cairo_image_surface_create(CAIRO_FORMAT_ARGB32,e->iw,e->ih);
    }
    if (cairo_surface_status(e->surface) != CAIRO_STATUS_SUCCESS) {
        cairo_surface_destroy(e->surface);
        e->surface = NULL;
        gtk_widget_queue_draw(e->canvas);
        refresh(e);
        fail(T("Cannot allocate the preview. Save your changes.",
               "Не удалось создать предпросмотр. Сохраните изменения."));
        return;
    }
    cairo_surface_flush(e->surface);
    unsigned char *dst = cairo_image_surface_get_data(e->surface);
    int stride = cairo_image_surface_get_stride(e->surface);
    for (int y=0;y<image.h;y++) {
        for (int x=0;x<image.w;x++) {
            const unsigned char *p = image.pixels + 4*(y*image.w+x);
            unsigned char *q = dst+y*stride+x*4;
            q[3] = image.alpha ? p[3] : 255;
            for (int c=0;c<3;c++) q[c] = (p[c]*q[3]+127)/255;
        }
    }
    cairo_surface_mark_dirty(e->surface);
    position(e,resize);
}

static Box area(Editor *e) {
    Point a=e->points[0], b=e->points[e->count-1];
    return (Box){MIN(a.x,b.x),MIN(a.y,b.y),abs(a.x-b.x)+1,abs(a.y-b.y)+1};
}

static gboolean brush(int tool) {
    return tool==PEN || tool==ERASE || tool==HIGHLIGHT;
}

static void preview(Editor *e, cairo_t *cr) {
    Box b = area(e);
    int tool=e->tool;
    if (brush(tool) || tool==LINE || tool==ARROW || tool==DOUBLE_ARROW) {
        cairo_move_to(cr,e->points[0].x+.5,e->points[0].y+.5);
        for (int i=0;i<e->count;i++)
            cairo_line_to(cr,e->points[i].x+.5,e->points[i].y+.5);
    } else if (tool == ELLIPSE) {
        cairo_save(cr);
        cairo_translate(cr,b.x+b.w*.5,b.y+b.h*.5);
        cairo_scale(cr,b.w*.5,b.h*.5);
        cairo_arc(cr,0,0,1,0,2*G_PI);
        cairo_restore(cr);
    } else cairo_rectangle(cr,b.x,b.y,b.w,b.h);
    if (tool==CROP || tool==REDACT || tool==BLUR || tool==PIXELATE || tool==ERASE) {
        double width = tool==ERASE ? number(e->width) : 1/e->scale;
        cairo_set_source_rgb(cr,0,0,0);
        cairo_set_line_width(cr,width+2/e->scale);
        cairo_stroke_preserve(cr);
        cairo_set_source_rgb(cr,1,1,1);
        cairo_set_line_width(cr,width);
    } else {
        GdkRGBA c;
        gtk_color_chooser_get_rgba(GTK_COLOR_CHOOSER(e->color),&c);
        cairo_set_source_rgba(cr,c.red,c.green,c.blue,number(e->opacity)/100.);
        cairo_set_line_width(cr,number(e->width));
        if ((tool==ELLIPSE || tool==RECTANGLE) && gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(e->fill)))
            cairo_fill(cr);
    }
    cairo_set_line_cap(cr,CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(cr,CAIRO_LINE_JOIN_ROUND);
    cairo_stroke(cr);
}

static gboolean paint(GtkWidget *w, cairo_t *cr, Editor *e) {
    GtkStyleContext *style=gtk_widget_get_style_context(w);
    gtk_render_background(style,cr,0,0,e->cw,e->ch);
    if (!e->surface) return TRUE;
    cairo_save(cr);
    cairo_rectangle(cr,e->x,e->y,e->iw*e->scale,e->ih*e->scale);
    cairo_clip(cr);
    if (doc_view(e->doc).alpha) {
        cairo_set_source_rgb(cr,.9,.9,.9);
        cairo_paint(cr);
        cairo_set_source_rgb(cr,.72,.72,.72);
        for(int y=0;y<e->ch;y+=12)
            for(int x=(y/12%2)*12;x<e->cw;x+=24) cairo_rectangle(cr,x,y,12,12);
        cairo_fill(cr);
    }
    cairo_translate(cr,e->x,e->y);
    cairo_scale(cr,e->scale,e->scale);
    cairo_set_source_surface(cr,e->surface,0,0);
    cairo_pattern_set_filter(cairo_get_source(cr),e->scale*gtk_widget_get_scale_factor(w)>=1
                             ? CAIRO_FILTER_NEAREST : CAIRO_FILTER_GOOD);
    cairo_paint(cr);
    if(e->count) preview(e,cr);
    cairo_restore(cr);
    if (gtk_widget_has_visible_focus(w)) {
        gtk_render_focus(style,cr,1,1,e->cw-2,e->ch-2);
        double x = e->x+(e->cursor.x+.5)*e->scale, y = e->y+(e->cursor.y+.5)*e->scale;
        cairo_move_to(cr,x-7,y); cairo_line_to(cr,x+7,y);
        cairo_move_to(cr,x,y-7); cairo_line_to(cr,x,y+7);
        cairo_set_source_rgb(cr,0,0,0); cairo_set_line_width(cr,3); cairo_stroke_preserve(cr);
        cairo_set_source_rgb(cr,1,1,1); cairo_set_line_width(cr,1); cairo_stroke(cr);
    }
    return TRUE;
}

static void abandon(Editor *e) {
    e->button = e->count = e->keyboard = 0;
    gtk_widget_queue_draw(e->canvas);
}

static void extend(Editor *e, Point p) {
    e->cursor = p;
    if (e->count && e->points[e->count-1].x==p.x && e->points[e->count-1].y==p.y) return;
    if (!brush(e->tool) && e->count>=2) e->count=1;
    if (e->count==(int)G_N_ELEMENTS(e->points)) {
        abandon(e);
        fail(T("Stroke too long. Use shorter strokes.","Слишком длинная линия. Рисуйте частями."));
        return;
    }
    e->points[e->count++]=p;
    gtk_widget_queue_draw(e->canvas);
}

/* Rasterize Unicode glyphs once at the requested image pixel size. Keep only
 * bounded coverage in the Rust command, independent of display DPI and zoom. */
static unsigned char *glyphs(Editor *e, int *width, int *height) {
    const char *text=gtk_entry_get_text(GTK_ENTRY(e->text));
    if (!*text) return NULL;
    PangoLayout *layout=gtk_widget_create_pango_layout(e->canvas,text);
    PangoFontDescription *font=pango_font_description_from_string("Sans");
    pango_font_description_set_absolute_size(font,number(e->size)*PANGO_SCALE);
    pango_layout_set_font_description(layout,font);
    pango_font_description_free(font);
    PangoRectangle ink;
    pango_layout_get_pixel_extents(layout,&ink,NULL);
    unsigned char *pixels=NULL;
    if (ink.width>0 && ink.height>0 && ink.width<=16384 && ink.height<=16384
        && ink.width*ink.height<=2*1024*1024) {
        *width=ink.width; *height=ink.height;
        cairo_surface_t *s=cairo_image_surface_create(CAIRO_FORMAT_A8,ink.width,ink.height);
        cairo_t *cr=cairo_create(s);
        cairo_move_to(cr,-ink.x,-ink.y);
        cairo_set_source_rgb(cr,1,1,1);
        pango_cairo_show_layout(cr,layout);
        cairo_surface_flush(s);
        if (!cairo_status(cr) && !cairo_surface_status(s)) {
            pixels=g_try_malloc(ink.width*ink.height);
            if (pixels) for (int i=0;i<ink.height;i++)
                memcpy(pixels+i*ink.width,cairo_image_surface_get_data(s)+i*cairo_image_surface_get_stride(s),ink.width);
        }
        cairo_destroy(cr);
        cairo_surface_destroy(s);
    }
    g_object_unref(layout);
    return pixels;
}

static void redact(Editor *e) {
    Box selection=area(e);
    if (doc_history(e->doc)&4) {
        fail(T("Undo blur and pixelation before redacting. They may spread private pixels.",
               "Отмените размытие и мозаику перед скрытием данных. Они могут переносить пиксели."));
        return;
    }
    if (!confirm(T("Export a new PNG with this area permanently black and transparency on white? Check the whole secret is covered. The original, history and earlier copies remain unchanged.",
                   "Сохранить новый PNG с необратимым чёрным блоком и прозрачностью на белом? Проверьте границы. Оригинал, история и прошлые копии не изменятся."))) return;
    char *path=choose_path("png",1);
    int result=path ? doc_redact(e->doc,path,selection) : 0;
    if (result==2)
        fail(T("Redacted PNG saved. Check the folder for a leftover temporary file.",
               "PNG со скрытой областью сохранён. Проверьте папку на наличие временного файла."));
    else if (result)
        fail(T("Redaction failed. Choose a new PNG filename.","Не удалось скрыть данные. Выберите новое имя PNG."));
    g_free(path);
}

static void commit(Editor *e) {
    if (!e->count || e->busy) return;
    e->busy=TRUE;
    if (e->tool==REDACT) redact(e);
    else if (e->tool==SAMPLE) {
        Pixels view=doc_view(e->doc);
        Point p=e->points[0];
        if (view.pixels && p.x>=0 && p.y>=0 && p.x<view.w && p.y<view.h) {
            const unsigned char *pixel=view.pixels+4*((size_t)p.y*view.w+p.x);
            // Snapshot the color before GTK can dispatch another callback.
            unsigned rgb=(pixel[2]<<16)|(pixel[1]<<8)|pixel[0];
            GdkRGBA c={pixel[2]/255.,pixel[1]/255.,pixel[0]/255.,1};
            gtk_color_chooser_set_rgba(GTK_COLOR_CHOOSER(e->color),&c);
            color_info(rgb);
        }
    } else {
        GdkRGBA c;
        gtk_color_chooser_get_rgba(GTK_COLOR_CHOOSER(e->color),&c);
        unsigned rgb=((unsigned)round(c.red*255)<<16)|((unsigned)round(c.green*255)<<8)|(unsigned)round(c.blue*255);
        int mw=0,mh=0;
        unsigned char *mask=e->tool==TEXT ? glyphs(e,&mw,&mh) : NULL;
        if (e->tool==TEXT && !mask)
            fail(T("Enter a short, visible line of text.","Введите короткую строку видимого текста."));
        else if (doc_draw(e->doc,e->tool,e->points,e->count,rgb,number(e->width),
                          (number(e->opacity)*255+50)/100,gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(e->fill)),
                          mask,mw,mh))
            fail(T("Edit rejected. Check dimensions and history limits.","Правка отклонена. Проверьте размеры и лимиты истории."));
        else sync_canvas(e);
        g_free(mask);
    }
    e->busy=FALSE;
    abandon(e);
}

static Point pixel(Editor *e, double x, double y) {
    return (Point){CLAMP(floor((x-e->x)/e->scale),0,e->iw-1),
                   CLAMP(floor((y-e->y)/e->scale),0,e->ih-1)};
}

static gboolean pointer(GtkWidget *w, GdkEventButton *b, Editor *e) {
    if (e->busy || !e->surface) return FALSE;
    if (b->type==GDK_BUTTON_RELEASE && (int)b->button==e->button) {
        e->button=0;
        if (e->count) {
            extend(e,pixel(e,b->x,b->y));
            commit(e);
        }
        return TRUE;
    }
    if (b->type!=GDK_BUTTON_PRESS || e->button || e->keyboard ||
        (b->button!=1 && b->button!=2)) return FALSE;
    gtk_widget_grab_focus(w);
    if (b->button==2 || e->tool==PAN) {
        e->button=b->button;
        e->last_x=b->x; e->last_y=b->y;
        e->fit=FALSE;
        return TRUE;
    }
    if (b->x<e->x || b->y<e->y || b->x>=e->x+e->iw*e->scale || b->y>=e->y+e->ih*e->scale)
        return TRUE;
    e->button=1;
    extend(e,pixel(e,b->x,b->y));
    if (e->tool==TEXT || e->tool==STEP || e->tool==SAMPLE) commit(e);
    return TRUE;
}

static gboolean motion(GtkWidget *w, GdkEventMotion *m, Editor *e) {
    (void)w;
    if (!e->button || e->busy) return FALSE;
    if (e->count) extend(e,pixel(e,m->x,m->y));
    else {
        e->x+=m->x-e->last_x; e->y+=m->y-e->last_y;
        e->last_x=m->x; e->last_y=m->y;
        position(e,FALSE);
    }
    return TRUE;
}

static gboolean lost(GtkWidget *w, GdkEvent *event, Editor *e) {
    (void)w; (void)event;
    if (!e->busy && (e->button || e->keyboard)) abandon(e);
    return FALSE;
}

static void size_dialog(Editor *e) {
    GtkWidget *dialog=gtk_dialog_new_with_buttons(T("Resize","Размер"),GTK_WINDOW(e->win),
        GTK_DIALOG_MODAL,T("Cancel","Отмена"),GTK_RESPONSE_CANCEL,
        T("Resize","Применить"),GTK_RESPONSE_ACCEPT,NULL);
    GtkWidget *row=gtk_box_new(GTK_ORIENTATION_HORIZONTAL,8);
    GtkWidget *width=spin(e->iw,1,16384,T("Width","Ширина"));
    GtkWidget *height=spin(e->ih,1,16384,T("Height","Высота"));
    gtk_container_set_border_width(GTK_CONTAINER(row),16);
    pack(row,width,FALSE); pack(row,gtk_label_new("×"),FALSE); pack(row,height,FALSE);
    pack(gtk_dialog_get_content_area(GTK_DIALOG(dialog)),row,TRUE);
    gtk_widget_show_all(dialog);
    int response=gtk_dialog_run(GTK_DIALOG(dialog));
    int x=number(width),y=number(height);
    gtk_widget_destroy(dialog);
    if (response!=GTK_RESPONSE_ACCEPT) return;
    if (doc_action(e->doc,SCALE,x,y))
        fail(T("Cannot resize. Maximum 16,777,216 pixels.","Изменение размера невозможно. Максимум 16 777 216 пикселей."));
    else sync_canvas(e);
}

static void action(Editor *e, int cmd) {
    if (e->busy || e->button || (cmd>=CLIP && e->tool==REDACT)) return;
    if (e->keyboard) {
        if (cmd==MINUS || cmd==PLUS) zoom(e,e->cw/2,e->ch/2,cmd==PLUS);
        return;
    }
    if (!gtk_widget_get_sensitive(e->buttons[cmd])) return;
    e->busy=TRUE;
    switch (cmd) {
    case UNDO: case REDO: case ROTATE:
        if (doc_action(e->doc,cmd,0,0))
            fail(T("Cannot apply this command.","Не удалось выполнить команду."));
        else sync_canvas(e);
        break;
    case SCALE: size_dialog(e); break;
    case FIT: case ACTUAL:
        e->fit=cmd==FIT; e->actual=cmd==ACTUAL;
        position(e,TRUE);
        break;
    case MINUS: case PLUS: zoom(e,e->cw/2,e->ch/2,cmd==PLUS); break;
    case CLIP: copy_image(e->doc); break;
    case PNG: case JPG: case WEBP:
        save_image(e->doc,cmd==PNG ? "png" : cmd==JPG ? "jpg" : "webp",0,"editor");
        refresh(e);
        break;
    case READ: recognize(e->doc); break;
    }
    e->busy=FALSE;
}

static void click(GtkWidget *w, Editor *e) {
    for (int i=0;i<=READ;i++) if (e->buttons[i]==w) action(e,i);
}

static void reveal(Editor *e) {
    double x=e->x+(e->cursor.x+.5)*e->scale, y=e->y+(e->cursor.y+.5)*e->scale;
    if (x<0 || y<0 || x>=e->cw || y>=e->ch) {
        e->fit=FALSE;
        e->x+=e->cw/2-x;
        e->y+=e->ch/2-y;
        position(e,FALSE);
    }
    gtk_widget_queue_draw(e->canvas);
}

static gboolean key(GtkWidget *w, GdkEventKey *k, Editor *e) {
    if (e->busy) return TRUE;
    guint code=gdk_keyval_to_lower(k->keyval);
    if (code==GDK_KEY_Escape) {
        if (e->keyboard || e->button) abandon(e);
        else gtk_window_close(GTK_WINDOW(w));
        return TRUE;
    }
    if (code==GDK_KEY_F6) {
        gtk_widget_grab_focus(e->canvas);
        reveal(e);
        return TRUE;
    }
    // Let GTK and the desktop handle Alt mnemonics, AltGr and system chords.
    if (k->state & (GDK_MOD1_MASK|GDK_SUPER_MASK|GDK_META_MASK)) return FALSE;
    GtkWidget *focus=gtk_window_get_focus(GTK_WINDOW(w));
    if (focus && GTK_IS_EDITABLE(focus)) return FALSE;
    if (k->state&GDK_CONTROL_MASK) {
        switch (code) {
        case GDK_KEY_z: case GDK_KEY_Cyrillic_ya: action(e,k->state&GDK_SHIFT_MASK ? REDO : UNDO); break;
        case GDK_KEY_y: case GDK_KEY_Cyrillic_en: action(e,REDO); break;
        case GDK_KEY_r: case GDK_KEY_Cyrillic_ka: action(e,ROTATE); break;
        case GDK_KEY_t: case GDK_KEY_Cyrillic_ie: action(e,READ); break;
        case GDK_KEY_c: case GDK_KEY_Cyrillic_es: action(e,CLIP); break;
        case GDK_KEY_s: case GDK_KEY_Cyrillic_yeru: action(e,PNG); break;
        case GDK_KEY_0: action(e,FIT); break;
        case GDK_KEY_1: action(e,ACTUAL); break;
        case GDK_KEY_plus: case GDK_KEY_equal: action(e,PLUS); break;
        case GDK_KEY_minus: action(e,MINUS); break;
        default: return FALSE;
        }
        return TRUE;
    }
    if (focus!=e->canvas || e->button || !e->surface) return FALSE;
    int step=(k->state&GDK_SHIFT_MASK) ? 10 : 1;
    Point p=e->cursor;
    switch (code) {
    case GDK_KEY_Left: p.x-=step; break;
    case GDK_KEY_Right: p.x+=step; break;
    case GDK_KEY_Up: p.y-=step; break;
    case GDK_KEY_Down: p.y+=step; break;
    case GDK_KEY_space: case GDK_KEY_Return: case GDK_KEY_KP_Enter:
        if (e->tool==PAN) return TRUE;
        if (e->keyboard) commit(e);
        else {
            e->keyboard=TRUE;
            extend(e,p);
            if (e->tool==TEXT || e->tool==STEP || e->tool==SAMPLE) commit(e);
        }
        return TRUE;
    default: return FALSE;
    }
    if (e->tool==PAN) {
        e->fit=FALSE;
        e->x+=(e->cursor.x-p.x)*8; e->y+=(e->cursor.y-p.y)*8;
        position(e,FALSE);
    } else {
        e->cursor=(Point){CLAMP(p.x,0,e->iw-1),CLAMP(p.y,0,e->ih-1)};
        if (e->keyboard) extend(e,e->cursor);
        reveal(e);
    }
    return TRUE;
}

static void select_tool(GtkListBox *box, GtkListBoxRow *row, Editor *e) {
    (void)box;
    if (!row || e->busy) return;
    abandon(e);
    int tool=GPOINTER_TO_INT(g_object_get_data(G_OBJECT(row),"tool"));
    e->tool=tool;
    gboolean ink=brush(tool) || tool==LINE || tool==ARROW || tool==DOUBLE_ARROW ||
                 tool==RECTANGLE || tool==ELLIPSE || tool==TEXT || tool==STEP;
    gtk_widget_set_visible(e->color,(ink && tool!=ERASE) || tool==SAMPLE);
    gtk_widget_set_visible(e->width,(ink && tool!=TEXT) || tool==BLUR || tool==PIXELATE);
    gtk_widget_set_visible(e->opacity,ink && tool!=ERASE);
    gtk_widget_set_visible(e->fill,tool==RECTANGLE || tool==ELLIPSE);
    gtk_widget_set_visible(e->text,tool==TEXT);
    gtk_widget_set_visible(e->size,tool==TEXT);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(e->opacity),tool==HIGHLIGHT ? 32 : 100);
    gtk_label_set_text(GTK_LABEL(e->hint),
        tool==REDACT ? T("Drag to export an opaque black mask to a new PNG","Выделите область для чёрной маски в новом PNG") :
        tool==PAN ? T("Drag or use arrows to pan","Перетаскивайте мышью или используйте стрелки") :
        tool==CROP ? T("Drag to crop","Выделите область кадра") :
        tool==SAMPLE ? T("Click to pick a color","Нажмите для выбора цвета") :
        tool==BLUR || tool==PIXELATE ? T("Effect size · cosmetic only","Размер эффекта · не скрывает секреты") :
        tool==TEXT ? T("Size · opacity %","Размер · непрозрачность %") :
        tool==ERASE ? T("Width · restore original","Толщина · восстановление оригинала") :
        T("Width · opacity %","Толщина · непрозрачность %"));
    for (int i=CLIP;i<=READ;i++) gtk_widget_set_sensitive(e->buttons[i],tool!=REDACT);
}

static gboolean closing(GtkWidget *w, GdkEvent *event, Editor *e) {
    (void)w; (void)event;
    if (e->busy) return TRUE;
    e->busy=TRUE;
    if (doc_dirty(e->doc) && !confirm(T("Discard unsaved changes and close the editor?",
                                        "Закрыть редактор без сохранения изменений?"))) {
        e->busy=FALSE;
        return TRUE;
    }
    g_main_loop_quit(e->loop);
    return TRUE;
}

static void button(Editor *e, GtkWidget *row, int cmd, const char *label, const char *icon, const char *tip) {
    GtkWidget *b=label ? gtk_button_new_with_label(label) : gtk_button_new_from_icon_name(icon,GTK_ICON_SIZE_BUTTON);
    e->buttons[cmd]=b;
    name_control(b,tip);
    pack(row,b,FALSE);
    g_signal_connect(b,"clicked",G_CALLBACK(click),e);
    if (cmd==PNG)
        gtk_style_context_add_class(gtk_widget_get_style_context(b),GTK_STYLE_CLASS_SUGGESTED_ACTION);
}

static GtkWidget *commands(Editor *e) {
    GtkWidget *row=gtk_box_new(GTK_ORIENTATION_HORIZONTAL,4);
    button(e,row,UNDO,NULL,"edit-undo-symbolic",T("Undo · Ctrl+Z","Отменить · Ctrl+Z"));
    button(e,row,REDO,NULL,"edit-redo-symbolic",T("Redo · Ctrl+Y","Повторить · Ctrl+Y"));
    button(e,row,ROTATE,NULL,"object-rotate-right-symbolic",T("Rotate 90° · Ctrl+R","Поворот 90° · Ctrl+R"));
    button(e,row,SCALE,T("Resize","Размер"),NULL,T("Resize image","Размер изображения"));
    button(e,row,MINUS,NULL,"zoom-out-symbolic",T("Zoom out","Уменьшить"));
    button(e,row,PLUS,NULL,"zoom-in-symbolic",T("Zoom in","Увеличить"));
    button(e,row,FIT,NULL,"zoom-fit-best-symbolic",T("Fit · Ctrl+0","По размеру · Ctrl+0"));
    button(e,row,ACTUAL,"100%",NULL,T("Actual size · Ctrl+1","Исходный размер · Ctrl+1"));
    pack(row,gtk_label_new(NULL),TRUE);
    button(e,row,READ,"OCR",NULL,T("Recognize text · Ctrl+T","Распознать текст · Ctrl+T"));
    button(e,row,CLIP,T("Copy","Копировать"),NULL,T("Copy · Ctrl+C","Копировать · Ctrl+C"));
    button(e,row,JPG,"JPEG",NULL,T("Save JPEG","Сохранить JPEG"));
    button(e,row,WEBP,"WebP",NULL,T("Save WebP","Сохранить WebP"));
    button(e,row,PNG,T("Save PNG","Сохранить PNG"),NULL,T("Save PNG · Ctrl+S","Сохранить PNG · Ctrl+S"));
    return row;
}

static GtkWidget *properties(Editor *e) {
    GtkWidget *row=gtk_box_new(GTK_ORIENTATION_HORIZONTAL,6);
    GdkRGBA c={.87,.22,.21,1};
    e->color=gtk_color_button_new_with_rgba(&c);
    name_control(e->color,T("Color · HEX","Цвет · HEX"));
    e->width=spin(4,1,64,T("Width in pixels","Толщина в пикселях"));
    e->opacity=spin(100,1,100,T("Opacity %","Непрозрачность %"));
    e->size=spin(30,8,192,T("Font size","Размер шрифта"));
    e->fill=gtk_check_button_new_with_label(T("Fill","Заливка"));
    e->text=gtk_entry_new();
    gtk_entry_set_placeholder_text(GTK_ENTRY(e->text),T("Type text, then click the canvas","Введите текст и нажмите на холст"));
    name_control(e->text,T("Text","Текст"));
    gtk_entry_set_max_length(GTK_ENTRY(e->text),512);
    e->hint=gtk_label_new(NULL);
    pack(row,e->color,FALSE); pack(row,e->width,FALSE); pack(row,e->size,FALSE);
    pack(row,e->opacity,FALSE); pack(row,e->fill,FALSE); pack(row,e->hint,FALSE);
    pack(row,e->text,TRUE);
    return row;
}

/* Original paths in a 20-unit square. GTK lays out and labels the actual
 * list rows, including keyboard navigation and selection state. */
static gboolean glyph(GtkWidget *w, cairo_t *cr, gpointer data) {
    int tool=GPOINTER_TO_INT(data);
    GtkStyleContext *ctx=gtk_widget_get_style_context(w);
    GdkRGBA fg;
    gtk_style_context_get_color(ctx,gtk_style_context_get_state(ctx),&fg);
    gdk_cairo_set_source_rgba(cr,&fg);
    cairo_translate(cr,0,(gtk_widget_get_allocated_height(w)-20)*.5);
    cairo_set_line_width(cr,1.6);
    cairo_set_line_cap(cr,CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(cr,CAIRO_LINE_JOIN_ROUND);
    switch(tool) {
    case PEN: case HIGHLIGHT: case ERASE: case SAMPLE:
        cairo_translate(cr,10,10); cairo_rotate(cr,G_PI/4);
        cairo_rectangle(cr,-2.5,-8,5,11);
        if (tool==ERASE) cairo_rectangle(cr,-2.5,3,5,4);
        else {
            cairo_move_to(cr,-2.5,3); cairo_line_to(cr,0,8); cairo_line_to(cr,2.5,3);
            if (tool==HIGHLIGHT) { cairo_move_to(cr,-3,8); cairo_line_to(cr,3,8); }
            if (tool==SAMPLE) { cairo_move_to(cr,-5,-3); cairo_line_to(cr,5,-3); }
        }
        break;
    case LINE: case ARROW: case DOUBLE_ARROW:
        cairo_move_to(cr,3,16); cairo_line_to(cr,17,4);
        if (tool!=LINE) { cairo_move_to(cr,10,4); cairo_line_to(cr,17,4); cairo_line_to(cr,17,11); }
        if (tool==DOUBLE_ARROW) { cairo_move_to(cr,3,9); cairo_line_to(cr,3,16); cairo_line_to(cr,10,16); }
        break;
    case ELLIPSE: cairo_arc(cr,10,10,7,0,2*G_PI); break;
    case RECTANGLE: cairo_rectangle(cr,3,5,14,10); break;
    case REDACT: cairo_rectangle(cr,2,6,16,8); cairo_fill(cr); break;
    case BLUR: case PIXELATE:
        for(int i=4;i<18;i+=6) for(int j=4;j<18;j+=6) {
            if(tool==BLUR) cairo_arc(cr,i,j,1.5,0,2*G_PI);
            else cairo_rectangle(cr,i-2,j-2,4,4);
            cairo_fill(cr);
        }
        break;
    case STEP:
        cairo_arc(cr,10,10,8,0,2*G_PI);
        cairo_move_to(cr,8,9); cairo_line_to(cr,11,6); cairo_line_to(cr,11,14); break;
    case TEXT:
        cairo_move_to(cr,4,4); cairo_line_to(cr,16,4);
        cairo_move_to(cr,10,4); cairo_line_to(cr,10,16); break;
    case CROP:
        cairo_move_to(cr,5,2); cairo_line_to(cr,5,15); cairo_line_to(cr,18,15);
        cairo_move_to(cr,2,5); cairo_line_to(cr,15,5); cairo_line_to(cr,15,18); break;
    case PAN:
        cairo_translate(cr,10,10);
        for(int i=0;i<4;i++) {
            cairo_move_to(cr,0,0); cairo_line_to(cr,0,8);
            cairo_move_to(cr,-3,5); cairo_line_to(cr,0,8); cairo_line_to(cr,3,5);
            cairo_rotate(cr,G_PI/2);
        }
    }
    cairo_stroke(cr);
    return TRUE;
}

static GtkWidget *tools(Editor *e) {
    const struct {int tool; const char *name;} items[]={
        {PEN,T("Pen","Перо")},{HIGHLIGHT,T("Highlighter","Маркер")},{ERASE,T("Eraser","Ластик")},
        {TEXT,T("Text","Текст")},{STEP,T("Step","Шаг")},{LINE,T("Line","Линия")},
        {ARROW,T("Arrow","Стрелка")},{DOUBLE_ARROW,T("Double arrow","Двойная стрелка")},
        {RECTANGLE,T("Rectangle","Прямоугольник")},{ELLIPSE,T("Ellipse","Эллипс")},
        {BLUR,T("Blur","Размытие")},{PIXELATE,T("Pixelate","Мозаика")},
        {REDACT,T("Redact PNG","Скрыть в PNG")},{CROP,T("Crop","Кадрировать")},
        {SAMPLE,T("Pick color","Пипетка")},{PAN,T("Pan","Сдвиг")}
    };
    GtkWidget *rail=gtk_list_box_new();
    gtk_list_box_set_selection_mode(GTK_LIST_BOX(rail),GTK_SELECTION_BROWSE);
    gtk_style_context_add_class(gtk_widget_get_style_context(rail),"sidebar");
    for (size_t i=0;i<G_N_ELEMENTS(items);i++) {
        GtkWidget *row=gtk_list_box_row_new(), *box=gtk_box_new(GTK_ORIENTATION_HORIZONTAL,8);
        GtkWidget *icon=gtk_drawing_area_new();
        gtk_widget_set_size_request(icon,20,20);
        g_signal_connect(icon,"draw",G_CALLBACK(glyph),GINT_TO_POINTER(items[i].tool));
        gtk_container_set_border_width(GTK_CONTAINER(box),5);
        gtk_container_add(GTK_CONTAINER(row),box);
        pack(box,icon,FALSE); pack(box,gtk_label_new(items[i].name),FALSE);
        g_object_set_data(G_OBJECT(row),"tool",GINT_TO_POINTER(items[i].tool));
        atk_object_set_name(gtk_widget_get_accessible(row),items[i].name);
        gtk_container_add(GTK_CONTAINER(rail),row);
    }
    g_signal_connect(rail,"row-selected",G_CALLBACK(select_tool),e);
    return rail;
}

void edit_window(Doc *doc) {
    if(doc_enter(doc)){fail(T("Cannot allocate the canvas","Не удалось создать холст"));return;}
    Editor e={.doc=doc,.scale=1,.fit=TRUE};
    e.loop=g_main_loop_new(NULL,FALSE);
    e.win=gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_default_size(GTK_WINDOW(e.win),1080,720);
    GtkWidget *root=gtk_box_new(GTK_ORIENTATION_VERTICAL,8);
    gtk_container_set_border_width(GTK_CONTAINER(root),10);
    gtk_container_add(GTK_CONTAINER(e.win),root);
    pack(root,commands(&e),FALSE);
    pack(root,properties(&e),FALSE);
    GtkWidget *body=gtk_box_new(GTK_ORIENTATION_HORIZONTAL,8);
    pack(root,body,TRUE);
    GtkWidget *scroll=gtk_scrolled_window_new(NULL,NULL);
    GtkWidget *rail=tools(&e);
    gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(scroll),GTK_POLICY_NEVER,GTK_POLICY_AUTOMATIC);
    gtk_container_add(GTK_CONTAINER(scroll),rail);
    pack(body,scroll,FALSE);
    e.canvas=gtk_drawing_area_new();
    gtk_widget_set_can_focus(e.canvas,TRUE);
    gtk_widget_set_size_request(e.canvas,240,180);
    AtkObject *canvas=gtk_widget_get_accessible(e.canvas);
    atk_object_set_name(canvas,T("Canvas","Холст"));
    atk_object_set_description(canvas,T(
        "Arrow keys move, Shift moves ten pixels. Enter starts or finishes a mark. Escape cancels.",
        "Стрелки для перемещения, с Shift на десять пикселей. Enter начинает или завершает штрих. Esc отменяет."));
    gtk_style_context_add_class(gtk_widget_get_style_context(e.canvas),"view");
    gtk_widget_add_events(e.canvas,GDK_BUTTON_PRESS_MASK|GDK_BUTTON_RELEASE_MASK|
        GDK_POINTER_MOTION_MASK|GDK_SCROLL_MASK|GDK_SMOOTH_SCROLL_MASK|GDK_FOCUS_CHANGE_MASK);
    pack(body,e.canvas,TRUE);
    e.status=gtk_label_new(NULL);
    gtk_label_set_xalign(GTK_LABEL(e.status),0);
    pack(root,e.status,FALSE);
    g_signal_connect(e.canvas,"draw",G_CALLBACK(paint),&e);
    g_signal_connect(e.canvas,"size-allocate",G_CALLBACK(allocate),&e);
    g_signal_connect(e.canvas,"notify::scale-factor",G_CALLBACK(dpi_change),&e);
    g_signal_connect(e.canvas,"motion-notify-event",G_CALLBACK(motion),&e);
    g_signal_connect(e.canvas,"button-press-event",G_CALLBACK(pointer),&e);
    g_signal_connect(e.canvas,"button-release-event",G_CALLBACK(pointer),&e);
    g_signal_connect(e.canvas,"scroll-event",G_CALLBACK(wheel),&e);
    g_signal_connect(e.canvas,"grab-broken-event",G_CALLBACK(lost),&e);
    g_signal_connect(e.canvas,"focus-out-event",G_CALLBACK(lost),&e);
    g_signal_connect(e.win,"key-press-event",G_CALLBACK(key),&e);
    g_signal_connect(e.win,"delete-event",G_CALLBACK(closing),&e);
    sync_canvas(&e);
    gtk_widget_show_all(e.win);
    GtkListBoxRow *first=gtk_list_box_get_row_at_index(GTK_LIST_BOX(rail),0);
    gtk_list_box_select_row(GTK_LIST_BOX(rail),first);
    select_tool(GTK_LIST_BOX(rail),first,&e);
    gtk_widget_grab_focus(e.canvas);
    g_main_loop_run(e.loop);
    gtk_widget_destroy(e.win);
    g_main_loop_unref(e.loop);
    if (e.surface) cairo_surface_destroy(e.surface);
}
