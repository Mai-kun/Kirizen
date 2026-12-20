/* One recorder worker serializes all calls. The caller owns a new, empty
 * regular staging file through finish/abort and alone decides publication.
 * The muxer never looks up a pathname or opens an FFmpeg protocol. */
#ifndef _POSIX_C_SOURCE
#define _POSIX_C_SOURCE 200809L
#endif
#include "kz.h"
#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/opt.h>
#include <libswscale/swscale.h>

enum { RATE = 48000, MP4_SECONDS = 7200, GIF_SECONDS = 30, IO_BUFFER = 65536 };

typedef struct {
    AVStream *stream; /* borrowed from format */
    AVCodecContext *codec;
    AVFrame *frame;
    int packets;
} Track;

static struct {
    int fd, fps, gif, pending, failed, kbps;
    int64_t pos, size, limit, last_slot, audio_pts;
    AVIOContext *io;
    AVFormatContext *format;
    AVPacket *packet;
    struct SwsContext *convert;
    unsigned char tail[2 * 4096 * 4 + AV_INPUT_BUFFER_PADDING_SIZE];
    Track video, audio;
} rec;

int audio_encoder(void) {
    const AVCodec *a = avcodec_find_encoder_by_name("aac");
    return a && a->id == AV_CODEC_ID_AAC && (a->capabilities & AV_CODEC_CAP_SMALL_LAST_FRAME);
}

const char *video_encoder(int gif) {
    const AVCodec *codec = avcodec_find_encoder_by_name(gif ? "gif" : "libx264");
    return codec && av_guess_format(gif ? "gif" : "mp4", NULL, NULL) ? codec->name : NULL;
}

static int encode_error(void) {
    rec.failed = 1;
    return -1;
}

/* Preserve the caller's file offset. Size checks also apply to trailer writes. */
static int write_stage(void *opaque,
#if LIBAVFORMAT_VERSION_MAJOR >= 61
                       const
#endif
                       uint8_t *bytes, int len) {
    (void)opaque;
    if (len < 0 || len > rec.limit - rec.pos) return AVERROR(EFBIG);
    int done = 0;
    while (done < len) {
        ssize_t n = pwrite(rec.fd, bytes + done, len - done, rec.pos);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return AVERROR(n < 0 ? errno : EIO);
        done += (int)n;
        rec.pos += n;
    }
    if (rec.pos > rec.size) rec.size = rec.pos;
    return done;
}

static int64_t seek_stage(void *opaque, int64_t offset, int mode) {
    (void)opaque;
    mode &= ~AVSEEK_FORCE;
    if (mode == AVSEEK_SIZE) return rec.size;
    int64_t base;
    switch (mode) {
    case SEEK_SET: base = 0; break;
    case SEEK_CUR: base = rec.pos; break;
    case SEEK_END: base = rec.size; break;
    default: return AVERROR(EINVAL);
    }
    if (offset < -base || offset > rec.size - base) return AVERROR(EINVAL);
    rec.pos = base + offset;
    return rec.pos;
}

static void release_track(Track *t) {
    av_frame_free(&t->frame);
    avcodec_free_context(&t->codec);
}

void encode_abort(void) {
    release_track(&rec.video);
    release_track(&rec.audio);
    sws_freeContext(rec.convert);
    av_packet_free(&rec.packet);
    avformat_free_context(rec.format);
    if (rec.io) {
        av_freep(&rec.io->buffer);
        avio_context_free(&rec.io);
    }
    memset(&rec, 0, sizeof(rec));
}

