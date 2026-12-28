#pragma once
#include <stdint.h>
#include <stddef.h>

typedef struct {int x,y,w,h;} Box;
typedef struct {int w,h; unsigned char *data; int nm,nw; Box monitors[64],windows[512]; uint64_t topology; uint32_t ids[512]; size_t bytes;} Frame;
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
int pipe_alive(void);

const char *video_encoder(int gif);
const char *encoder_issue(void);
int encode_begin(int fd,int width,int height,int fps,int gif,int audio,int kbps);
int encode_video(const unsigned char *bgrx,int64_t slot);
int encode_audio(const int16_t *stereo,int frames);
int encode_finish(void);
void encode_abort(void);

typedef struct {char id[512],label[512]; int monitor;} Device;
int audio_list(Device *devices,int limit);
int audio_start(const char *system_id,int system_gain,const char *mic_id,int mic_gain,const int *stop);
int audio_pull(int16_t *stereo,int frames);
void audio_stop(void);

typedef struct Doc Doc;
typedef struct {int x,y;} Point;
typedef struct {int w,h,alpha; const unsigned char *pixels;} Pixels;
enum {PEN,HIGHLIGHT,ERASE,LINE,ARROW,RECTANGLE,ELLIPSE,TEXT,CROP,PAN,RESIZE,BLUR,PIXELATE,STEP,SAMPLE,REDACT,DOUBLE_ARROW};
_Static_assert(sizeof(Box)==16 && sizeof(Point)==8 && sizeof(Pixels)==24 && offsetof(Pixels,pixels)==16, "Rust image ABI");
Doc *doc_crop(const unsigned char *bgrx,size_t len,int w,int h,Box box,const Point *lasso,int count);
Doc *doc_open(const char *path);
void doc_drop(Doc *doc);
/* Pixel memory is borrowed until the next mutation or drop. Consume
 * synchronously before running GTK callbacks or opening modal dialogs. */
Pixels doc_view(const Doc *doc);
int doc_append(Doc *doc,const unsigned char *bgrx,size_t len,int w,int h,Box box);
int doc_dirty(const Doc *doc);
int doc_action(Doc *doc,int action,int w,int h); /* 0 undo 1 redo 2 rotate 3 resize */
int doc_draw(Doc *doc,int tool,const Point *points,int count,unsigned rgb,int width,int opacity,int fill,const unsigned char *mask,int mw,int mh);
int doc_save(Doc *doc,const char *path,int quality,int mark_saved);
int doc_redact(Doc *doc,const char *path,Box box);
int name_valid(const char *pattern);
int make_name(char *out,size_t cap,const char *pattern,const char *date,const char *time,int w,int h,const char *mode,int seq);
/* On success the caller owns the directory descriptor until close. */
int stage_directory(const char *path,int gif);
int publish_fd(int fd,const char *path);
extern int russian;
#define T(en,ru) (russian ? (ru) : (en))
typedef struct {
 int language,theme,action,delay,history,retain,tray,quality,motion,sound;
 char accent[8],folder[4096],pattern[321],hotkey[64];
 int onboarded,updates;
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
int listener(int interactive);
/* The caller owns fd when active is 1. An absent listener yields 0 and
 * an unavailable endpoint yields -1. stop borrows the original connection. */
typedef struct { int active, fd, bound; } ListenerSession;
ListenerSession listener_pin(void);
int listener_stop(ListenerSession session);
int listener_quit(void);
void history_window(void);
void remember(Doc *doc);
void edit_window(Doc *doc);
void recognize(Doc *doc);
const char *ocr_status(void);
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
typedef struct {
 int gif,fps[2],seconds[2],height[2],cursor[2],kbps,countdown,gain[2];
 char playback[512],mic[512],pause_key[64],stop_key[64];
} RecPrefs;
int rec_load(RecPrefs *p);
int rec_save(const RecPrefs *p);
int rec_valid(const RecPrefs *p);
int record_keys(const char *pause_key,const char *stop_key,void (*notify)(int));
void record_keys_end(void);
const char *record_key_label(int pause);
const char *portal_key_label(int pause);
int portal_record_keys(const char *pause,const char *stop,void (*notify)(int));
int hotkey_same(const char *a,const char *b);
int audio_encoder(void);
#ifdef KZ_LISTENER
int portal_hotkeys(const char *trigger, void (*notify)(int));
#endif
void portal_hotkeys_end(void);
int take_lock(const char *name);
int hotkey_valid(const char *text);
typedef struct {
 int cursor,gif,fps,seconds,gain_system,gain_mic;
 int kbps,height,reused,cleanup_warning;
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
