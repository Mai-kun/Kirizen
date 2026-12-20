// Run only under smoke.sh's isolated Xvfb fixture, after validating the
// synthetic root color. Never request an audio input or a real display.
#include "kz.h"
#include <glib.h>
#include <libavformat/avformat.h>
#include <libavcodec/avcodec.h>
#include <assert.h>
#include <stdlib.h>
#include <unistd.h>
#include <string.h>
#include <sys/stat.h>

// Link wrappers only in this test executable. No Pulse connection. Simulate
// silent samples, then a failed reopen and concurrent Stop during resume.
static Job *injected;
static int starts;
int __wrap_audio_start(const char *source,int gain,const char *mic,int level,const int *stop) {
    (void)gain; (void)level;
    assert(injected && !strcmp(source,"fixture.monitor") && !mic && stop==&injected->stop);
    if(++starts==1) return 0;
    g_atomic_int_set(&injected->stop,1);
    return -1;
}
int __wrap_audio_pull(int16_t *stereo,int frames) {
    assert(injected && frames>0 && frames<=4800);
    memset(stereo,0,(size_t)frames*2*sizeof *stereo);
    g_atomic_int_set(&injected->paused,1);
    return 0;
}

static void until(Job *j,int state) {
    gint64 end=g_get_monotonic_time()+8000000;
    while(g_atomic_int_get(&j->status)!=state) {
        assert(g_get_monotonic_time()<end && !g_atomic_int_get(&j->done));
        g_usleep(10000);
    }
}
static void decode(const char *file,int fps) {
    AVFormatContext *f=NULL;
    assert(!avformat_open_input(&f,file,NULL,NULL));
    assert(avformat_find_stream_info(f,NULL)>=0 && f->nb_streams==1);
    AVCodecParameters *p=f->streams[0]->codecpar;
    assert(p->codec_id==AV_CODEC_ID_H264 && p->width==160 && p->height==120);
    const AVCodec *codec=avcodec_find_decoder(p->codec_id);
    AVCodecContext *d=avcodec_alloc_context3(codec);
    assert(d && !avcodec_parameters_to_context(d,p) && !avcodec_open2(d,codec,NULL));
    AVPacket *packet=av_packet_alloc();
    AVFrame *frame=av_frame_alloc();
    int count=0;
    while(av_read_frame(f,packet)==0) {
        assert(avcodec_send_packet(d,packet)==0);
        av_packet_unref(packet);
        while(!avcodec_receive_frame(d,frame)){
            assert(frame->width==160 && frame->height==120);
            // BT.709 limited-range Y for the Xvfb background #2468AC.
            assert(abs(frame->data[0][0]-97)<8);
            count++;
        }
    }
    assert(count>1 && count<=fps*3);
    g_print("Xvfb worker: %d decoded H264 frames, %.3f s active track\n",count,(double)f->duration/AV_TIME_BASE);
    avcodec_free_context(&d);
    av_packet_free(&packet);
    av_frame_free(&frame);
    avformat_close_input(&f);
}
int main(void) {
    assert(!g_strcmp0(g_getenv("KZ_XVFB"),"1") && !wayland());
    av_log_set_level(AV_LOG_ERROR);
    g_autofree char *path=g_build_filename(g_get_home_dir(),"fixture.mp4",NULL);
    Job job={.kbps=8000,.fps=30,.seconds=4,.region={16,16,160,120},.path=path};
    assert(!prepare_source(&job.source,0));
    Frame *s=&job.source;
    assert(s->w==1280 && s->h==800 && s->nm>0);
    for(int i=0;i<1280*800;i++)assert(!memcmp(s->data+4*i,"\xac\x68\x24",3));
    free(s->data);s->data=NULL;
    Frame cursor={0};
    assert(!x11_grab(&cursor,1) && cursor.topology==s->topology);
    free(cursor.data);
    GThread *thread=g_thread_new("worker-test",record_worker,&job);
    until(&job,1);
    g_usleep(380000);
    g_atomic_int_set(&job.paused,1);
    signal_worker();
    until(&job,2);
    g_usleep(230000);
    g_atomic_int_set(&job.paused,0);
    signal_worker();
    until(&job,1);
    g_usleep(380000);
    g_atomic_int_set(&job.stop,1);
    signal_worker();
    g_thread_join(thread);
    assert(!job.error && job.done);
    decode(path,30);
    job.stop=job.done=0;
    record_worker(&job);
    assert(job.error && job.done); // never replace the first recording
    decode(path,30);
    assert(!unlink(path));
    job.done=0;
    job.stop=1;
    record_worker(&job);
    assert(job.error && job.done && access(path,F_OK));
    job.done=job.stop=0;
    g_autofree char *alias=g_build_filename(g_get_home_dir(),"redirect",NULL);
    g_autofree char *link_path=g_build_filename(alias,"fixture.mp4",NULL);
    assert(!symlink(g_get_home_dir(),alias));
    assert(stage_directory(link_path,0)<0 && stage_directory(path,1)<0);
    assert(!unlink(alias));
    g_autofree char *dir=g_build_filename(g_get_home_dir(),"resume",NULL);
    assert(!mkdir(dir,0700));
    g_autofree char *output=g_build_filename(dir,"failed.mp4",NULL);
    Job fault={.source=job.source,.region=job.region,.kbps=8000,.fps=30,.seconds=4,
               .system_id="fixture.monitor",.gain_system=100,.path=output};
    injected=&fault;
    thread=g_thread_new("audio-resume",record_worker,&fault);
    until(&fault,2);
    g_atomic_int_set(&fault.paused,0);
    signal_worker();
    g_thread_join(thread);
    assert(starts==2 && fault.error && fault.done && fault.stop && access(output,F_OK));
    injected=NULL;
    g_print("Injected resume setup failure plus Stop withheld destination OK\n");
    job.source.topology^=1;
    record_worker(&job);
    assert(job.error && job.done && access(path,F_OK));
    g_print("Xvfb cursor request, pause/resume, early stop, symlink, collision and stale topology refusal OK\n");
    return 0;
}
