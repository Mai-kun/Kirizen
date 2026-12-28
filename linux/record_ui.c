/* GTK controls remain on the main thread. The worker borrows its Job and
 * immutable path/source IDs until join. Never persist microphone consent. */
#include "kz.h"
#include <gtk/gtk.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    GtkWidget *dialog, *source, *format, *rate, *duration, *cursor;
    GtkWidget *inputs[2], *gain[2], *summary, *result, *height, *kbps;
    GtkWidget *mic, *countdown, *key[2];
    int available[2], missing[2], current;
    RecPrefs prefs;
} Setup;

typedef struct {
    Job *job;
    GtkWidget *dialog, *status, *signal, *pause, *stop;
    GtkWidget *scope,*keys;
    const RecPrefs *prefs;
    int last_status,global,counting;
    gint64 deadline;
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

static GtkWidget *page(GtkWidget *book,const char *label) {
    GtkWidget *grid=gtk_grid_new();
    gtk_grid_set_row_spacing(GTK_GRID(grid),8);
    gtk_grid_set_column_spacing(GTK_GRID(grid),12);
    gtk_container_set_border_width(GTK_CONTAINER(grid),12);
    gtk_notebook_append_page(GTK_NOTEBOOK(book),grid,gtk_label_new(label));
    return grid;
}

static GtkWidget *spin(int low,int high,int step,int value) {
    GtkWidget *w=gtk_spin_button_new_with_range(low,high,step);
    gtk_spin_button_set_numeric(GTK_SPIN_BUTTON(w),TRUE);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(w),value);
    return w;
}

static int number(GtkWidget *w) {
    gtk_spin_button_update(GTK_SPIN_BUTTON(w));
    return gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(w));
}

static int selected(GtkWidget *w) {
    return gtk_combo_box_get_active(GTK_COMBO_BOX(w));
}

static int checked(GtkWidget *w) {
    return gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(w));
}

static void audio_state(GtkWidget *widget,gpointer data) {
    (void)widget;
    Setup *s=data;
    gboolean armed=checked(s->mic);
    gboolean gif=s->current==1;
    gboolean missing=FALSE;
    for(int i=0;i<2;i++) {
        int n=selected(s->inputs[i]);
        gtk_widget_set_sensitive(s->gain[i],!gif && n>0 && n!=s->missing[i]);
        if(i) {
            gtk_widget_set_sensitive(s->mic,!gif && n>0 && n!=s->missing[i]);
            if(armed && !gtk_widget_get_sensitive(s->mic)) {
                gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(s->mic),FALSE);
                return;
            }
        }
        missing |= n==s->missing[i];
    }
    const char *desc=gif?T("Silent GIF · 256 colors","GIF без звука · 256 цветов"):
        missing?T("Saved audio device unavailable. Check Audio.","Сохранённое устройство недоступно. Проверьте звук."):
        !audio_encoder()?T("AAC unavailable · Silent video only","AAC недоступен · Только видео без звука"):
        selected(s->inputs[0])>0 ?
            (armed?T("System sound + microphone","Звук системы и микрофон"):T("System sound only","Только звук системы")):
            (armed?T("Microphone only","Только микрофон"):T("Audio off","Звук выключен"));
    gtk_label_set_text(GTK_LABEL(s->summary),desc);
}

static void stash_format(Setup *s) {
    int index=s->current;
    if(index<0) return;
    RecPrefs *p=&s->prefs;
    const char *rate=gtk_combo_box_get_active_id(GTK_COMBO_BOX(s->rate));
    const char *height=gtk_combo_box_get_active_id(GTK_COMBO_BOX(s->height));
    p->fps[index]=rate?atoi(rate):0;
    p->height[index]=height?atoi(height):-1;
    p->seconds[index]=number(s->duration);
    p->cursor[index]=checked(s->cursor);
}

