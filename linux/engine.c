// A single serial CPU encoder consumes the latest frame. Frame slots derive
// from active monotonic time. No queue grows while a sink is behind.
#define _GNU_SOURCE
#include "kz.h"
#include <glib.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <stdlib.h>
#include <math.h>
#include <sys/stat.h>
#include <string.h>

static GMutex control;
static GCond change;

void signal_worker(void) {
    g_mutex_lock(&control);
    g_cond_signal(&change);
    g_mutex_unlock(&control);
}
static int interrupted(Job *job) {
    return g_atomic_int_get(&job->paused)||g_atomic_int_get(&job->stop);
}
int prepare_source(Frame *out,int cursor) {
    if(!wayland()) return x11_grab(out,cursor);
    uint32_t node;
    int fd=portal_stream(cursor,&node);
    if(fd<0) return -1;
    if(pipe_start(fd,node,portal_serial()) || pipe_frame(out,5000) || !portal_alive() || pipe_pause(1)) {
        free(out->data);
        out->data=NULL;
        release_source();
        return -1;
    }
    return 0;
}
void release_source(void) {
    if(wayland()) {pipe_stop();portal_close();}
}

static int current(Job *j,Frame *next,int wait) {
    int result=wayland()?pipe_frame(next,wait):x11_grab(next,j->cursor);
    if((wayland()&&!portal_alive()) || (!result && (next->w!=j->source.w ||
        next->h!=j->source.h || next->topology!=j->source.topology))) return -1;
    return result;
}
static void extract(const Frame *f,Box b,unsigned char *dst,int w,int h) {
    for(int y=0;y<h;y++) {
        int row=b.y+(2*y+1)*b.h/(2*h);
        const unsigned char *src=f->data+4*((size_t)row*f->w+b.x);
        if(w==b.w) memcpy(dst,src,4*w);
        else for(int x=0;x<w;x++) memcpy(dst+4*x,src+4*((2*x+1)*b.w/(2*w)),4);
        dst+=4*w;
    }
}

static int valid_target(const char *path,int gif) {
    if(!path || !g_path_is_absolute(path) || !g_str_has_suffix(path,gif?".gif":".mp4")) return 0;
    g_autofree char *dir=g_path_get_dirname(path);
    g_autofree char *resolved=realpath(dir,NULL);
    struct stat s;
    return resolved && !strcmp(dir,resolved) && lstat(path,&s)<0 && errno==ENOENT;
}

