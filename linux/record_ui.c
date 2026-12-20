/* GTK controls remain on the main thread. The worker borrows its Job and
 * immutable path/source IDs until join. No audio selection survives a run. */
#include "kz.h"
#include <gtk/gtk.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    GtkWidget *dialog, *source, *format, *rate, *duration, *cursor;
    GtkWidget *inputs[2], *gain[2], *summary;
    int available[2];
} Setup;

typedef struct {
    Job *job;
    GtkWidget *dialog, *status, *signal, *pause, *stop;
    int last_status;
} Panel;

static void pack(GtkWidget *box,GtkWidget *widget) {
    gtk_box_pack_start(GTK_BOX(box),widget,FALSE,FALSE,0);
}

static void row(GtkWidget *grid,int y,const char *label,GtkWidget *widget) {
    GtkWidget *name=gtk_label_new(label);
    gtk_widget_set_halign(name,GTK_ALIGN_START);
    gtk_label_set_mnemonic_widget(GTK_LABEL(name),widget);
    gtk_widget_set_hexpand(widget,TRUE);
    gtk_grid_attach(GTK_GRID(grid),name,0,y,1,1);
    gtk_grid_attach(GTK_GRID(grid),widget,1,y,1,1);
}

static GtkWidget *combo(void) {
    GtkWidget *list=gtk_combo_box_text_new();
    GtkCellRenderer *cell;
    GList *cells=gtk_cell_layout_get_cells(GTK_CELL_LAYOUT(list));
    if(cells) {
        cell=cells->data;
        g_object_set(cell,"ellipsize",PANGO_ELLIPSIZE_END,"max-width-chars",38,NULL);
    }
    g_list_free(cells);
    return list;
}

static int gif_selected(Setup *s) {
    return !g_strcmp0(gtk_combo_box_get_active_id(GTK_COMBO_BOX(s->format)),"gif");
}

static void input_changed(GtkComboBox *input,gpointer data) {
    gtk_widget_set_sensitive(data,gtk_combo_box_get_active(input)>0);
}

static void change_format(GtkComboBox *format,gpointer data) {
    (void)format;
    Setup *s=data;
    int gif=gif_selected(s);
    gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(s->rate));
    const char *mp4_rates[]={"30","60",NULL};
    const char *gif_rates[]={"5","10","15",NULL};
    const char **rates=gif?gif_rates:mp4_rates;
    for(int i=0;rates[i];i++) gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->rate),rates[i],rates[i]);
    gtk_combo_box_set_active(GTK_COMBO_BOX(s->rate),gif?1:0);
    gtk_spin_button_set_range(GTK_SPIN_BUTTON(s->duration),1,gif?30:7200);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(s->duration),gif?10:300);
    for(int i=0;i<2;i++) {
        gtk_combo_box_set_active(GTK_COMBO_BOX(s->inputs[i]),0);
        gtk_widget_set_sensitive(s->inputs[i],!gif && s->available[i]);
        gtk_widget_set_sensitive(s->gain[i],FALSE);
    }
    gtk_label_set_text(GTK_LABEL(s->summary),gif
        ?T("Silent GIF · 256 colors · up to 1280 × 720",
           "GIF без звука · 256 цветов · до 1280 × 720")
        :T("MP4 · H.264 software · up to 4096 × 2160",
           "MP4 · программный H.264 · до 4096 × 2160"));
}