static void change_format(GtkComboBox *format,gpointer data) {
    Setup *s=data;
    stash_format(s);
    int gif=!g_strcmp0(gtk_combo_box_get_active_id(format),"gif");
    s->current=gif;
    RecPrefs *p=&s->prefs;
    const int rates[][3]={{30,60,0},{5,10,15}};
    const int heights[]={0,360,480,720,1080,1440,2160};
    gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(s->rate));
    gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(s->height));
    for(int i=0;i<3 && rates[gif][i];i++) {
        char id[16];
        g_snprintf(id,sizeof id,"%d",rates[gif][i]);
        gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->rate),id,id);
        if(p->fps[gif]==rates[gif][i]) gtk_combo_box_set_active(GTK_COMBO_BOX(s->rate),i);
    }
    for(int i=0;i<(gif?4:7);i++) {
        char id[16];
        g_snprintf(id,sizeof id,"%d",heights[i]);
        gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->height),id,i?id:T("Auto","Авто"));
        if(p->height[gif]==heights[i]) gtk_combo_box_set_active(GTK_COMBO_BOX(s->height),i);
    }
    gtk_spin_button_set_range(GTK_SPIN_BUTTON(s->duration),1,gif?30:7200);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(s->duration),p->seconds[gif]);
    gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(s->cursor),p->cursor[gif]);
    gtk_widget_set_sensitive(s->kbps,!gif);
    for(int i=0;i<2;i++) gtk_widget_set_sensitive(s->inputs[i],!gif && s->available[i]);
    gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(s->mic),FALSE);
    audio_state(NULL,s);
}

static gboolean setup_key(GtkWidget *w,GdkEventKey *key,gpointer data) {
    (void)data;
    if((key->state & gtk_accelerator_get_default_mod_mask())!=GDK_CONTROL_MASK) return FALSE;
    if(key->keyval==GDK_KEY_Return)
        gtk_dialog_response(GTK_DIALOG(w),GTK_RESPONSE_ACCEPT);
    else if(key->keyval==GDK_KEY_s || key->keyval==GDK_KEY_Cyrillic_yeru)
        gtk_dialog_response(GTK_DIALOG(w),GTK_RESPONSE_APPLY);
    else return FALSE;
    return TRUE;
}

