/* A preview of one authorized image. The transforms for drawing and input
 * use the same GTK allocation, never a compositor-global pointer coordinate. */
#include "kz.h"
#include <gtk/gtk.h>
#include <math.h>

typedef struct {
    GtkWidget *window, *canvas;
    GMainLoop *loop;
    cairo_surface_t *image;
    const Frame *frame;
    GdkRGBA accent;
    Box selection, previous;
    Point anchor, pointer, *points;
    int count, result;
    gboolean portal, recording, dragging, freeform, lens, inside, overflow;
} Selection;

typedef struct { double x, y, scale; } Placement;

static Placement fit(const Selection *s) {
    double w = gtk_widget_get_allocated_width(s->canvas);
    double h = gtk_widget_get_allocated_height(s->canvas);
    double k = MIN(w / s->frame->w, h / s->frame->h);
    return (Placement){(w - k * s->frame->w) / 2, (h - k * s->frame->h) / 2, k};
}

static void locate(Selection *s, double x, double y) {
    Placement p = fit(s);
    s->inside = FALSE;
    if (p.scale <= 0) return;
    x = (x - p.x) / p.scale;
    y = (y - p.y) / p.scale;
    s->inside = x >= 0 && x < s->frame->w && y >= 0 && y < s->frame->h;
    s->pointer.x = (int)CLAMP(x, 0, s->frame->w - 1);
    s->pointer.y = (int)CLAMP(y, 0, s->frame->h - 1);
}

static gboolean valid(const Frame *f, Box r) {
    return r.x >= 0 && r.y >= 0 && r.w > 0 && r.h > 0 &&
           r.x <= f->w - r.w && r.y <= f->h - r.h;
}

static void rectangle(Selection *s, Box box) {
    s->selection = box;
    s->count = 0;
    s->overflow = FALSE;
}

static void drag(Selection *s) {
    Point a = s->anchor, b = s->pointer;
    if (!s->freeform) {
        rectangle(s, (Box){MIN(a.x,b.x), MIN(a.y,b.y), abs(a.x-b.x)+1, abs(a.y-b.y)+1});
        return;
    }
    if (s->count && s->points[s->count - 1].x == b.x &&
                    s->points[s->count - 1].y == b.y) return;
    if (s->count >= 8192) {
        s->overflow = TRUE;
        s->selection = (Box){0};
        return;
    }
    s->points[s->count++] = b;
    Box r = s->selection;
    int l = MIN(r.x,b.x), t = MIN(r.y,b.y);
    s->selection = (Box){l, t, MAX(r.x+r.w,b.x+1)-l, MAX(r.y+r.h,b.y+1)-t};
}

static gboolean mouse(GtkWidget *widget, GdkEventButton *e, gpointer data) {
    Selection *s = data;
    if (e->button != 1) return FALSE;
    locate(s, e->x, e->y);
    if (e->type == GDK_BUTTON_PRESS && s->inside) {
        s->dragging = TRUE;
        s->anchor = s->pointer;
        rectangle(s, (Box){s->pointer.x,s->pointer.y,1,1});
        drag(s);
    } else if (e->type == GDK_BUTTON_RELEASE && s->dragging) {
        drag(s);
        s->dragging = FALSE;
    }
    gtk_widget_queue_draw(widget);
    return TRUE;
}

static void disarm(Selection *s) {
    if (s->dragging) {
        s->dragging = FALSE;
        rectangle(s, (Box){0});
        gtk_widget_queue_draw(s->canvas);
    }
}

static gboolean lost(GtkWidget *widget, GdkEvent *event, gpointer data) {
    (void)widget;
    (void)event;
    Selection *s = data;
    disarm(s);
    s->inside = FALSE;
    return FALSE;
}

