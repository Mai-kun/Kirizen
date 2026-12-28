/* A single worker supplies timestamped BGRX and stereo PCM to the system
 * FFmpeg CLI over one anonymous socket. No shell, destination name, device,
 * portal, display or configuration strings reach the encoder. The caller
 * owns publication and the regular, empty, writable stage descriptor. */
#define _GNU_SOURCE
#include "kz.h"
#include <errno.h>
#include <fcntl.h>
#include <glib.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#if defined(KZ_MEDIA_TEST) && defined(KZ_TEST_FFMPEG)
#define ENGINE KZ_TEST_FFMPEG
#else
#define ENGINE "/usr/bin/ffmpeg"
#endif

enum { RATE = 48000, H264 = 1, GIF = 2, AAC = 4 };
typedef struct { pid_t parent; struct rlimit size; } Limits;

/* GLib closes unrelated descriptors on exec. In this Linux child use only
 * system calls before exec. Refuse a missing parent or failed restrictions. */
static void restrict_child(void *data) {
    const Limits *limits = data;
    struct rlimit core = {0, 0};
    if (prctl(PR_SET_PDEATHSIG, SIGKILL) || getppid() != limits->parent ||
        prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) || setrlimit(RLIMIT_CORE, &core) ||
        setrlimit(RLIMIT_FSIZE, &limits->size)) _exit(125);
}

static int launch_encoder(char **args, int input, int output, rlim_t maximum, GPid *pid) {
    char *env[] = {"LC_ALL=C", "PATH=/usr/bin", NULL};
    Limits limits = {.parent = getpid()};
    if (getrlimit(RLIMIT_FSIZE, &limits.size)) return -1;
    limits.size.rlim_cur = limits.size.rlim_max = MIN(maximum, limits.size.rlim_cur);
    GSpawnFlags flags = G_SPAWN_DO_NOT_REAP_CHILD;
#ifndef KZ_MEDIA_TEST
    flags |= G_SPAWN_STDERR_TO_DEV_NULL;
#endif
    return g_spawn_async_with_fds("/", args, env, flags, restrict_child, &limits,
                                  pid, input, output, -1, NULL) ? 0 : -1;
}

/* Only poll for bounded startup discovery or after input closes. During
 * recording the kernel provides backpressure. No idle worker or watchdog. */
static int reap(GPid child, int seconds) {
    gint64 end = g_get_monotonic_time() + seconds * G_USEC_PER_SEC;
    int status;
    for (;;) {
        pid_t rc = waitpid(child, &status, WNOHANG);
        if (rc == child)
            return seconds && WIFEXITED(status) && WEXITSTATUS(status) == 0 ? 0 : -1;
        if (rc < 0 && errno != EINTR) return -1;
        if (g_get_monotonic_time() >= end) break;
        g_usleep(10000);
    }
    /* A child still owned and unreaped by this worker cannot have its PID
     * reused. Do not return an active writer to the publication path. */
    kill(child, SIGKILL);
    while (waitpid(child, NULL, 0) < 0 && errno == EINTR) {}
    return -1;
}

enum { LIST_LIMIT = 65536 };
#ifdef KZ_MEDIA_TEST
/* Child fixtures can simulate a constrained FFmpeg build without replacing
 * the executable or reading environment overrides. */
static const char *test_protocols, *test_missing;
void kz_test_missing(const char *io, const char *missing) {
    test_protocols = io;
    test_missing = missing;
}
#endif
static int listing(char *option, char *output) {
#ifdef KZ_MEDIA_TEST
    if (test_protocols) return g_strlcpy(output, test_protocols, LIST_LIMIT) < LIST_LIMIT;
#endif
    int fd = memfd_create("kirizen-capabilities", MFD_CLOEXEC);
    if (fd < 0) return 0;
    GPid child;
    char *args[] = {ENGINE, "-hide_banner", "-nostdin", option, NULL};
    ssize_t n = -1;
    if (!launch_encoder(args, -1, fd, LIST_LIMIT, &child) && !reap(child, 4))
        n = pread(fd, output, LIST_LIMIT, 0);
    close(fd);
    if (n <= 0 || n >= LIST_LIMIT) return 0;
    output[n] = 0;
    return 1;
}