static void make_setup(Setup *s) {
    RecPrefs *p=&s->prefs;
    s->dialog=gtk_dialog_new_with_buttons(T("Kirizen · Record","Kirizen · Запись"),
        NULL,GTK_DIALOG_MODAL,T("Close","Закрыть"),GTK_RESPONSE_CANCEL,
        T("Apply","Применить"),GTK_RESPONSE_APPLY,
        T("Choose file and start…","Выбрать файл и начать…"),GTK_RESPONSE_ACCEPT,NULL);
    GtkDialog *dialog=GTK_DIALOG(s->dialog);
    gtk_window_set_default_size(GTK_WINDOW(dialog),490,-1);
    gtk_style_context_add_class(gtk_widget_get_style_context(
        gtk_dialog_get_widget_for_response(dialog,GTK_RESPONSE_ACCEPT)),"suggested-action");
    GtkWidget *body=gtk_dialog_get_content_area(dialog);
    gtk_container_set_border_width(GTK_CONTAINER(body),14);
    gtk_box_set_spacing(GTK_BOX(body),8);
    GtkWidget *book=gtk_notebook_new();
    pack(body,book);
    GtkWidget *grid=page(book,T("Video","Видео"));
    s->source=combo();
    gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->source),"region",T("Region","Область"));
    gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->source),"monitor",
        wayland()?T("Monitor via portal","Монитор через портал"):T("One monitor","Один монитор"));
    if(!wayland()) gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->source),"all",
                                             T("Entire desktop","Весь рабочий стол"));
    gtk_combo_box_set_active(GTK_COMBO_BOX(s->source),0);
    row(grid,0,T("Source","Источник"),s->source);
    s->format=combo();
    if(video_encoder(0)) gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->format),"mp4","MP4 · H.264");
    if(video_encoder(1)) gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(s->format),"gif","GIF");
    row(grid,1,T("Format","Формат"),s->format);
    s->rate=combo();
    row(grid,2,T("Requested FPS","Кадров/с (запрос)"),s->rate);
    s->duration=spin(1,7200,1,300);
    row(grid,3,T("Limit, seconds","Лимит, секунд"),s->duration);
    s->height=combo();
    row(grid,4,T("Maximum height, px","Макс. высота, пикс."),s->height);
    s->kbps=spin(500,50000,500,p->kbps);
    row(grid,5,T("MP4 target, kb/s","Битрейт MP4, кбит/с"),s->kbps);
    s->cursor=gtk_check_button_new_with_label(T("Include pointer","Записывать указатель"));
    gtk_grid_attach(GTK_GRID(grid),s->cursor,1,6,1,1);
    GtkWidget *bounds=gtk_label_new(T("Up to 4096 × 2160 MP4 or 1280 × 720 GIF",
                                      "До 4096 × 2160 для MP4 или 1280 × 720 для GIF"));
    gtk_grid_attach(GTK_GRID(grid),bounds,0,7,2,1);
    if(encoder_issue()) {
        GtkWidget *issue=gtk_label_new(encoder_issue());
        gtk_label_set_line_wrap(GTK_LABEL(issue),TRUE);
        gtk_label_set_max_width_chars(GTK_LABEL(issue),48);
        gtk_grid_attach(GTK_GRID(grid),issue,0,8,2,1);
    }

    grid=page(book,T("Audio","Звук"));
    Device devices[64];
    int n=audio_encoder()?audio_list(devices,G_N_ELEMENTS(devices)):0;
    for(int i=0;i<2;i++) {
        const char *saved=i?p->mic:p->playback;
        s->inputs[i]=combo();
        GtkComboBoxText *list=GTK_COMBO_BOX_TEXT(s->inputs[i]);
        gtk_combo_box_text_append_text(list,T("Off","Выкл."));
        for(int k=0;k<n;k++) if(devices[k].monitor==!i) {
            g_autofree char *description=g_strdup_printf("%s · %s",devices[k].label,devices[k].id);
            gtk_combo_box_text_append(list,devices[k].id,description);
            s->available[i]++;
        }
        s->missing[i]=-1;
        if(!*saved) gtk_combo_box_set_active(GTK_COMBO_BOX(list),0);
        else if(!gtk_combo_box_set_active_id(GTK_COMBO_BOX(list),saved)) {
            s->missing[i]=++s->available[i];
            gtk_combo_box_text_append(list,saved,T("Unavailable · reselect","Недоступно · выберите заново"));
            gtk_combo_box_set_active(GTK_COMBO_BOX(list),s->missing[i]);
        }
        row(grid,2*i,i?T("Microphone","Микрофон"):T("System sound","Звук системы"),s->inputs[i]);
        s->gain[i]=spin(0,200,1,p->gain[i]);
        row(grid,1+2*i,i?T("Mic gain, %","Микрофон, %"):T("System gain, %","Система, %"),s->gain[i]);
        g_signal_connect(s->inputs[i],"changed",G_CALLBACK(audio_state),s);
    }
    s->mic=gtk_check_button_new_with_label(T("Use microphone for this recording",
                                             "Использовать микрофон для этой записи"));
    gtk_grid_attach(GTK_GRID(grid),s->mic,0,4,2,1);
    g_signal_connect(s->mic,"toggled",G_CALLBACK(audio_state),s);
    GtkWidget *sound=gtk_label_new(!audio_encoder()?T("Audio unavailable. Check FFmpeg for MP4, PCM input, aresample and AAC encoding.",
        "Звук недоступен. Проверьте поддержку MP4, ввода PCM, aresample и кодирования AAC в FFmpeg."):
        n<=0?T("No local PulseAudio sources. Reopen after connecting.",
               "Нет источников PulseAudio. После подключения откройте окно заново."):
        T("Devices are remembered. Microphone consent expires after each attempt.",
          "Устройства запоминаются. Подтверждайте запись микрофона при каждом запуске."));
    gtk_label_set_line_wrap(GTK_LABEL(sound),TRUE);
    gtk_label_set_max_width_chars(GTK_LABEL(sound),44);
    gtk_grid_attach(GTK_GRID(grid),sound,0,5,2,1);

    grid=page(book,T("Controls","Управление"));
    s->countdown=spin(0,30,1,p->countdown);
    row(grid,0,T("Countdown, seconds","Отсчёт, секунд"),s->countdown);
    for(int i=0;i<2;i++) {
        s->key[i]=gtk_entry_new();
        gtk_entry_set_max_length(GTK_ENTRY(s->key[i]),63);
        gtk_entry_set_text(GTK_ENTRY(s->key[i]),i?p->stop_key:p->pause_key);
        row(grid,1+i,i?T("Stop","Стоп"):T("Pause / resume","Пауза / продолжить"),s->key[i]);
    }
    GtkWidget *help=gtk_label_new(T("Use two modifiers and a letter, digit or F1–F12. Example <Control><Shift>F10. "
        "Your desktop may change or refuse these shortcuts.",
        "Задайте два модификатора и букву, цифру или F1–F12. Пример <Control><Shift>F10. "
        "Система может изменить или отклонить сочетания."));
    gtk_label_set_line_wrap(GTK_LABEL(help),TRUE);
    gtk_label_set_max_width_chars(GTK_LABEL(help),44);
    gtk_grid_attach(GTK_GRID(grid),help,0,3,2,1);
    s->summary=gtk_label_new(NULL);
    pack(body,s->summary);
    s->result=gtk_label_new(NULL);
    pack(body,s->result);
    GtkWidget *warning=gtk_label_new(T(
        "The panel can appear in the video. Move it outside the selected area during countdown. "
        "Record only content and audio you have permission to capture.",
        "Панель может попасть в кадр. Во время отсчёта переместите её за пределы области. "
        "Записывайте только разрешённые материалы и звук."));
    gtk_label_set_line_wrap(GTK_LABEL(warning),TRUE);
    gtk_label_set_max_width_chars(GTK_LABEL(warning),54);
    pack(body,warning);
    g_signal_connect(s->format,"changed",G_CALLBACK(change_format),s);
    g_signal_connect(dialog,"key-press-event",G_CALLBACK(setup_key),NULL);
    s->current=-1;
    if(!gtk_combo_box_set_active_id(GTK_COMBO_BOX(s->format),p->gif?"gif":"mp4")) {
        change_format(GTK_COMBO_BOX(s->format),s);
        gtk_label_set_text(GTK_LABEL(s->summary),T("Encoder unavailable. Choose a format.",
                                                   "Кодировщик недоступен. Выберите формат."));
    }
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
    const char *pause=p->global?record_key_label(1):p->prefs->pause_key;
    const char *stop=p->global?record_key_label(0):p->prefs->stop_key;
    g_autofree char *keys=g_strdup_printf("%s   ·   %s",pause?pause:"—",stop?stop:"—");
    if(g_strcmp0(gtk_label_get_text(GTK_LABEL(p->keys)),keys)) {
        gtk_label_set_text(GTK_LABEL(p->keys),keys);
        gtk_widget_set_tooltip_text(p->pause,pause);
        gtk_widget_set_tooltip_text(p->stop,stop);
    }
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
    if(p->counting) {
        gtk_dialog_response(GTK_DIALOG(p->dialog),GTK_RESPONSE_CANCEL);
        return;
    }
    g_atomic_int_set(&p->job->stop,1);
    signal_worker();
    gtk_widget_set_sensitive(p->pause,FALSE);
    gtk_widget_set_sensitive(p->stop,FALSE);
}