static gboolean motion(GtkWidget *widget, GdkEventMotion *e, gpointer data) {
    Selection *s = data;
    locate(s, e->x, e->y);
    if (s->dragging && !(e->state & GDK_BUTTON1_MASK)) disarm(s);
    if (s->dragging) drag(s);
    if (s->dragging || s->lens) gtk_widget_queue_draw(widget);
    return TRUE;
}

static gboolean crossing(GtkWidget *widget, GdkEventCrossing *event, gpointer data) {
    Selection *s = data;
    if (event->type == GDK_ENTER_NOTIFY) locate(s, event->x, event->y);
    else s->inside = FALSE;
    if (s->lens) gtk_widget_queue_draw(widget);
    return FALSE;
}

static void sample(cairo_t *cr, cairo_surface_t *image, double x, double y, double k) {
    cairo_save(cr);
    cairo_translate(cr, x, y);
    cairo_scale(cr, k, k);
    cairo_set_source_surface(cr, image, 0, 0);
    cairo_pattern_set_filter(cairo_get_source(cr), CAIRO_FILTER_NEAREST);
    cairo_paint(cr);
    cairo_restore(cr);
}

static void outline(cairo_t *cr, const Selection *s, Placement p) {
    if (s->freeform && s->count) {
        for (int i = 0; i < s->count; i++)
            cairo_line_to(cr, p.x + s->points[i].x*p.scale, p.y + s->points[i].y*p.scale);
        cairo_close_path(cr);
    } else {
        Box r = s->selection;
        cairo_rectangle(cr,p.x + r.x*p.scale,p.y + r.y*p.scale,r.w*p.scale,r.h*p.scale);
    }
}

static void hints(Selection *s, cairo_t *cr, int w, int h) {
    const char *action[] = {
        T("Copy","Копировать"), T("Save","Сохранить"), T("Copy + save","Копировать и сохранить"),
        T("Actions","Действия"), T("Edit","Редактор"), T("OCR","Текст")
    };
    const char *enter = s->recording ? T("Use region","Выбрать область") : action[CLAMP(prefs.action, COPY, OCR)];
    GString *hint = g_string_new("Kirizen   ");
    if (s->overflow) g_string_append(hint, T("Too many points. Draw again.","Слишком много точек. Повторите."));
    else if (s->freeform) g_string_append(hint,T("Freeform","Лассо"));
    else if (s->selection.w) g_string_append_printf(hint,"%d × %d",s->selection.w,s->selection.h);
    else g_string_append(hint,T("Drag to select","Выделите область"));
    g_string_append_printf(hint,"   ·   Enter  %s   ·   Esc  %s\n",enter,T("Cancel","Отмена"));
    g_string_append(hint,T("A  All    Z  Lens    ↑↓←→  Move    Shift+↑↓←→  Resize",
                           "A  Всё    Z  Лупа    ↑↓←→  Сдвиг    Shift+↑↓←→  Размер"));
    if (s->frame->nm) g_string_append(hint,T("    M  Monitor","    M  Монитор"));
    if (s->frame->nw) g_string_append(hint,T("    W  Visible window","    W  Видимое окно"));
    if (valid(s->frame,s->previous)) g_string_append(hint,T("    R  Recall","    R  Повторить"));
    if (!s->recording) {
        g_string_append(hint,T("\nCtrl+C  Copy    Ctrl+S  Save    Ctrl+E  Edit    O  OCR    P  Color    F  Freeform",
                               "\nCtrl+C  Копия    Ctrl+S  Файл    Ctrl+E  Редактор    O  Текст    P  Цвет    F  Лассо"));
        if (!s->portal && !s->freeform) g_string_append(hint,T("    S  Scroll","    S  Прокрутка"));
    }
    PangoLayout *label = gtk_widget_create_pango_layout(s->canvas, hint->str);
    g_string_free(hint, TRUE);
    pango_layout_set_alignment(label, PANGO_ALIGN_CENTER);
    int tw, th;
    pango_layout_get_pixel_size(label, &tw, &th);
    if (tw > w - 40) {
        pango_layout_set_width(label, MAX(w-40,1)*PANGO_SCALE);
        pango_layout_set_wrap(label, PANGO_WRAP_WORD_CHAR);
        pango_layout_get_pixel_size(label, &tw, &th);
    }
    int x=(w-tw)/2, y=MAX(10,h-th-24);
    Placement p=fit(s);
    if (s->inside && p.y + s->pointer.y*p.scale >= y-12) y=18;
    cairo_new_path(cr);
    cairo_arc(cr,x+tw+4,y-2,8,-G_PI_2,0);
    cairo_arc(cr,x+tw+4,y+th+2,8,0,G_PI_2);
    cairo_arc(cr,x-4,y+th+2,8,G_PI_2,G_PI);
    cairo_arc(cr,x-4,y-2,8,G_PI,3*G_PI_2);
    cairo_close_path(cr);
    cairo_set_source_rgba(cr,0.06,0.08,0.10,0.96);
    cairo_fill(cr);
    cairo_set_source_rgb(cr,1,1,1);
    cairo_move_to(cr,x,y);
    pango_cairo_show_layout(cr,label);
    g_object_unref(label);
}