enum { PIPE_IN = 1, PIPE_OUT = 2, FD_OUT = 4 };

static int protocols(char *output) {
    char *next = output, *line;
    int section = 0, flags = 0;
    while ((line = strsep(&next, "\n"))) {
        g_strstrip(line);
        if (!strcmp(line, "Input:")) section = 1;
        else if (!strcmp(line, "Output:")) section = 2;
        else if (section == 1 && !strcmp(line, "pipe")) flags |= PIPE_IN;
        else if (section == 2 && !strcmp(line, "pipe")) flags |= PIPE_OUT;
        else if (section == 2 && !strcmp(line, "fd")) flags |= FD_OUT;
    }
    return flags;
}

static int probe(int gif, int audio, int streaming);
static int available_protocols;

/* Probe each complete route once, before requesting a source. No desktop,
 * portal, audio device or file path is involved. Keep a working silent
 * format available when another filter, muxer or audio codec is absent. */
static int routes(int io) {
    if (!(io & PIPE_IN)) return 0;
    int flags = 0;
    if ((io & FD_OUT) && probe(0, 0, 0)) {
        flags |= H264;
        if (probe(0, 1, 0)) flags |= AAC;
    }
    if ((io & (FD_OUT | PIPE_OUT)) && probe(1, 0, !(io & FD_OUT))) flags |= GIF;
    return flags;
}

static int capabilities(void) {
    static gsize cached;
    if (g_once_init_enter(&cached)) {
        char output[LIST_LIMIT];
        available_protocols = listing("-protocols", output) ? protocols(output) : -1;
        int flags = available_protocols < 0 ? 0 : routes(available_protocols);
        g_once_init_leave(&cached, 8 | flags);
    }
    return (int)cached;
}

int audio_encoder(void) { return !!(capabilities() & AAC); }

const char *encoder_issue(void) {
    int flags = capabilities();
    if (available_protocols < 0)
        return T("Cannot run /usr/bin/ffmpeg -protocols. Install or repair your distribution's FFmpeg package.",
                 "Не удалось выполнить /usr/bin/ffmpeg -protocols. Установите или восстановите пакет FFmpeg дистрибутива.");
    if (!(available_protocols & PIPE_IN) || !(available_protocols & (PIPE_OUT | FD_OUT)))
        return T("Install FFmpeg with pipe input and fd or pipe output. Check /usr/bin/ffmpeg -protocols.",
                 "Установите FFmpeg с вводом pipe и выводом fd или pipe. Проверьте /usr/bin/ffmpeg -protocols.");
    if (!(available_protocols & FD_OUT))
        return flags & GIF ?
            T("GIF only. For MP4, upgrade /usr/bin/ffmpeg to a build listing fd under Output in -protocols.",
              "Доступен только GIF. Для MP4 обновите /usr/bin/ffmpeg до сборки с fd в разделе Output команды -protocols.") :
            T("MP4 requires fd output. The GIF test also failed. Upgrade /usr/bin/ffmpeg with fd, Matroska, scale and GIF support.",
              "Для MP4 нужен вывод fd. Проверка GIF также не удалась. Обновите /usr/bin/ffmpeg до сборки с fd, Matroska, scale и GIF.");
    if (!(flags & (H264 | GIF)))
        return T("MP4 and GIF test encodes failed. Check /usr/bin/ffmpeg for Matroska input, rawvideo, scale and MP4/libx264 or GIF output.",
                 "Не удалось создать тестовые MP4 и GIF. Проверьте поддержку Matroska, rawvideo, scale и вывода MP4/libx264 или GIF в /usr/bin/ffmpeg.");
    if (!(flags & H264))
        return T("MP4 test failed. Check FFmpeg for scale, libx264 and MP4 output.",
                 "Проверка MP4 не удалась. Проверьте поддержку scale, libx264 и вывода MP4 в FFmpeg.");
    if (!(flags & GIF))
        return T("GIF test failed. Check FFmpeg for RGB8 conversion and GIF encoding and output.",
                 "Проверка GIF не удалась. Проверьте преобразование RGB8, кодирование и вывод GIF в FFmpeg.");
    return NULL;
}