static Panel *live; // GTK main context only, until record_keys_end().
static void notify_key(int command) {
    Panel *p=live;
    if(!p) return;
    if(command<0) {
        p->global=0;
        gtk_label_set_text(GTK_LABEL(p->scope),T("Global shortcuts lost · Focus this panel",
                                                  "Общие клавиши отключены · Перейдите на панель"));
    } else if(command) toggle_pause(GTK_BUTTON(p->pause),p);
    else stop_clicked(NULL,p);
}

static gboolean shortcut(GtkWidget *widget,GdkEventKey *key,gpointer data) {
    (void)widget;
    Panel *p=data;
    if(p->global) return FALSE;
    for(int i=0;i<2;i++) {
        guint symbol;
        GdkModifierType mods;
        gtk_accelerator_parse(i?p->prefs->stop_key:p->prefs->pause_key,&symbol,&mods);
        if(gdk_keyval_to_lower(key->keyval)!=gdk_keyval_to_lower(symbol) ||
           (key->state & gtk_accelerator_get_default_mod_mask())!=mods) continue;
        notify_key(i==0);
        return TRUE;
    }
    return FALSE;
}

static gboolean count_tick(gpointer data) {
    Panel *p=data;
    gint64 left=p->deadline-g_get_monotonic_time();
    if(left<=0) {
        gtk_dialog_response(GTK_DIALOG(p->dialog),GTK_RESPONSE_ACCEPT);
        return G_SOURCE_REMOVE;
    }
    g_autofree char *message=g_strdup_printf(T("Starting in %d s · Esc cancels","Начало через %d с · Esc отменяет"),
        (int)((left+G_USEC_PER_SEC-1)/G_USEC_PER_SEC));
    gtk_label_set_text(GTK_LABEL(p->status),message);
    return G_SOURCE_CONTINUE;
}