static const char *run(Job *j,int fd) {
    const char *source_error=T("Source unavailable or changed","Источник недоступен или изменился");
    const char *audio_error=T("Requested audio source lost or unavailable","Запрошенный источник звука недоступен");
    const char *codec_error=T("Encoder or storage failure","Ошибка кодирования или записи");
    Box b=j->region;
    int sound=j->system_id||j->mic_id;
    if(b.x<0||b.y<0||b.w<16||b.h<16||b.x>j->source.w-b.w||b.y>j->source.h-b.h ||
       j->seconds<1 || j->seconds>(j->gif?30:7200)) return source_error;
    double factor=fmin(1.0,fmin((j->gif?1280.:4096.)/b.w,(j->gif?720.:2160.)/b.h));
    int w=b.w*factor,h=b.h*factor;
    if(!j->gif) {w&=~1;h&=~1;}
    if(w<16||h<16 || encode_begin(fd,w,h,j->fps,j->gif,sound)) return codec_error;
    g_autofree unsigned char *buf=g_try_malloc_n((size_t)w*h,4);
    if(!buf) return codec_error;
    int next=0,limit=j->seconds*j->fps,skipped=0;
    while(next<limit && !g_atomic_int_get(&j->stop)) {
        if(wayland() && (!portal_alive() || pipe_pause(0))) return source_error;
        int first=next;
        Frame f={0};
        if(current(j,&f,4000)) {free(f.data);return source_error;}
        extract(&f,b,buf,w,h);
        free(f.data);
        if(g_atomic_int_get(&j->stop)) break;
        if(sound && audio_start(j->system_id,j->gain_system,j->mic_id,j->gain_mic)) return audio_error;
        gint64 start=g_get_monotonic_time();
        g_atomic_int_set(&j->status,1);
        while(next<limit) {
            if(next!=first) {
                if(g_atomic_int_get(&j->stop)||g_atomic_int_get(&j->paused)) break;
                gint64 remaining=start+G_USEC_PER_SEC*(gint64)(next-first)/j->fps-g_get_monotonic_time();
                if(remaining>0) {
                    g_mutex_lock(&control);
                    gint64 until=g_get_monotonic_time()+remaining;
                    while(!interrupted(j) && g_cond_wait_until(&change,&control,until)) {}
                    g_mutex_unlock(&control);
                }
                if(interrupted(j)) break;
                Frame fresh={0};
                int result=current(j,&fresh,0);
                if(result<0){free(fresh.data);return source_error;}
                if(!result){extract(&fresh,b,buf,w,h);free(fresh.data);}
            }
            if(interrupted(j)) break;
            int64_t elapsed=g_get_monotonic_time()-start;
            int slot=MAX((int64_t)next,first+elapsed*j->fps/G_USEC_PER_SEC);
            if(slot>=limit) slot=limit-1;
            if(slot-next>j->fps) return T("Recorder overloaded","Перегрузка записи");
            skipped+=slot-next;
            if(encode_video(buf,slot)) return codec_error;
            if(sound) {
                int samples=(slot+1-next)*(48000/j->fps);
                while(samples) {
                    int16_t pcm[9600];
                    int chunk=MIN(samples,4800);
                    if(audio_pull(pcm,chunk)) return audio_error;
                    if(encode_audio(pcm,chunk)) return codec_error;
                    samples-=chunk;
                }
                g_atomic_int_set(&j->levels,audio_levels());
            }
            next=slot+1;
            g_atomic_int_set(&j->elapsed,next/j->fps);
            g_atomic_int_set(&j->drops,skipped+(wayland()?pipe_dropped():0));
        }
        audio_stop();
        if(next>=limit || g_atomic_int_get(&j->stop)) break;
        if(wayland() && pipe_pause(1)) return source_error;
        g_atomic_int_set(&j->status,2);
        g_atomic_int_set(&j->levels,0);
        g_mutex_lock(&control);
        while(g_atomic_int_get(&j->paused)&&!g_atomic_int_get(&j->stop)) g_cond_wait(&change,&control);
        g_mutex_unlock(&control);
    }
    g_atomic_int_set(&j->status,3);
    if(!next) return T("Stopped before the first frame","Остановка до первого кадра");
    return encode_finish()?codec_error:NULL;
}

void *record_worker(void *job) {
    Job *j=job;
    j->error=T("Choose a new file in a trusted local folder","Выберите новое имя в доверенной локальной папке");
    if(valid_target(j->path,j->gif)) {
        g_autofree char *dir=g_path_get_dirname(j->path);
        g_autofree char *temp=g_build_filename(dir,"Kirizen.incomplete.XXXXXX",NULL);
        int fd=g_mkstemp_full(temp,O_RDWR|O_CLOEXEC,0600);
        if(fd>=0) {
            j->error=run(j,fd);
            audio_stop();
            encode_abort();
            struct stat a,b;
            if(!j->error && (fsync(fd)||publish_fd(fd,j->path)))
                j->error=T("Publication failed. Check the incomplete file.","Ошибка публикации. Проверьте незавершённый файл.");
            if(!fstat(fd,&a)&&!lstat(temp,&b)&&a.st_ino==b.st_ino&&a.st_dev==b.st_dev&&
               (!j->error||!a.st_size)) unlink(temp);
            close(fd);
        }
    }
    release_source();
    g_atomic_int_set(&j->done,1);
    return NULL;
}