const char *video_encoder(int gif) {
    if (!(capabilities() & (gif ? GIF : H264))) return NULL;
    return gif ? "gif" : "libx264";
}

static struct {
    GPid child;
    int channel, fd, fps, sound, gif, failed;
    int64_t last, samples, bytes, limit;
} rec;

#ifdef KZ_MEDIA_TEST
/* Only the fixture can suspend its own encoder to exercise backpressure. */
int kz_test_suspend_encoder(void) {
    int status;
    return rec.child > 0 && !kill(rec.child, SIGSTOP) &&
           waitpid(rec.child, &status, WUNTRACED) == rec.child && WIFSTOPPED(status);
}
#endif

static int fail_encoding(void) {
    rec.failed = 1;
    return -1;
}

static int send_data(const void *src, size_t count) {
    const unsigned char *data = src;
    gint64 end = g_get_monotonic_time() + 4 * G_USEC_PER_SEC;
    while (count) {
        gint64 left = end - g_get_monotonic_time();
        if (left <= 0) return fail_encoding();
        ssize_t sent = send(rec.channel, data, count, MSG_NOSIGNAL | MSG_DONTWAIT);
        if (sent > 0) {
            data += sent;
            count -= (size_t)sent;
        } else if (sent < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            struct pollfd p = {.fd = rec.channel, .events = POLLOUT};
            int rc = poll(&p, 1, (int)((left + 999) / 1000));
            if (rc < 0 && errno == EINTR) continue;
            if (rc <= 0 || p.revents != POLLOUT) return fail_encoding();
        } else if (!sent || errno != EINTR) return fail_encoding();
    }
    return 0;
}

/* A small streaming subset of Matroska (RFC 9559). Cluster timestamps
 * retain skipped slots without manufacturing duplicate frames. One common
 * input also avoids interdependent blocking reads on separate audio/video
 * pipes. Only element headers are buffered, never a second raw frame. */
typedef struct { uint8_t data[512]; size_t used; } Header;

static void number(Header *h, uint64_t value, size_t width) {
    g_assert(width <= 8 && h->used + width <= sizeof h->data);
    while (width) h->data[h->used++] = (uint8_t)(value >> (8 * --width));
}

static size_t begin(Header *h, uint32_t id) {
    number(h, id, id > 0xffffff ? 4 : id > 0xffff ? 3 : id > 0xff ? 2 : 1);
    number(h, 0, 4);
    return h->used;
}

static void finish(Header *h, size_t start, size_t payload) {
    size_t size = h->used - start + payload;
    g_assert(size < 0x0fffffff);
    uint32_t encoded = GUINT32_TO_BE(0x10000000u | (uint32_t)size);
    memcpy(h->data + start - 4, &encoded, 4);
}

static void integer(Header *h, uint32_t id, uint64_t n, size_t width) {
    size_t start = begin(h, id);
    number(h, n, width);
    finish(h, start, 0);
}

static void string(Header *h, uint32_t id, const char *s) {
    size_t start = begin(h, id);
    while (*s) number(h, (unsigned char)*s++, 1);
    finish(h, start, 0);
}