static gboolean draw(GtkWidget *widget, cairo_t *cr, gpointer data) {
    Selection *s = data;
    Placement p = fit(s);
    if (p.scale <= 0) return TRUE;
    int w=gtk_widget_get_allocated_width(widget), h=gtk_widget_get_allocated_height(widget);
    cairo_set_source_rgb(cr,.08,.08,.09);
    cairo_paint(cr);
    sample(cr,s->image,p.x,p.y,p.scale);
    cairo_save(cr);
    cairo_set_fill_rule(cr, CAIRO_FILL_RULE_EVEN_ODD);
    cairo_rectangle(cr,0,0,w,h);
    gboolean ready = valid(s->frame,s->selection) && (!s->freeform || s->count>=3);
    if (ready) outline(cr,s,p);
    cairo_set_source_rgba(cr,0,0,0,.43);
    cairo_fill(cr);
    if (ready) {
        outline(cr,s,p);
        cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);
        cairo_set_source_rgb(cr,1,1,1);
        cairo_set_line_width(cr,3);
        cairo_stroke_preserve(cr);
        gdk_cairo_set_source_rgba(cr,&s->accent);
        cairo_set_line_width(cr,1.5);
        cairo_stroke(cr);
    }
    cairo_restore(cr);
    hints(s,cr,w,h);
    if (s->lens && s->inside) {
        int x = p.x + s->pointer.x*p.scale < w/2 ? w-74 : 74;
        int y = h/2;
        cairo_save(cr);
        cairo_arc(cr,x,y,60,0,2*G_PI);
        cairo_clip(cr);
        cairo_set_source_rgb(cr,.15,.15,.15);
        cairo_paint(cr);
        sample(cr,s->image,x-5-s->pointer.x*10,y-5-s->pointer.y*10,10);
        cairo_restore(cr);
        cairo_arc(cr,x,y,60,0,2*G_PI);
        cairo_new_sub_path(cr);
        cairo_rectangle(cr,x-5,y-5,10,10);
        cairo_set_source_rgb(cr,0,0,0);
        cairo_set_line_width(cr,3);
        cairo_stroke_preserve(cr);
        cairo_set_source_rgb(cr,1,1,1);
        cairo_set_line_width(cr,1);
        cairo_stroke(cr);
    }
    return TRUE;
}

static void finish(Selection *s,int action) {
    s->result=action;
    g_main_loop_quit(s->loop);
}

/* Use the equivalent keys on a Russian keyboard even when no Latin group
 * exists. Leave non-printable keys (arrows, Escape, Enter) unchanged. */
