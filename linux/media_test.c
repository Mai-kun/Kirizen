/* Synthetic codec fixture only. No desktop, Pulse client or public files.
 * The decoder reads finalized bytes through a separate demuxer and never
 * borrows encoder frames, timestamps or metadata. */
#define _GNU_SOURCE
#include "kz.h"
#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libswscale/swscale.h>

#define REQUIRE(expr) do { if (!(expr)) { \
    fprintf(stderr, "media fixture failed at line %d: %s\n", __LINE__, #expr); \
    exit(EXIT_FAILURE); \
} } while (0)

enum { RATE = 48000, WIDTH = 318, HEIGHT = 180, SKIP = 3 };

typedef struct {
    int gif, fps, sound, width, height;
    int frames, samples;
    double sine[2], cosine[2];
} Trial;

static int stage(void) {
    int fd = memfd_create("kirizen-media-test", MFD_ALLOW_SEALING | MFD_CLOEXEC);
    REQUIRE(fd >= 0);
    return fd;
}

extern int kz_test_suspend_encoder(void);
extern void kz_test_missing(const char *io, const char *missing);
int russian;

static void stalled_encoder(void) {
    const int width = 1280, height = 720;
    int fd = stage();
    unsigned char *frame = calloc((size_t)width * height, 4);
    REQUIRE(frame);
    REQUIRE(encode_begin(fd, width, height, 30, 0, 0, 8000) == 0);
    REQUIRE(kz_test_suspend_encoder());
    struct timespec begin, end;
    REQUIRE(!clock_gettime(CLOCK_MONOTONIC, &begin));
    REQUIRE(encode_video(frame, 0) < 0);
    REQUIRE(encode_finish() < 0);
    REQUIRE(!clock_gettime(CLOCK_MONOTONIC, &end));
    REQUIRE(end.tv_sec - begin.tv_sec < 9);
    REQUIRE(waitpid(-1, NULL, WNOHANG) < 0 && errno == ECHILD);
    REQUIRE(close(fd) == 0);
    free(frame);
    puts("media: stalled encoder aborted and reaped");
}

static void failure_cases(void) {
    int fd = stage();
    unsigned char frame[16 * 16 * 4] = {0};
    REQUIRE(encode_begin(fd, 16, 16, 10, 1, 1, 8000) < 0);
    REQUIRE(encode_begin(fd, 1281, 16, 10, 1, 0, 8000) < 0);
    REQUIRE(encode_begin(fd, 17, 16, 30, 0, 0, 8000) < 0);
    REQUIRE(encode_begin(fd, 4098, 16, 30, 0, 0, 8000) < 0);
    REQUIRE(encode_begin(fd, 16, 16, 30, 0, 0, 499) < 0);
    REQUIRE(encode_begin(fd, 16, 16, 30, 0, 0, 50001) < 0);
    REQUIRE(audio_encoder());
    REQUIRE(encode_begin(fd, 16, 16, 29, 0, 0, 8000) < 0);
    REQUIRE(encode_begin(fd, 16, 16, 10, 1, 0, 8000) == 0);
    REQUIRE(encode_begin(fd, 16, 16, 10, 1, 0, 8000) < 0);
    REQUIRE(encode_video(frame, 0) == 0);
    REQUIRE(encode_video(frame, 0) < 0);
    REQUIRE(encode_finish() < 0);
    REQUIRE(ftruncate(fd, 0) == 0);
    REQUIRE(encode_begin(fd, 16, 16, 10, 1, 0, 8000) == 0);
    REQUIRE(encode_video(frame, 300) < 0);
    REQUIRE(encode_finish() < 0);
    REQUIRE(ftruncate(fd, 0) == 0);
    REQUIRE(encode_begin(fd, 16, 16, 30, 0, 1, 8000) == 0);
    REQUIRE(encode_video(frame, 0) == 0);
    REQUIRE(encode_finish() < 0); /* Requested AAC must not go missing. */
    REQUIRE(ftruncate(fd, 0) == 0);
    REQUIRE(encode_begin(fd, 16, 16, 30, 0, 1, 8000) == 0);
    REQUIRE(encode_video(frame, 0) == 0);
    int16_t silent[2 * (RATE / 30)] = {0};
    REQUIRE(encode_audio(silent, RATE / 30 - 1) == 0);
    REQUIRE(encode_finish() < 0); /* A partial track must not be published. */
    REQUIRE(ftruncate(fd, 0) == 0);
    REQUIRE(encode_begin(fd, 16, 16, 30, 0, 1, 8000) == 0);
    int16_t pcm[2] = {INT16_MIN, INT16_MAX};
    REQUIRE(encode_audio(pcm, 1) == 0);
    REQUIRE(encode_audio(pcm, 2 * RATE + 1) < 0);
    REQUIRE(encode_finish() < 0);
    REQUIRE(ftruncate(fd, 0) == 0);
    REQUIRE(encode_begin(fd, 16, 16, 10, 1, 0, 8000) == 0);
    REQUIRE(encode_video(frame, 0) == 0);
    REQUIRE(fcntl(fd, F_ADD_SEALS, F_SEAL_WRITE) == 0);
    REQUIRE(encode_finish() < 0); /* The buffered trailer cannot be written. */
    encode_abort();
    REQUIRE(close(fd) == 0);
    puts("media: bounds, duplicate PTS, missing audio and failed final write rejected");
}