static int header(int width, int height) {
    Header h = {0};
    size_t ebml = begin(&h, 0x1a45dfa3);
    integer(&h, 0x4286, 1, 1);
    integer(&h, 0x42f7, 1, 1);
    integer(&h, 0x42f2, 4, 1);
    integer(&h, 0x42f3, 8, 1);
    string(&h, 0x4282, "matroska");
    integer(&h, 0x4287, 4, 1);
    integer(&h, 0x4285, 2, 1);
    finish(&h, ebml, 0);
    number(&h, 0x18538067, 4); /* segment of unknown length */
    number(&h, 0x01ffffffffffffffULL, 8);
    size_t info = begin(&h, 0x1549a966);
    integer(&h, 0x2ad7b1, 1000, 2); /* timestamps in microseconds */
    string(&h, 0x4d80, "Kirizen");
    string(&h, 0x5741, "Kirizen");
    finish(&h, info, 0);
    size_t tracks = begin(&h, 0x1654ae6b);
    size_t track = begin(&h, 0xae);
    integer(&h, 0xd7, 1, 1);
    integer(&h, 0x73c5, 1, 1);
    integer(&h, 0x83, 1, 1);
    integer(&h, 0x23e383, (1000000000 + rec.fps / 2) / rec.fps, 4);
    string(&h, 0x86, "V_UNCOMPRESSED");
    size_t video = begin(&h, 0xe0);
    integer(&h, 0xb0, width, 2);
    integer(&h, 0xba, height, 2);
    integer(&h, 0x2eb524, 0x42475200, 4); /* BGR0, X is ignored */
    finish(&h, video, 0);
    finish(&h, track, 0);
    if (rec.sound) {
        track = begin(&h, 0xae);
        integer(&h, 0xd7, 2, 1);
        integer(&h, 0x73c5, 2, 1);
        integer(&h, 0x83, 2, 1);
        string(&h, 0x86, "A_PCM/INT/LIT");
        size_t audio = begin(&h, 0xe1);
        integer(&h, 0xb5, 0x473b8000, 4); /* 48000.0, IEEE binary32 */
        integer(&h, 0x9f, 2, 1);
        integer(&h, 0x6264, 16, 1);
        finish(&h, audio, 0);
        finish(&h, track, 0);
    }
    finish(&h, tracks, 0);
    return send_data(h.data, h.used);
}

static int packet(int track, int64_t pts, int rate, const void *data, size_t count) {
    Header h = {0};
    size_t cluster = begin(&h, 0x1f43b675);
    integer(&h, 0xe7, (pts * G_USEC_PER_SEC + rate / 2) / rate, 8);
    size_t block = begin(&h, 0xa3);
    number(&h, 0x80 | track, 1);
    number(&h, 0x80, 3); /* relative timestamp 0, keyframe, no lacing */
    finish(&h, block, count);
    finish(&h, cluster, count);
    if (send_data(h.data, h.used)) return -1;
    return send_data(data, count);
}

void encode_abort(void) {
    if (rec.child) {
        close(rec.channel);
        reap(rec.child, 0);
    }
    memset(&rec, 0, sizeof rec);
}

static int begin_stream(int fd, int width, int height, int fps, int gif, int audio,
                        int kbps, int streaming) {
    if (rec.child || width < 16 || height < 16) return -1;
    if (gif) {
        if (audio || width > 1280 || height > 720 ||
            (fps != 5 && fps != 10 && fps != 15)) return -1;
    } else if (width > 4096 || height > 2160 || ((width | height) & 1) ||
               (fps != 30 && fps != 60) || kbps < 500 || kbps > 50000) return -1;
    struct stat st;
    int flags = fcntl(fd, F_GETFL);
    if (flags < 0 || (flags & O_APPEND) || (flags & O_ACCMODE) == O_RDONLY ||
        fstat(fd, &st) || !S_ISREG(st.st_mode) || st.st_size || lseek(fd, 0, SEEK_SET) ||
        (streaming && !gif)) return -1;

    char timebase[16], bitrate[24], gop[16], delay[16];
    snprintf(timebase, sizeof timebase, "1/%d", fps);
    snprintf(bitrate, sizeof bitrate, "%dk", kbps);
    snprintf(gop, sizeof gop, "%d", fps * 2);
    snprintf(delay, sizeof delay, "%d", (100 + fps / 2) / fps);
    char *base[] = {
        ENGINE, "-nostdin", "-hide_banner", "-loglevel", "error", "-xerror",
        "-abort_on", "empty_output+empty_output_stream", "-filter_threads", "1",
        "-probesize", "32", "-analyzeduration", "1", "-threads", "1",
        "-protocol_whitelist", "pipe", "-f", "matroska", "-i", "pipe:0",
        "-map", "0:v:0", "-map_metadata", "-1", "-fps_mode", "passthrough",
        "-enc_time_base:v", timebase, "-threads:v", "2", "-c:v"
    };
    char *picture[] = {"gif", "-pix_fmt", "rgb8", "-final_delay", delay};
    char *video[] = {
        "libx264", "-pix_fmt", "yuv420p", "-preset", "veryfast", "-tune", "zerolatency",
        "-vf", "scale=out_color_matrix=bt709:out_range=tv", "-colorspace", "bt709",
        "-color_primaries", "bt709", "-color_trc", "bt709", "-bf", "0", "-g", gop,
        "-b:v", bitrate
    };
    char *sound[] = {"-map", "0:a:0", "-c:a", "aac", "-b:a", "160k", "-threads:a", "1"};
    char *end[] = {"-f", gif ? "gif" : "mp4", streaming ? "pipe:1" : "fd:", NULL};
    char *args[G_N_ELEMENTS(base) + MAX(G_N_ELEMENTS(picture), G_N_ELEMENTS(video)) +
               G_N_ELEMENTS(sound) + G_N_ELEMENTS(end)];
    memcpy(args, base, sizeof base);
    size_t n = G_N_ELEMENTS(base);
    memcpy(args + n, gif ? picture : video, gif ? sizeof picture : sizeof video);
    n += gif ? G_N_ELEMENTS(picture) : G_N_ELEMENTS(video);
    if (audio) {
        memcpy(args + n, sound, sizeof sound);
        n += G_N_ELEMENTS(sound);
    }
    memcpy(args + n, end, sizeof end);
#ifdef KZ_MEDIA_TEST
    if (test_missing)
        for (size_t i = 0; args[i]; i++)
            if (!strcmp(args[i], test_missing)) args[i] = "kirizen_missing_component";
#endif

    int sockets[2];
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, sockets)) return -1;
    rec.limit = gif ? 512LL << 20 : 32LL << 30;
    GPid pid;
    int rc = launch_encoder(args, sockets[1], fd, rec.limit, &pid);
    close(sockets[1]);
    if (rc) {
        close(sockets[0]);
        return -1;
    }
    rec.channel = sockets[0];
    rec.child = pid;
    rec.fd = fd;
    rec.fps = fps;
    rec.gif = gif;
    rec.sound = audio;
    rec.bytes = width * height * 4;
    rec.last = -1;
    rec.failed = 0;
    if (!header(width, height)) return 0;
    encode_abort();
    return -1;
}