static int start_track(Track *t, const char *name, int w, int h) {
    const AVCodec *encoder = name ? avcodec_find_encoder_by_name(name) : NULL;
    if (!encoder) return -1;
    t->stream = avformat_new_stream(rec.format, NULL);
    t->frame = av_frame_alloc();
    AVFrame *f = t->frame;
    AVCodecContext *c = t->codec = avcodec_alloc_context3(encoder);
    if (!c || !t->stream || !f) return -1;
    if (rec.format->oformat->flags & AVFMT_GLOBALHEADER)
        c->flags |= AV_CODEC_FLAG_GLOBAL_HEADER;
    if (t == &rec.video) {
        c->width = f->width = w;
        c->height = f->height = h;
        c->time_base = (AVRational){1, rec.fps};
        c->framerate = (AVRational){rec.fps, 1};
        c->thread_count = 2;
        if (rec.gif) {
            c->pix_fmt = AV_PIX_FMT_RGB8;
        } else {
            c->pix_fmt = AV_PIX_FMT_YUV420P;
            rec.convert = sws_getContext(w, h, AV_PIX_FMT_BGR0, w, h, c->pix_fmt,
                                         SWS_BILINEAR, NULL, NULL, NULL);
            const int *matrix = sws_getCoefficients(SWS_CS_ITU709);
            if (!rec.convert || sws_setColorspaceDetails(rec.convert, matrix, 1,
                    matrix, 0, 0, 1 << 16, 1 << 16) < 0) return -1;
            c->color_range = AVCOL_RANGE_MPEG;
            c->colorspace = AVCOL_SPC_BT709;
            c->color_primaries = AVCOL_PRI_BT709;
            c->color_trc = AVCOL_TRC_BT709;
            c->gop_size = 2 * rec.fps;
            c->max_b_frames = 0;
            c->bit_rate = (int64_t)rec.kbps * 1000;
            if (av_opt_set(c->priv_data, "preset", "veryfast", 0) < 0 ||
                av_opt_set(c->priv_data, "tune", "zerolatency", 0) < 0) return -1;
        }
        f->format = c->pix_fmt;
    } else {
        c->sample_rate = f->sample_rate = RATE;
        c->time_base = (AVRational){1, RATE};
        c->bit_rate = 160000;
        c->sample_fmt = AV_SAMPLE_FMT_FLTP;
        f->format = c->sample_fmt;
        av_channel_layout_default(&c->ch_layout, 2);
        av_channel_layout_default(&f->ch_layout, 2);
        if (!(encoder->capabilities & AV_CODEC_CAP_SMALL_LAST_FRAME)) return -1;
    }
    if (avcodec_open2(c, encoder, NULL) < 0 ||
        avcodec_parameters_from_context(t->stream->codecpar, c) < 0) return -1;
    if (t == &rec.audio) {
        if (c->frame_size < 1 || c->frame_size > RATE) return -1;
        f->nb_samples = c->frame_size;
    }
    t->stream->time_base = c->time_base;
    return av_frame_get_buffer(f, 0);
}

int encode_begin(int fd, int width, int height, int fps, int gif, int audio, int kbps) {
    if ((!gif && (kbps < 500 || kbps > 50000)) || (audio && !audio_encoder())) return -1;
    if (rec.format || width < 16 || height < 16) return -1;
    if (gif) {
        if (audio || width > 1280 || height > 720 ||
            (fps != 5 && fps != 10 && fps != 15)) return -1;
    } else if (width > 4096 || height > 2160 || ((width | height) & 1) ||
               (fps != 30 && fps != 60)) return -1;
    struct stat st;
    int flags = fcntl(fd, F_GETFL);
    if (flags < 0 || (flags & O_APPEND) || (flags & O_ACCMODE) == O_RDONLY ||
        fstat(fd, &st) || !S_ISREG(st.st_mode) || st.st_size != 0) return -1;
    rec.fd = fd;
    rec.failed = 0;
    rec.gif = gif;
    rec.fps = fps;
    rec.kbps = kbps;
    rec.limit = gif ? 512LL << 20 : 32LL << 30;
    rec.last_slot = -1;
    if (avformat_alloc_output_context2(&rec.format, NULL, gif ? "gif" : "mp4", NULL) < 0)
        goto failed;
    unsigned char *buf = av_malloc(IO_BUFFER);
    if (!buf) goto failed;
    rec.io = avio_alloc_context(buf, IO_BUFFER, 1, NULL, NULL, write_stage, seek_stage);
    if (!rec.io) {
        av_free(buf);
        goto failed;
    }
    rec.format->pb = rec.io;
    rec.format->flags |= AVFMT_FLAG_CUSTOM_IO;
    rec.format->max_interleave_delta = AV_TIME_BASE;
    rec.packet = av_packet_alloc();
    if (!rec.packet || start_track(&rec.video, video_encoder(gif), width, height) ||
        (audio && start_track(&rec.audio, "aac", 0, 0)) ||
        (gif && av_opt_set_int(rec.format->priv_data, "final_delay", (100 + fps / 2) / fps, 0) < 0) ||
        avformat_write_header(rec.format, NULL) < 0 || rec.io->error) goto failed;
    return 0;
failed:
    encode_abort();
    return -1;
}