static void make_setup(Setup *s) {
    s->dialog=gtk_dialog_new_with_buttons(T("Kirizen · Record","Kirizen · Запись"),
        NULL,GTK_DIALOG_MODAL,T("Close","Закрыть"),GTK_RESPONSE_CANCEL,
        T("Choose file and start…","Выбрать файл и начать…"),GTK_RESPONSE_ACCEPT,NULL);
    GtkDialog *dialog=GTK_DIALOG(s->dialog);
    gtk_window_set_default_size(GTK_WINDOW(dialog),480,-1);
    gtk_style_context_add_class(gtk_widget_get_style_context(
        gtk_dialog_get_widget_for_response(dialog,GTK_RESPONSE_ACCEPT)),"suggested-action");
    GtkWidget *body=gtk_dialog_get_content_area(dialog);
    gtk_container_set_border_width(GTK_CONTAINER(body),16);
    gtk_box_set_spacing(GTK_BOX(body),10);
    GtkWidget *grid=gtk_grid_new();
    gtk_grid_set_row_spacing(GTK_GRID(grid),7);
    gtk_grid_set_column_spacing(GTK_GRID(grid),12);
    pack(body,grid);
    s->source=combo();
    gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->source),"region",T("Region","Область"));
    gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->source),"monitor",
        wayland()?T("Monitor via portal","Монитор через портал"):T("One monitor","Один монитор"));
    if(!wayland()) gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->source),"all",
                                             T("Entire desktop","Весь рабочий стол"));
    gtk_combo_box_set_active(GTK_COMBO_BOX(s->source),0);
    row(grid,0,T("Source","Источник"),s->source);
    s->format=combo();
    if(video_encoder(0)) gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->format),"mp4","MP4");
    if(video_encoder(1)) gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->format),"gif","GIF");
    row(grid,1,T("Format","Формат"),s->format);
    s->rate=combo();
    row(grid,2,T("Requested FPS","Кадров/с (запрос)"),s->rate);
    s->duration=gtk_spin_button_new_with_range(1,7200,1);
    gtk_spin_button_set_numeric(GTK_SPIN_BUTTON(s->duration),TRUE);
    row(grid,3,T("Limit, seconds","Лимит, секунд"),s->duration);
    s->cursor=gtk_check_button_new_with_label(T("Include pointer","Записывать указатель"));
    gtk_grid_attach(GTK_GRID(grid),s->cursor,1,4,1,1);
    Device devices[64];
    int n=audio_list(devices,G_N_ELEMENTS(devices));
    for(int i=0;i<2;i++) {
        s->inputs[i]=combo();
        GtkComboBoxText *list=GTK_COMBO_BOX_TEXT(s->inputs[i]);
        for(int k=0;k<n;k++) if(devices[k].monitor==!i) s->available[i]++;
        gtk_combo_box_text_append_text(list,s->available[i]?T("Off","Выкл."):T("Unavailable","Недоступно"));
        for(int k=0;k<n;k++) if(devices[k].monitor==!i) {
            g_autofree char *description=g_strdup_printf("%s · %s",devices[k].label,devices[k].id);
            gtk_combo_box_text_append(list,devices[k].id,description);
        }
        row(grid,5+2*i,i?T("Microphone","Микрофон"):T("System sound","Звук системы"),s->inputs[i]);
        s->gain[i]=gtk_spin_button_new_with_range(0,200,1);
        gtk_spin_button_set_value(GTK_SPIN_BUTTON(s->gain[i]),100);
        gtk_spin_button_set_numeric(GTK_SPIN_BUTTON(s->gain[i]),TRUE);
        row(grid,6+2*i,i?T("Mic gain, %","Микрофон, %"):T("System gain, %","Система, %"),s->gain[i]);
        g_signal_connect(s->inputs[i],"changed",G_CALLBACK(input_changed),s->gain[i]);
    }
    s->summary=gtk_label_new(NULL);
    pack(body,s->summary);
    GtkWidget *warning=gtk_label_new(T(
        "Everything visible in the selected area can be recorded, including the control panel. "
        "Choose only audio sources you have permission to record.",
        "В запись может попасть всё видимое в выбранной области, включая панель управления. "
        "Выбирайте только разрешённые источники звука."));
    gtk_label_set_line_wrap(GTK_LABEL(warning),TRUE);
    gtk_label_set_max_width_chars(GTK_LABEL(warning),54);
    pack(body,warning);
    g_signal_connect(s->format,"changed",G_CALLBACK(change_format),s);
    gtk_combo_box_set_active(GTK_COMBO_BOX(s->format),0);
    gtk_widget_show_all(s->dialog);
}

static int select_source(Job *j,int mode) {
    Frame *f=&j->source;
    if(prepare_source(f,j->cursor)) {
        fail(T("Cannot open the selected screen. Check the source, permissions and cursor mode.",
               "Не удалось открыть экран. Проверьте источник, разрешения и режим указателя."));
        return 0;
    }
    int ok=1;
    if(mode==0) {
        ok=select_region(f,&j->region,NULL,NULL,1)==RECORD;
    } else if(mode==1 && !wayland()) {
        if(f->nm==0) {
            fail(T("Monitor geometry unavailable. Select a region instead.",
                   "Границы мониторов недоступны. Выберите область."));
            ok=0;
        } else {
            GtkWidget *dialog=gtk_dialog_new_with_buttons(T("Choose monitor","Выберите монитор"),
                NULL,GTK_DIALOG_MODAL,T("Cancel","Отмена"),GTK_RESPONSE_CANCEL,
                T("Select","Выбрать"),GTK_RESPONSE_ACCEPT,NULL);
            GtkWidget *monitors=combo();
            pack(gtk_dialog_get_content_area(GTK_DIALOG(dialog)),monitors);
            for(int i=0;i<f->nm;i++) {
                Box b=f->monitors[i];
                g_autofree char *name=g_strdup_printf("%d · %d × %d (%d, %d)",i+1,b.w,b.h,b.x,b.y);
                gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(monitors),name);
            }
            gtk_combo_box_set_active(GTK_COMBO_BOX(monitors),0);
            gtk_widget_show_all(dialog);
            int choice=gtk_dialog_run(GTK_DIALOG(dialog));
            int index=gtk_combo_box_get_active(GTK_COMBO_BOX(monitors));
            ok=choice==GTK_RESPONSE_ACCEPT && index>=0 && index<f->nm;
            if(ok) j->region=f->monitors[index];
            gtk_widget_destroy(dialog);
        }
    } else {
        j->region=(Box){0,0,f->w,f->h};
    }
    free(f->data);
    f->data=NULL;
    if(ok && (j->region.w<16 || j->region.h<16)) {
        fail(T("Select at least 16 × 16 pixels.","Выберите не менее 16 × 16 пикселей."));
        ok=0;
    }
    if(!ok) release_source();
    return ok;
}