static double phase(int channel, int sample) {
    return 2 * M_PI * (channel + 1) * (sample % 48) / 48;
}

static void write_clip(int fd, const Trial *t) {
    REQUIRE(encode_begin(fd, t->width, t->height, t->fps, t->gif, t->sound, 8000) == 0);
    unsigned char *image = malloc((size_t)t->width * t->height * 4);
    REQUIRE(image);
    for (int slot = 0; slot < t->fps; slot++) {
        /* Six binary markers across the top. Red and blue on the lower
         * edge also check channel order and the padded swscale tail. */
        for (int y = 0; y < t->height; y++) {
            for (int x = 0; x < t->width; x++) {
                unsigned char *p = image + 4 * (y * t->width + x);
                int mark = (slot >> (x * 6 / t->width)) & 1;
                p[0] = y < 64 ? mark * 255 : (x >= t->width / 2 ? 255 : 0);
                p[1] = y < 64 ? mark * 255 : 0;
                p[2] = y < 64 ? mark * 255 : (x < t->width / 2 ? 255 : 0);
                p[3] = (unsigned char)(x + y);
            }
        }
        if (slot != SKIP) REQUIRE(encode_video(image, slot) == 0);
        if (t->sound) {
            int16_t pcm[2 * (RATE / 30)];
            int count = RATE / t->fps;
            for (int i = 0; i < count; i++)
                for (int ch = 0; ch < 2; ch++)
                    pcm[2*i+ch] = (int16_t)lrint(8192 * sin(phase(ch, slot * count + i)));
            REQUIRE(encode_audio(pcm, count) == 0);
        }
    }
    free(image);
    REQUIRE(encode_finish() == 0);
    REQUIRE(lseek(fd, 0, SEEK_END) > 0);
    REQUIRE(encode_begin(fd, 16, 16, 10, 1, 0, 8000) < 0); /* Nonempty stage. */
}

static void verify_picture(Trial *t, const AVFrame *f, double pts) {
    int slot = t->frames + (t->frames >= SKIP);
    /* GIF stores integer centiseconds. At 15 fps each absolute slot must
     * round independently, within half a centisecond of its ideal PTS. */
    REQUIRE(slot < t->fps && fabs(pts - (double)slot / t->fps) < (t->fps == 15 ? .0051 : .001));
    REQUIRE(f->width == t->width && f->height == t->height);
    struct SwsContext *s = sws_getContext(f->width, f->height, f->format,
        f->width, f->height, AV_PIX_FMT_RGB24, SWS_POINT, NULL, NULL, NULL);
    REQUIRE(s);
    int stride[4] = {(t->width * 3 + 63) & ~63};
    unsigned char *out[4] = {av_malloc((size_t)stride[0] * t->height)};
    REQUIRE(out[0]);
    REQUIRE(sws_scale(s, (const uint8_t *const *)f->data, f->linesize, 0,
                      f->height, out, stride) == t->height);
    for (int bit = 0; bit < 6; bit++) {
        const unsigned char *p = out[0] + 30 * stride[0] + 3 * ((2*bit+1)*t->width/12);
        for (int c = 0; c < 3; c++) REQUIRE(slot & (1 << bit) ? p[c] > 170 : p[c] < 60);
    }
    const unsigned char *red = out[0] + (t->height - 1) * stride[0] + 30;
    const unsigned char *blue = red + 3 * (t->width - 20);
    REQUIRE(red[0] > 175 && red[1] < 60 && red[2] < 60);
    REQUIRE(blue[2] > 175 && blue[1] < 60 && blue[0] < 60);
    av_free(out[0]);
    sws_freeContext(s);
    t->frames++;
}