int encode_begin(int fd, int width, int height, int fps, int gif, int audio, int kbps) {
    if (!video_encoder(gif) || (audio && !audio_encoder())) return -1;
    return begin_stream(fd, width, height, fps, gif, audio, kbps, !(available_protocols & FD_OUT));
}

int encode_video(const unsigned char *bgrx, int64_t slot) {
    if (!rec.child || rec.failed || !bgrx || slot <= rec.last ||
        slot >= (rec.gif ? 30 : 7200) * rec.fps) return fail_encoding();
    rec.last = slot;
    return packet(1, slot, rec.fps, bgrx, rec.bytes);
}

int encode_audio(const int16_t *stereo, int frames) {
    if (!rec.child || rec.failed || !rec.sound || !stereo || frames < 1 ||
        frames > RATE * 2 || rec.samples + frames > 7200 * RATE) return fail_encoding();
    int rc = packet(2, rec.samples, RATE, stereo, (size_t)frames * 4);
    rec.samples += frames;
    return rc;
}

int encode_finish(void) {
    if (!rec.child || rec.failed || rec.last < 0 ||
        (rec.sound && rec.samples != (rec.last + 1) * (RATE / rec.fps))) {
        encode_abort();
        return -1;
    }
    close(rec.channel);
    struct stat st;
    int ok = !reap(rec.child, 12) && !fstat(rec.fd, &st) && st.st_size > 0 &&
             st.st_size <= rec.limit;
    memset(&rec, 0, sizeof rec);
    return ok ? 0 : -1;
}

static int probe(int gif, int audio, int streaming) {
    int fd = memfd_create("kirizen-format-probe", MFD_CLOEXEC);
    if (fd < 0) return 0;
    const unsigned char pixels[16 * 16 * 4] = {0};
    const int16_t samples[2 * (RATE / 30)] = {0};
    int ok = !begin_stream(fd, 16, 16, gif ? 10 : 30, gif, audio, 8000, streaming);
    if (ok) {
        ok = !encode_video(pixels, 0) && (!audio || !encode_audio(samples, RATE / 30));
        if (!ok) encode_abort();
        else ok = !encode_finish();
    }
    close(fd);
    return ok;
}