static const char *level(int enabled,int active,int signal) {
    if(!enabled) return T("off","выкл.");
    if(!active) return "—";
    return signal?T("signal","сигнал"):T("quiet","тихо");
}

static gboolean progress(gpointer data) {
    Panel *p=data;
    Job *j=p->job;
    if(g_atomic_int_get(&j->done)) {
        gtk_dialog_response(GTK_DIALOG(p->dialog),GTK_RESPONSE_CLOSE);
        return G_SOURCE_REMOVE;
    }
    int state=g_atomic_int_get(&j->status), elapsed=g_atomic_int_get(&j->elapsed);
    int stopping=g_atomic_int_get(&j->stop) || state==3;
    const char *title=stopping?T("Finishing","Завершение")
        :state==2?T("Paused","Пауза"):state==1?T("● Recording","● Запись"):T("Starting","Запуск");
    g_autofree char *text=g_strdup_printf(T("%s   %02d:%02d   ·   %d skipped",
                                            "%s   %02d:%02d   ·   пропущено %d"),
        title,elapsed/60,elapsed%60,g_atomic_int_get(&j->drops));
    gtk_label_set_text(GTK_LABEL(p->status),text);
    if((stopping?3:state)!=p->last_status) {
        gtk_window_set_title(GTK_WINDOW(p->dialog),title);
        gtk_button_set_label(GTK_BUTTON(p->pause),state==2?T("Resume","Продолжить"):T("Pause","Пауза"));
        p->last_status=stopping?3:state;
    }
    int levels=g_atomic_int_get(&j->levels),active=state==1&&!stopping;
    g_autofree char *signal=g_strdup_printf(T("System %s  ·  Mic %s","Система %s  ·  Микрофон %s"),
        level(j->system_id!=NULL,active,levels&1),level(j->mic_id!=NULL,active,levels&2));
    gtk_label_set_text(GTK_LABEL(p->signal),signal);
    gtk_widget_set_sensitive(p->stop,!stopping);
    gtk_widget_set_sensitive(p->pause,!stopping && (state==1 || state==2) &&
                             g_atomic_int_get(&j->paused)==(state==2));
    return G_SOURCE_CONTINUE;
}

static void toggle_pause(GtkButton *button,gpointer data) {
    Panel *p=data;
    if(!gtk_widget_get_sensitive(GTK_WIDGET(button))) return;
    gtk_widget_set_sensitive(GTK_WIDGET(button),FALSE);
    g_atomic_int_set(&p->job->paused,!g_atomic_int_get(&p->job->paused));
    signal_worker();
}

static void stop_clicked(GtkButton *button,gpointer data) {
    Panel *p=data;
    (void)button;
    g_atomic_int_set(&p->job->stop,1);
    signal_worker();
    gtk_widget_set_sensitive(p->pause,FALSE);
    gtk_widget_set_sensitive(p->stop,FALSE);
}

static gboolean shortcut(GtkWidget *widget,GdkEventKey *key,gpointer data) {
    (void)widget;
    Panel *p=data;
    if((key->state&(GDK_CONTROL_MASK|GDK_SHIFT_MASK))!=(GDK_CONTROL_MASK|GDK_SHIFT_MASK)) return FALSE;
    if(key->keyval==GDK_KEY_F10) toggle_pause(GTK_BUTTON(p->pause),p);
    else if(key->keyval==GDK_KEY_F11) stop_clicked(NULL,p);
    else return FALSE;
    return TRUE;
}