static void verify_audio(Trial *t, const AVFrame *f, double pts) {
    REQUIRE(f->format == AV_SAMPLE_FMT_FLTP && f->sample_rate == RATE);
    REQUIRE(f->ch_layout.nb_channels == 2 && f->nb_samples > 0);
    REQUIRE(fabs(pts - (double)t->samples / RATE) < .001);
    for (int ch = 0; ch < 2; ch++) {
        const float *data = (const float *)f->extended_data[ch];
        for (int i = 0; i < f->nb_samples; i++) {
            REQUIRE(isfinite(data[i]));
            t->sine[ch] += data[i] * sin(phase(ch, t->samples + i));
            t->cosine[ch] += data[i] * cos(phase(ch, t->samples + i));
        }
    }
    t->samples += f->nb_samples;
}

static void decode(Trial *t, AVStream *stream, AVCodecContext *decoder, AVPacket *packet) {
    AVFrame *frame = av_frame_alloc();
    REQUIRE(frame && avcodec_send_packet(decoder, packet) == 0);
    int rc;
    while ((rc = avcodec_receive_frame(decoder, frame)) == 0) {
        REQUIRE(frame->best_effort_timestamp != AV_NOPTS_VALUE);
        double pts = frame->best_effort_timestamp * av_q2d(stream->time_base);
        if (decoder->codec_type == AVMEDIA_TYPE_AUDIO) verify_audio(t, frame, pts);
        else verify_picture(t, frame, pts);
        av_frame_unref(frame);
    }
    REQUIRE(rc == (packet ? AVERROR(EAGAIN) : AVERROR_EOF));
    av_frame_free(&frame);
}

static void inspect(int fd, Trial *t) {
    char path[64];
    snprintf(path, sizeof path, "/proc/self/fd/%d", fd);
    AVFormatContext *fmt = NULL;
    REQUIRE(avformat_open_input(&fmt, path, NULL, NULL) == 0);
    REQUIRE(avformat_find_stream_info(fmt, NULL) >= 0);
    REQUIRE(fmt->nb_streams == 1u + t->sound);
    REQUIRE(fabs(fmt->duration / (double)AV_TIME_BASE - 1) < .03);
    AVCodecContext *decoders[2] = {0};
    for (unsigned i = 0; i < fmt->nb_streams; i++) {
        AVCodecParameters *p = fmt->streams[i]->codecpar;
        REQUIRE(p->codec_id == (i ? AV_CODEC_ID_AAC :
                                (t->gif ? AV_CODEC_ID_GIF : AV_CODEC_ID_H264)));
        const AVCodec *codec = avcodec_find_decoder(p->codec_id);
        REQUIRE(codec);
        AVCodecContext *ctx = decoders[i] = avcodec_alloc_context3(codec);
        REQUIRE(ctx && avcodec_parameters_to_context(ctx, p) == 0);
        ctx->pkt_timebase = fmt->streams[i]->time_base;
        ctx->thread_count = 1;
        REQUIRE(avcodec_open2(ctx, codec, NULL) == 0);
    }
    AVPacket *packet = av_packet_alloc();
    REQUIRE(packet);
    int rc;
    while ((rc = av_read_frame(fmt, packet)) == 0) {
        unsigned i = packet->stream_index;
        REQUIRE(i < fmt->nb_streams);
        decode(t, fmt->streams[i], decoders[i], packet);
        av_packet_unref(packet);
    }
    REQUIRE(rc == AVERROR_EOF);
    for (unsigned i = 0; i < fmt->nb_streams; i++) {
        decode(t, fmt->streams[i], decoders[i], NULL);
        avcodec_free_context(&decoders[i]);
    }
    REQUIRE(t->frames == t->fps - 1);
    printf("%s %dx%d %.3fs %d requested fps, %d decoded frames, skipped slot %d",
           t->gif ? "GIF" : "MP4", t->width, t->height, fmt->duration / (double)AV_TIME_BASE,
           t->fps, t->frames, SKIP);
    if (t->sound) {
        /* The decoder may append less than one AAC frame of padding. */
        REQUIRE(t->samples >= RATE && t->samples < RATE + 1024);
        printf(", stereo AAC %d Hz %d samples", RATE, t->samples);
        for (int ch = 0; ch < 2; ch++) {
            double amplitude = 2 * hypot(t->sine[ch], t->cosine[ch]) / t->samples;
            REQUIRE(amplitude > .16 && amplitude < .34);
            printf(", %d Hz %.4f", 1000 * (ch + 1), amplitude);
        }
    }
    putchar('\n');
    av_packet_free(&packet);
    avformat_close_input(&fmt);
}