static int countdown(Panel *p,int seconds) {
    if(!seconds) return 1;
    p->counting=1;
    gtk_window_set_title(GTK_WINDOW(p->dialog),T("Countdown","Отсчёт"));
    gtk_widget_set_sensitive(p->pause,FALSE);
    gtk_button_set_label(GTK_BUTTON(p->stop),T("Cancel","Отмена"));
    p->deadline=g_get_monotonic_time()+seconds*G_USEC_PER_SEC;
    count_tick(p);
    guint timer=g_timeout_add(200,count_tick,p);
    int ok=gtk_dialog_run(GTK_DIALOG(p->dialog))==GTK_RESPONSE_ACCEPT;
    if(!ok) g_source_remove(timer);
    p->counting=0;
    gtk_button_set_label(GTK_BUTTON(p->stop),T("Stop","Стоп"));
    return ok;
}

static int control_panel(Job *j,const RecPrefs *prefs) {
    Panel p={.job=j,.prefs=prefs,.last_status=-1};
    p.dialog=gtk_dialog_new();
    gtk_window_set_keep_above(GTK_WINDOW(p.dialog),TRUE);
    gtk_window_set_resizable(GTK_WINDOW(p.dialog),FALSE);
    GtkWidget *body=gtk_dialog_get_content_area(GTK_DIALOG(p.dialog));
    gtk_container_set_border_width(GTK_CONTAINER(body),10);
    gtk_box_set_spacing(GTK_BOX(body),5);
    p.status=gtk_label_new(NULL);
    p.signal=gtk_label_new(NULL);
    p.scope=gtk_label_new(NULL);
    p.keys=gtk_label_new(NULL);
    gtk_label_set_max_width_chars(GTK_LABEL(p.keys),48);
    gtk_label_set_ellipsize(GTK_LABEL(p.keys),PANGO_ELLIPSIZE_END);
    pack(body,p.status);
    pack(body,p.signal);
    pack(body,p.scope);
    pack(body,p.keys);
    GtkWidget *buttons=gtk_box_new(GTK_ORIENTATION_HORIZONTAL,6);
    gtk_box_set_homogeneous(GTK_BOX(buttons),TRUE);
    pack(body,buttons);
    p.pause=gtk_button_new_with_label(T("Pause","Пауза"));
    p.stop=gtk_button_new_with_label(T("Stop","Стоп"));
    gtk_style_context_add_class(gtk_widget_get_style_context(p.stop),"destructive-action");
    pack(buttons,p.pause);
    pack(buttons,p.stop);
    g_signal_connect(p.pause,"clicked",G_CALLBACK(toggle_pause),&p);
    g_signal_connect(p.stop,"clicked",G_CALLBACK(stop_clicked),&p);
    g_signal_connect(p.dialog,"key-press-event",G_CALLBACK(shortcut),&p);
    p.global=!record_keys(prefs->pause_key,prefs->stop_key,notify_key);
    if(!p.global && !confirm(T("Global shortcuts unavailable. Continue with focused panel controls?",
                              "Общие клавиши недоступны. Использовать кнопки и клавиши на панели?"))) {
        record_keys_end();
        release_source();
        gtk_widget_destroy(p.dialog);
        return 0;
    }
    live=&p;
    gtk_label_set_text(GTK_LABEL(p.scope),p.global?T("Global shortcuts","Общие клавиши"):
                       T("Focus this panel for shortcuts","Клавиши работают на панели"));
    progress(&p);
    gtk_widget_show_all(p.dialog);
    gdk_display_sync(gtk_widget_get_display(p.dialog));
    int start=countdown(&p,prefs->countdown);
    if(start) {
        p.last_status=-1;
        progress(&p);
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
    } else release_source();
    live=NULL;
    record_keys_end();
    gtk_widget_destroy(p.dialog);
    return start;
}