/* Drain all available packets on every submission. The muxer may change the
 * stream time base in write_header (e.g. GIF centiseconds). Rescale absolute
 * PTS rather than summing rounded delays. */
static int send_frame(Track *t, AVFrame *frame) {
    if (avcodec_send_frame(t->codec, frame) < 0) return encode_error();
    for (;;) {
        AVPacket *p = rec.packet;
        int rc = avcodec_receive_packet(t->codec, p);
        if (rc == (frame ? AVERROR(EAGAIN) : AVERROR_EOF)) return 0;
        if (rc < 0) return encode_error();
        if (t == &rec.video && p->duration == 0) p->duration = 1;
        av_packet_rescale_ts(p, t->codec->time_base, t->stream->time_base);
        p->stream_index = t->stream->index;
        if (av_interleaved_write_frame(rec.format, p) < 0 || rec.io->error) return encode_error();
        ++t->packets;
    }
}

/* The input has exactly width*height*4 bytes. swscale may read beyond
 * the last scanline, so lend it all but two rows, then send the last
 * chroma-aligned slice with explicit tail padding. No full-size RGB copy. */
int encode_video(const unsigned char *bgrx, int64_t slot) {
    AVFrame *f = rec.video.frame;
    if (rec.failed || !f || !bgrx || slot <= rec.last_slot ||
        slot >= (rec.gif ? GIF_SECONDS : MP4_SECONDS) * rec.fps ||
        av_frame_make_writable(f) < 0) return encode_error();
    if (rec.gif) {
        /* FFmpeg's fixed 3:3:2 palette. No global palette analysis or history. */
        for (int y = 0; y < f->height; ++y) {
            uint8_t *row = f->data[0] + y * f->linesize[0];
            for (int x = 0; x < f->width; ++x, bgrx += 4)
                row[x] = (bgrx[2] & 0xe0) | ((bgrx[1] >> 3) & 0x1c) | (bgrx[0] >> 6);
        }
    } else {
        const uint8_t *src[4] = {bgrx};
        const int strides[4] = {4 * f->width};
        const int split = f->height - 2;
        int n = sws_scale(rec.convert, src, strides, 0, split, f->data, f->linesize);
        if (n < 0 || n > f->height) return encode_error();
        memcpy(rec.tail, bgrx + split * strides[0], 2 * strides[0]);
        src[0] = rec.tail;
        if (sws_scale(rec.convert, src, strides, split, 2, f->data, f->linesize)
            != f->height - n) return encode_error();
    }
    f->pts = rec.last_slot = slot;
    return send_frame(&rec.video, f);
}

/* Accumulate at most one AAC frame. The active clock is the number of input
 * stereo frames accepted, including any timed silence supplied by the mixer. */
static int send_audio(void) {
    AVFrame *f = rec.audio.frame;
    f->pts = rec.audio_pts;
    f->nb_samples = rec.pending;
    rec.audio_pts += rec.pending;
    rec.pending = 0;
    return send_frame(&rec.audio, f);
}

int encode_audio(const int16_t *stereo, int frames) {
    if (rec.failed || !rec.audio.codec || !stereo || frames < 1 || frames > RATE * 2 ||
        rec.audio_pts + rec.pending + frames > MP4_SECONDS * RATE) return encode_error();
    AVFrame *f = rec.audio.frame;
    while (frames) {
        if (!rec.pending && av_frame_make_writable(f) < 0) return encode_error();
        int take = rec.audio.codec->frame_size - rec.pending;
        if (take > frames) take = frames;
        for (int i = 0; i < take; ++i) {
            ((float *)f->data[0])[rec.pending + i] = *stereo++ / 32768.0f;
            ((float *)f->data[1])[rec.pending + i] = *stereo++ / 32768.0f;
        }
        rec.pending += take;
        frames -= take;
        if (rec.pending == rec.audio.codec->frame_size && send_audio()) return -1;
    }
    return 0;
}

int encode_finish(void) {
    int ok = !rec.failed && rec.format && rec.last_slot >= 0 &&
        (!rec.audio.codec || ((!rec.pending || !send_audio()) &&
         !send_frame(&rec.audio, NULL) && rec.audio_pts && rec.audio.packets)) &&
        !send_frame(&rec.video, NULL) && rec.video.packets &&
        av_write_trailer(rec.format) >= 0;
    if (ok) {
        avio_flush(rec.io);
        ok = !rec.io->error && rec.size > 0;
    }
    encode_abort();
    return ok ? 0 : -1;
}