/* A fresh process mirrors a recorder opening with a different host. Check
 * both capability discovery and the actual fallback bytes independently. */
static void constrained_host(const char *io, const char *missing, int mp4, int gif, int audio) {
    pid_t pid = fork();
    REQUIRE(pid >= 0);
    if (!pid) {
        kz_test_missing(io, missing);
        REQUIRE(!!video_encoder(0) == mp4);
        REQUIRE(!!video_encoder(1) == gif);
        REQUIRE(audio_encoder() == audio);
        REQUIRE(!!encoder_issue() == !(mp4 && gif));
        if (io && gif) {
            REQUIRE(strstr(encoder_issue(), "fd"));
            int fd = stage();
            REQUIRE(encode_begin(fd, 16, 16, 30, 0, 0, 8000) < 0);
            Trial t = {.fps=10, .gif=1, .width=WIDTH+1, .height=HEIGHT+1};
            write_clip(fd, &t);
            inspect(fd, &t);
            REQUIRE(close(fd) == 0);
        }
        REQUIRE(waitpid(-1, NULL, WNOHANG) < 0 && errno == ECHILD);
        _exit(0);
    }
    int status;
    REQUIRE(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0);
}

int main(void) {
    av_log_set_level(AV_LOG_ERROR);
    constrained_host("Input:\n  fd\nOutput:\n  pipe\n", NULL, 0, 0, 0);
    constrained_host("Input:\n  pipe\nOutput:\n  file\n", NULL, 0, 0, 0);
    constrained_host("Input:\n  fd\n  pipe\nOutput:\n  pipe\n", NULL, 0, 1, 0);
    constrained_host(NULL, "mp4", 0, 1, 0);
    constrained_host(NULL, "scale=out_color_matrix=bt709:out_range=tv", 0, 1, 0);
    constrained_host(NULL, "aac", 1, 1, 0);
    constrained_host(NULL, "gif", 1, 0, 1);
    puts("media: missing protocols, pipe-only GIF decode, missing MP4 muxer, filter, AAC and GIF OK");
    failure_cases();
    stalled_encoder();
    Trial trials[] = {
        {.fps=30, .sound=1, .width=WIDTH, .height=HEIGHT},
        {.fps=60, .width=WIDTH, .height=HEIGHT},
        {.fps=60, .sound=1, .width=WIDTH, .height=HEIGHT},
        {.fps=5, .gif=1, .width=WIDTH+1, .height=HEIGHT+1},
        {.fps=10, .gif=1, .width=WIDTH+1, .height=HEIGHT+1},
        {.fps=15, .gif=1, .width=WIDTH+1, .height=HEIGHT+1}
    };
    for (size_t i = 0; i < sizeof trials / sizeof *trials; i++) {
        int fd = stage();
        write_clip(fd, &trials[i]);
        inspect(fd, &trials[i]);
        REQUIRE(close(fd) == 0);
    }
    REQUIRE(waitpid(-1, NULL, WNOHANG) < 0 && errno == ECHILD);
    return 0;
}