static guint shortcut(guint keyval) {
    guint k=gdk_keyval_to_lower(keyval);
    switch (gdk_keyval_to_unicode(k)) {
        case 0x0444: return GDK_KEY_a;
        case 0x0441: return GDK_KEY_c;
        case 0x0443: return GDK_KEY_e;
        case 0x0430: return GDK_KEY_f;
        case 0x044c: return GDK_KEY_m;
        case 0x0449: return GDK_KEY_o;
        case 0x0437: return GDK_KEY_p;
        case 0x043a: return GDK_KEY_r;
        case 0x044b: return GDK_KEY_s;
        case 0x0446: return GDK_KEY_w;
        case 0x044f: return GDK_KEY_z;
        default: return k;
    }
}

static gboolean key(GtkWidget *widget, GdkEventKey *event, gpointer data) {
    (void)widget;
    Selection *s = data;
    guint k=shortcut(event->keyval);
    if (k==GDK_KEY_Escape) {finish(s,-1);return TRUE;}
    if (s->dragging) return TRUE;
    const Frame *f=s->frame;
    Box r=s->selection;
    int action=-1;
    if (k==GDK_KEY_Return || k==GDK_KEY_KP_Enter) action=s->recording ? RECORD : prefs.action;
    else if (event->state & GDK_CONTROL_MASK) {
        if (s->recording) return TRUE;
        if (k==GDK_KEY_c) action=COPY;
        else if (k==GDK_KEY_s) action=SAVE;
        else if (k==GDK_KEY_e) action=EDIT;
    } else if (k==GDK_KEY_z) s->lens=!s->lens;
    else if (k==GDK_KEY_a) {
        s->freeform=FALSE;
        rectangle(s,(Box){0,0,f->w,f->h});
    } else if (k==GDK_KEY_r && valid(f,s->previous)) {
        s->freeform=FALSE;
        rectangle(s,s->previous);
    } else if ((k==GDK_KEY_m || k==GDK_KEY_w) && s->inside) {
        int n=k==GDK_KEY_m?f->nm:f->nw;
        const Box *list=k==GDK_KEY_m?f->monitors:f->windows;
        rectangle(s,(Box){0});
        for (int i=0;i<n;++i) {
            Box b=list[i];
            if (valid(f,b) && s->pointer.x>=b.x && s->pointer.x<b.x+b.w &&
                s->pointer.y>=b.y && s->pointer.y<b.y+b.h) {
                s->freeform=FALSE;
                rectangle(s,b);
                break;
            }
        }
    } else if (!s->recording && k==GDK_KEY_f) {
        s->freeform=!s->freeform;
        rectangle(s,(Box){0});
    } else if (!s->recording && k==GDK_KEY_p && s->inside) {
        rectangle(s,(Box){s->pointer.x,s->pointer.y,1,1});
        finish(s,PICK);
        return TRUE;
    } else if (!s->recording && k==GDK_KEY_o) action=OCR;
    else if (!s->recording && k==GDK_KEY_s && !s->portal && !s->freeform) action=SCROLL;
    else if (!s->freeform && valid(f,r)) {
        int dx=(k==GDK_KEY_Right)-(k==GDK_KEY_Left);
        int dy=(k==GDK_KEY_Down)-(k==GDK_KEY_Up);
        if (event->state & GDK_SHIFT_MASK) { r.w+=dx; r.h+=dy; }
        else { r.x+=dx; r.y+=dy; }
        if (valid(f,r)) rectangle(s,r);
    } else return FALSE;
    if (action>=0) {
        if (valid(f,s->selection) && (!s->freeform || s->count>=3)) finish(s,action);
        return TRUE;
    }
    gtk_widget_queue_draw(s->canvas);
    return TRUE;
}

static gboolean close_window(GtkWidget *widget,GdkEvent *event,gpointer data) {
    (void)widget;
    (void)event;
    finish(data,-1);
    return TRUE;
}