static int read_form(Setup *s,int start) {
    RecPrefs *p=&s->prefs;
    if(selected(s->source)<0 || selected(s->format)<0 || selected(s->rate)<0) {
        fail(T("Select a source, format and frame rate.","Выберите источник, формат и частоту кадров."));
        return 0;
    }
    stash_format(s);
    p->gif=s->current;
    p->countdown=number(s->countdown);
    p->kbps=number(s->kbps);
    for(int i=0;i<2;i++) {
        int n=selected(s->inputs[i]);
        if(start && !p->gif && !i && (n<0 || n==s->missing[i])) {
            fail(T("Select the system sound device again or turn system sound off.",
                   "Выберите устройство системного звука заново или отключите звук."));
            return 0;
        }
        const char *id=gtk_combo_box_get_active_id(GTK_COMBO_BOX(s->inputs[i]));
        g_strlcpy(i?p->mic:p->playback,id?id:"",sizeof p->playback);
        p->gain[i]=number(s->gain[i]);
        if(g_strlcpy(i?p->stop_key:p->pause_key,gtk_entry_get_text(GTK_ENTRY(s->key[i])),
                     sizeof p->pause_key)>=sizeof p->pause_key) {
            fail(T("Shortcut too long","Слишком длинное сочетание клавиш"));
            return 0;
        }
    }
    if(!rec_valid(p) || hotkey_same(p->pause_key,prefs.hotkey) || hotkey_same(p->stop_key,prefs.hotkey)) {
        fail(T("Check recording limits and choose two distinct, valid shortcuts.",
               "Проверьте ограничения записи и задайте два разных допустимых сочетания."));
        return 0;
    }
    if(rec_save(p)) {
        fail(T("Recording preferences changed or cannot be saved. Reopen Record.",
               "Настройки записи изменены или не сохранены. Откройте запись заново."));
        return 0;
    }
    return 1;
}

int recording_window(void) {
    if(!video_encoder(0) && !video_encoder(1)) {
        fail(encoder_issue());
        return 1;
    }
    Setup s={0};
    if(rec_load(&s.prefs)) {
        fail(T("Cannot read recording preferences. Back up recorder.ini and restore a valid file.",
               "Настройки записи недоступны. Сохраните копию recorder.ini и восстановите корректный файл."));
        return 1;
    }
    make_setup(&s);
    int rc=0;
    for(;;) {
        int reply=gtk_dialog_run(GTK_DIALOG(s.dialog));
        int start=reply==GTK_RESPONSE_ACCEPT;
        if(!start && reply!=GTK_RESPONSE_APPLY) break;
        gtk_label_set_text(GTK_LABEL(s.result),"");
        int mic=checked(s.mic);
        if(start) gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(s.mic),FALSE);
        if(!read_form(&s,start)) continue;
        if(!start) {
            gtk_label_set_text(GTK_LABEL(s.result),T("Preferences saved","Настройки сохранены"));
            continue;
        }
        RecPrefs *p=&s.prefs;
        int f=p->gif;
        Job j={.gif=f,.cursor=p->cursor[f],.fps=p->fps[f],.seconds=p->seconds[f],
               .height=p->height[f],.kbps=p->kbps,.gain_system=p->gain[0],.gain_mic=p->gain[1]};
        if(!f) {
            j.system_id=*p->playback?p->playback:NULL;
            j.mic_id=mic && *p->mic?p->mic:NULL;
        }
        if(j.mic_id && !confirm(T("Record the selected microphone for this session?",
                                 "Записывать выбранный микрофон в этом сеансе?"))) continue;
        g_autofree char *path=choose_path(j.gif?"gif":"mp4",1);
        if(!path) continue;
        j.path=path;
        gtk_widget_hide(s.dialog);
        gdk_display_sync(gtk_widget_get_display(s.dialog));
        if(select_source(&j,selected(s.source)) && control_panel(&j,p)) {
            rc=j.error!=NULL;
            if(j.error) {
                g_autofree char *message=g_strdup_printf(T("%s. Check the destination for an incomplete file.",
                    "%s. Проверьте папку назначения на наличие незавершённого файла."),j.error);
                fail(message);
            } else {
                if(j.cleanup_warning) fail(T("Recording saved. A staging file may remain in the destination.",
                    "Запись сохранена. В папке назначения мог остаться временный файл."));
                g_autofree char *message=g_strdup_printf(
                    T("Saved · %d s · %d skipped · %d reused","Сохранено · %d с · пропущено %d · повторов %d"),
                    j.elapsed,j.drops,j.reused);
                gtk_label_set_text(GTK_LABEL(s.result),message);
            }
        }
        gtk_widget_show(s.dialog);
    }
    gtk_widget_destroy(s.dialog);
    return rc;
}