static void control_panel(Job *j) {
    Panel p={.job=j,.last_status=-1};
    p.dialog=gtk_dialog_new();
    gtk_window_set_keep_above(GTK_WINDOW(p.dialog),TRUE);
    gtk_window_set_resizable(GTK_WINDOW(p.dialog),FALSE);
    GtkWidget *body=gtk_dialog_get_content_area(GTK_DIALOG(p.dialog));
    gtk_container_set_border_width(GTK_CONTAINER(body),10);
    gtk_box_set_spacing(GTK_BOX(body),5);
    p.status=gtk_label_new(NULL);
    p.signal=gtk_label_new(NULL);
    pack(body,p.status);
    pack(body,p.signal);
    GtkWidget *buttons=gtk_box_new(GTK_ORIENTATION_HORIZONTAL,6);
    gtk_box_set_homogeneous(GTK_BOX(buttons),TRUE);
    pack(body,buttons);
    p.pause=gtk_button_new_with_label(T("Pause","Пауза"));
    p.stop=gtk_button_new_with_label(T("Stop","Стоп"));
    gtk_widget_set_tooltip_text(p.pause,"Ctrl+Shift+F10");
    gtk_widget_set_tooltip_text(p.stop,"Ctrl+Shift+F11");
    gtk_style_context_add_class(gtk_widget_get_style_context(p.stop),"destructive-action");
    pack(buttons,p.pause);
    pack(buttons,p.stop);
    g_signal_connect(p.pause,"clicked",G_CALLBACK(toggle_pause),&p);
    g_signal_connect(p.stop,"clicked",G_CALLBACK(stop_clicked),&p);
    g_signal_connect(p.dialog,"key-press-event",G_CALLBACK(shortcut),&p);
    progress(&p);
    gtk_widget_show_all(p.dialog);
    gdk_display_sync(gtk_widget_get_display(p.dialog));
    GThread *thread=g_thread_try_new("kirizen-encode",record_worker,j,NULL);
    if(!thread) {
        release_source();
        j->error=T("Cannot start the recorder","Не удалось запустить запись");
    } else {
        guint timer=g_timeout_add(150,progress,&p);
        /* Escape and window close request a clean stop. Keep the indicator
         * alive through finalization and retire the timer before returning. */
        while(gtk_dialog_run(GTK_DIALOG(p.dialog))!=GTK_RESPONSE_CLOSE) {
            stop_clicked(NULL,&p);
            if(g_atomic_int_get(&j->done)) {
                g_source_remove(timer);
                break;
            }
        }
        g_thread_join(thread);
    }
    gtk_widget_destroy(p.dialog);
}

int recording_window(void) {
    if(!video_encoder(0) && !video_encoder(1)) {
        fail(T("No usable MP4 or GIF encoder found.","Доступный кодировщик MP4 или GIF не найден."));
        return 1;
    }
    Setup s={0};
    make_setup(&s);
    int rc=0;
    while(gtk_dialog_run(GTK_DIALOG(s.dialog))==GTK_RESPONSE_ACCEPT) {
        int mode=gtk_combo_box_get_active(GTK_COMBO_BOX(s.source));
        const char *rate=gtk_combo_box_get_active_id(GTK_COMBO_BOX(s.rate));
        if(mode<0 || !rate || gtk_combo_box_get_active(GTK_COMBO_BOX(s.format))<0) {
            fail(T("Select a source, format and frame rate.","Выберите источник, формат и частоту кадров."));
            continue;
        }
        Job j={.gif=gif_selected(&s),
            .cursor=gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(s.cursor)),
            .fps=atoi(rate),
            .seconds=gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(s.duration)),
            .gain_system=gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(s.gain[0])),
            .gain_mic=gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(s.gain[1]))};
        g_autofree char *system=g_strdup(gtk_combo_box_get_active_id(GTK_COMBO_BOX(s.inputs[0])));
        g_autofree char *mic=g_strdup(gtk_combo_box_get_active_id(GTK_COMBO_BOX(s.inputs[1])));
        gtk_combo_box_set_active(GTK_COMBO_BOX(s.inputs[0]),0);
        gtk_combo_box_set_active(GTK_COMBO_BOX(s.inputs[1]),0);
        if(!j.gif) {
            j.system_id=system;
            j.mic_id=mic;
        }
        if(j.mic_id && !confirm(T("Record the selected microphone for this session?",
                                 "Записывать выбранный микрофон в этом сеансе?"))) continue;
        g_autofree char *path=choose_path(j.gif?"gif":"mp4",1);
        if(!path) continue;
        j.path=path;
        gtk_widget_hide(s.dialog);
        gdk_display_sync(gtk_widget_get_display(s.dialog));
        if(select_source(&j,mode)) {
            control_panel(&j);
            rc=j.error!=NULL;
            if(j.error) {
                g_autofree char *message=g_strdup_printf(T("%s. Check the destination for an incomplete file.",
                    "%s. Проверьте папку назначения на наличие незавершённого файла."),j.error);
                fail(message);
            } else {
                g_autofree char *message=g_strdup_printf(T("Saved · %d s · %d skipped",
                    "Сохранено · %d с · пропущено %d"),j.elapsed,j.drops);
                gtk_label_set_text(GTK_LABEL(s.summary),message);
            }
        }
        gtk_widget_show(s.dialog);
    }
    gtk_widget_destroy(s.dialog);
    return rc;
}