int select_region(Frame *frame, Box *box, Point *points, int *count, int recording) {
    if (!frame || !box || !frame->data || frame->w<1 || frame->h<1 ||
        frame->w>32767 || frame->h>32767 || (!recording && (!points || !count))) return -1;
    Selection s={.frame=frame,.points=points,.recording=recording,.portal=wayland(),.result=-1};
    if (!recording && !s.portal && valid(frame,*box)) s.previous=*box;
    if (count) *count=0;
    // GTK completes the last paint before returning. The caller owns an
    // immutable little-endian BGRX frame throughout this nested event loop.
    s.image=cairo_image_surface_create_for_data(frame->data,CAIRO_FORMAT_RGB24,
                                                frame->w,frame->h,frame->w*4);
    if (cairo_surface_status(s.image)!=CAIRO_STATUS_SUCCESS) {
        cairo_surface_destroy(s.image);
        return -1;
    }
    if (!gdk_rgba_parse(&s.accent,prefs.accent)) gdk_rgba_parse(&s.accent,"#407da0");
    s.loop=g_main_loop_new(NULL,FALSE);
    s.window=gtk_window_new(GTK_WINDOW_TOPLEVEL);
    s.canvas=gtk_drawing_area_new();
    gtk_container_add(GTK_CONTAINER(s.window),s.canvas);
    gtk_widget_set_can_focus(s.canvas,TRUE);
    atk_object_set_name(gtk_widget_get_accessible(s.canvas),T("Select image region","Выберите область изображения"));
    gtk_widget_add_events(s.canvas,GDK_BUTTON_PRESS_MASK|GDK_BUTTON_RELEASE_MASK|
                          GDK_POINTER_MOTION_MASK|GDK_ENTER_NOTIFY_MASK|GDK_LEAVE_NOTIFY_MASK);
    g_signal_connect(s.canvas,"draw",G_CALLBACK(draw),&s);
    g_signal_connect(s.canvas,"motion-notify-event",G_CALLBACK(motion),&s);
    g_signal_connect(s.canvas,"button-press-event",G_CALLBACK(mouse),&s);
    g_signal_connect(s.canvas,"button-release-event",G_CALLBACK(mouse),&s);
    g_signal_connect(s.canvas,"enter-notify-event",G_CALLBACK(crossing),&s);
    g_signal_connect(s.canvas,"leave-notify-event",G_CALLBACK(crossing),&s);
    g_signal_connect(s.canvas,"grab-broken-event",G_CALLBACK(lost),&s);
    g_signal_connect(s.window,"focus-out-event",G_CALLBACK(lost),&s);
    g_signal_connect(s.window,"delete-event",G_CALLBACK(close_window),&s);
    g_signal_connect(s.window,"key-press-event",G_CALLBACK(key),&s);
    gtk_window_set_title(GTK_WINDOW(s.window),T("Kirizen — Select","Kirizen — Выбор"));
    gtk_window_set_decorated(GTK_WINDOW(s.window),FALSE);
    int scale=MAX(1,gtk_widget_get_scale_factor(s.window));
    gtk_window_set_default_size(GTK_WINDOW(s.window),MAX(1,frame->w/scale),MAX(1,frame->h/scale));
    gtk_widget_realize(s.window);
    GdkWindow *surface=gtk_widget_get_window(s.window);
    if (!s.portal) gdk_window_set_fullscreen_mode(surface,GDK_FULLSCREEN_ON_ALL_MONITORS);
    GdkCursor *cursor=gdk_cursor_new_from_name(gtk_widget_get_display(s.window),"crosshair");
    gdk_window_set_cursor(surface,cursor);
    g_clear_object(&cursor);
    gtk_window_fullscreen(GTK_WINDOW(s.window));
    gtk_widget_show_all(s.window);
    gtk_widget_grab_focus(s.canvas);
    gtk_window_present(GTK_WINDOW(s.window));
    g_main_loop_run(s.loop);
    gtk_widget_destroy(s.window);
    g_main_loop_unref(s.loop);
    cairo_surface_destroy(s.image);
    if (s.result>=0) {
        *box=s.selection;
        if (count) *count=s.count;
    }
    return s.result;
}
