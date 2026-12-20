#pragma once
#include <stdint.h>
#include <stddef.h>

typedef struct {int x,y,w,h;} Box;
typedef struct {int w,h; unsigned char *data; int nm,nw; Box monitors[64],windows[512]; uint64_t topology; uint32_t ids[512];} Frame;
int x11_available(void);
int x11_grab(Frame *out,int cursor);
int portal_version(const char *interface);
int portal_grab(Frame *out);
int portal_stream(int cursor,uint32_t *node);
uint64_t portal_serial(void);
int portal_alive(void);
void portal_close(void);
int pipe_start(int fd,uint32_t node,uint64_t serial);
int pipe_frame(Frame *out,int timeout_ms);
void pipe_stop(void);

const char *video_encoder(int gif);
int encode_begin(int fd,int width,int height,int fps,int gif,int audio);
int encode_video(const unsigned char *bgrx,int64_t slot);
int encode_audio(const int16_t *stereo,int frames);
int encode_finish(void);
void encode_abort(void);

typedef struct {char id[512],label[512]; int monitor;} Device;
int audio_list(Device *devices,int limit);
int audio_start(const char *system_id,int system_gain,const char *mic_id,int mic_gain);
int audio_pull(int16_t *stereo,int frames);
void audio_stop(void);

typedef struct Doc Doc;
typedef struct {int x,y;} Point;
typedef struct {int w,h,alpha; const unsigned char *pixels;} Pixels;
enum {PEN,HIGHLIGHT,ERASE,LINE,ARROW,RECTANGLE,ELLIPSE,TEXT,CROP,PAN,RESIZE,BLUR,PIXELATE,STEP,SAMPLE,REDACT,DOUBLE_ARROW};
Doc *doc_crop(const unsigned char *bgrx,int w,int h,Box box,const Point *lasso,int count);
Doc *doc_open(const char *path);
void doc_drop(Doc *doc);
Pixels doc_view(const Doc *doc);
int doc_append(Doc *doc,const unsigned char *bgrx,int w,int h,Box box);
int doc_dirty(const Doc *doc);
int doc_action(Doc *doc,int action,int w,int h); /* 0 undo 1 redo 2 rotate 3 resize */
int doc_draw(Doc *doc,int tool,const Point *points,int count,unsigned rgb,int width,int opacity,int fill,const unsigned char *mask,int mw,int mh);
int doc_save(Doc *doc,const char *path,int quality,int mark_saved);
int doc_redact(Doc *doc,const char *path,Box box);
int name_valid(const char *pattern);
int make_name(char *out,size_t cap,const char *pattern,const char *date,const char *time,int w,int h,const char *mode,int seq);
int publish_fd(int fd,const char *path);
extern int russian;
#define T(en,ru) (russian ? (ru) : (en))
typedef struct {
 int language,theme,action,delay,history,retain,tray,quality,motion,sound;
 char accent[8],folder[4096],pattern[321],hotkey[64];
} Settings;
extern Settings prefs;
enum {COPY,SAVE,BOTH,ASK,EDIT,OCR,SCROLL,PICK,RECORD};
int load_settings(void);
int save_settings(const Settings *settings);
int wayland(void);
int launch(const char *action);
void fail(const char *message);
int confirm(const char *message);
char *choose_path(const char *ext,int save);
void style_init(void);
void settings_window(void);
int listener(void);
void history_window(void);
void remember(Doc *doc);
void edit_window(Doc *doc);
void recognize(Doc *doc);
int ocr_available(const char *lang);
void color_info(unsigned rgb);
int copy_image(Doc *doc);
int copy_text(const char *text);
int save_image(Doc *doc,const char *ext,int automatic,const char *mode);
int select_region(Frame *frame, Box *box, Point *points,int *count,int recording);
int recording_window(void);
int doc_history(const Doc *doc);
int pipe_dropped(void);
int audio_levels(void);
int pipe_pause(int paused);
int listener_quit(void);
#ifdef KZ_LISTENER
int portal_hotkeys(const char *trigger, void (*notify)(int));
void portal_hotkeys_end(void);
#endif
int take_lock(const char *name);
int hotkey_valid(const char *text);
typedef struct {
 int cursor,gif,fps,seconds,gain_system,gain_mic;
 const char *system_id,*mic_id,*path;
 Box region;
 Frame source;
 int paused,stop,status,elapsed,drops,levels,done;
 const char *error;
} Job;
/* UI sets paused and stop via g_atomic_int_set. Worker writes status
 * 0 starting, 1 active, 2 paused, 3 finishing, elapsed in seconds, drops,
 * levels, done via atomic int. After join error is NULL on success.
 * source from prepare_source is borrowed, pixels freed by UI before worker. */
int prepare_source(Frame *out,int cursor);
void release_source(void);
void *record_worker(void *job);
void signal_worker(void);
void portal_hotkeys_cancel(void);
int doc_enter(Doc *doc);
