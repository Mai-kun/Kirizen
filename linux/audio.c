/* One recorder thread owns the Pulse mainloop, all streams and their callbacks.
 * The UI finishes discovery before handing that thread explicit source names.
 * Nothing runs between sessions, including during pause. */
#include "kz.h"
#include <pulse/pulseaudio.h>
#include <pulse/rtclock.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { RATE = 48000, CAPACITY = 2 * RATE, CHANNELS = 2, WAIT_US = 2000000 };
static const pa_sample_spec spec = { PA_SAMPLE_S16LE, RATE, CHANNELS };

typedef struct {
    pa_stream *stream;
    char name[512];
    int gain, uncorked;
    uint32_t index;
    int16_t (*ring)[CHANNELS];
    int64_t end;
} Input;

typedef struct {
    pa_mainloop *loop;
    pa_context *context;
    Input inputs[2]; /* monitor, microphone */
    int failed, levels;
    const int *stop;
    pa_usec_t epoch;
    int64_t cursor;
} Audio;

static Audio audio;

static void expire(pa_mainloop_api *api, pa_time_event *event,
                   const struct timeval *time, void *data) {
    (void)api; (void)event; (void)time;
    ((Audio *)data)->failed = 1;
}

/* Bound the blocking iteration itself. Pulse uses the monotonic clock for
 * rttime events. Never leave a deadline callback referencing expired state. */
/* The recorder owns the job until worker completion. Read the UI's
 * atomic stop flag during setup only, including after blocking dispatch. */
static int cancelled(void) {
    return audio.stop && __atomic_load_n(audio.stop, __ATOMIC_ACQUIRE);
}
static int dispatch(pa_usec_t deadline) {
    if (cancelled() || audio.failed || pa_rtclock_now() >= deadline) return -1;
    pa_time_event *timer = pa_context_rttime_new(audio.context, deadline, expire, &audio);
    if (!timer) return -1;
    int rc = pa_mainloop_iterate(audio.loop, 1, NULL);
    pa_mainloop_get_api(audio.loop)->time_free(timer);
    return rc < 0 || cancelled() || audio.failed ||
           !PA_CONTEXT_IS_GOOD(pa_context_get_state(audio.context)) ? -1 : 0;
}

void audio_stop(void) {
    for (int i = 0; i < 2; i++) {
        Input *in = &audio.inputs[i];
        if (in->stream) {
            pa_stream_disconnect(in->stream);
            pa_stream_unref(in->stream);
        }
        free(in->ring);
    }
    if (audio.context) {
        pa_context_disconnect(audio.context);
        pa_context_unref(audio.context);
    }
    if (audio.loop) pa_mainloop_free(audio.loop);
    memset(&audio, 0, sizeof audio);
}

/* Local socket only. Do not autospawn a daemon or follow a TCP server list.
 * This includes a pipewire-pulse service with the normal Pulse socket. */
static int connect_local(pa_usec_t deadline) {
    char address[1024];
    const char *path = getenv("PULSE_SERVER");
    const char *suffix = "";
    if (!path || !*path) {
        path = getenv("XDG_RUNTIME_DIR");
        suffix = "/pulse/native";
    } else if (!strncmp(path, "unix:", 5)) {
        path += 5;
    }
    if (!path || path[0] != '/' || strpbrk(path, " \n\t\r;")) return -1;
    int len = snprintf(address, sizeof address, "unix:%s%s", path, suffix);
    if (len < 0 || (size_t)len >= sizeof address) return -1;
    audio.loop = pa_mainloop_new();
    if (!audio.loop) return -1;
    audio.context = pa_context_new(pa_mainloop_get_api(audio.loop), "Kirizen");
    if (!audio.context ||
        pa_context_connect(audio.context, address, PA_CONTEXT_NOAUTOSPAWN, NULL) < 0)
        return -1;
    while (pa_context_get_state(audio.context) != PA_CONTEXT_READY)
        if (dispatch(deadline)) return -1;
    return pa_context_is_local(audio.context) == 1 ? 0 : -1;
}

typedef struct {
    Device *out;
    int count, limit;
} Query;

static void source(pa_context *context, const pa_source_info *info, int eol, void *data) {
    (void)context;
    Query *q = data;
    if (eol < 0) audio.failed = 1;
    if (eol || !info || !info->name || info->name[0] == '@' || !*info->name ||
        strlen(info->name) >= sizeof audio.inputs[0].name) return;
    int monitor = info->monitor_of_sink != PA_INVALID_INDEX;
    if (q->out) {
        if (q->count == q->limit) return;
        Device *device = &q->out[q->count++];
        const char *label = info->description;
        if (!label || !*label || strlen(label) >= sizeof device->label) label = info->name;
        strcpy(device->id, info->name);
        strcpy(device->label, label);
        device->monitor = monitor;
    } else {
        Input *in = &audio.inputs[monitor ? 0 : 1];
        if (!strcmp(in->name, info->name)) in->index = info->index;
    }
}

static int discover(Query *query, pa_usec_t deadline) {
    if (connect_local(deadline)) return -1;
    pa_operation *op = pa_context_get_source_info_list(audio.context, source, query);
    if (!op) return -1;
    while (pa_operation_get_state(op) == PA_OPERATION_RUNNING) {
        if (dispatch(deadline)) {
            pa_operation_cancel(op);
            pa_operation_unref(op);
            return -1;
        }
    }
    int ok = !audio.failed && pa_operation_get_state(op) == PA_OPERATION_DONE;
    pa_operation_unref(op);
    return ok ? 0 : -1;
}

int audio_list(Device *devices, int limit) {
    if (audio.loop || !devices || limit <= 0) return -1;
    Query query = { devices, 0, limit };
    int rc = discover(&query, pa_rtclock_now() + WAIT_US);
    audio_stop();
    return rc ? -1 : query.count;
}

static void invalidated(pa_stream *stream, void *data) {
    (void)stream; (void)data;
    audio.failed = 1;
}

static int pinned(const Input *in) {
    if (pa_stream_get_state(in->stream) != PA_STREAM_READY) return 0;
    const char *name = pa_stream_get_device_name(in->stream);
    const pa_channel_map *map = pa_stream_get_channel_map(in->stream);
    pa_channel_map stereo;
    return name && !strcmp(in->name, name) &&
           pa_stream_get_device_index(in->stream) == in->index &&
           map && pa_channel_map_equal(map, pa_channel_map_init_stereo(&stereo)) &&
           pa_sample_spec_equal(&spec, pa_stream_get_sample_spec(in->stream));
}

static void started(pa_stream *stream, int success, void *data) {
    (void)stream;
    if (!success) audio.failed = 1;
    ((Input *)data)->uncorked = success;
}

static int setup(int i) {
    Input *in = &audio.inputs[i];
    if (!*in->name) return 0;
    if (in->index == PA_INVALID_INDEX) return -1;
    in->ring = calloc(CAPACITY, sizeof *in->ring);
    if (!in->ring) return -1;
    /* No FIX_* flags. The local server must deliver exactly 48 kHz signed
     * stereo, performing its own channel conversion and resampling. */
    pa_channel_map channels;
    pa_channel_map_init_stereo(&channels);
    in->stream = pa_stream_new(audio.context, i ? "Microphone" : "Monitor", &spec, &channels);
    if (!in->stream) return -1;
    pa_stream_set_moved_callback(in->stream, invalidated, NULL);
    pa_stream_set_overflow_callback(in->stream, invalidated, NULL);
    pa_buffer_attr attr = {
        .maxlength = CAPACITY * sizeof *in->ring,
        .tlength = UINT32_MAX, .prebuf = UINT32_MAX, .minreq = UINT32_MAX,
        .fragsize = RATE / 100 * sizeof *in->ring
    };
    return pa_stream_connect_record(in->stream, in->name, &attr,
        PA_STREAM_START_CORKED | PA_STREAM_DONT_MOVE | PA_STREAM_AUTO_TIMING_UPDATE |
        PA_STREAM_INTERPOLATE_TIMING | PA_STREAM_ADJUST_LATENCY);
}

int audio_start(const char *system_id, int system_gain, const char *mic_id, int mic_gain, const int *stop) {
    if (audio.loop || (!system_id && !mic_id)) return -1;
    audio.stop = stop;
    if (cancelled()) goto fail;
    const char *ids[2] = { system_id, mic_id };
    int gains[2] = { system_gain, mic_gain };
    pa_usec_t deadline = pa_rtclock_now() + WAIT_US;
    Query query = {0};
    for (int i = 0; i < 2; i++) {
        if (!ids[i]) continue;
        Input *in = &audio.inputs[i];
        if (!*ids[i] || strlen(ids[i]) >= sizeof in->name ||
            gains[i] < 0 || gains[i] > 200) goto fail;
        strcpy(in->name, ids[i]);
        in->index = PA_INVALID_INDEX;
        in->gain = gains[i];
    }
    if (discover(&query, deadline) || setup(0) || setup(1)) goto fail;
    /* Verify every requested role, index and exact name while still corked. */
    for (int i = 0; i < 2; i++) {
        Input *in = &audio.inputs[i];
        if (!in->stream) continue;
        while (pa_stream_get_state(in->stream) == PA_STREAM_CREATING)
            if (dispatch(deadline)) goto fail;
        if (!pinned(in)) goto fail;
    }
    for (int i = 0; i < 2; i++) {
        Input *in = &audio.inputs[i];
        if (!in->stream) continue;
        if (cancelled()) goto fail;
        pa_operation *op = pa_stream_cork(in->stream, 0, started, in);
        if (!op) goto fail;
        pa_operation_unref(op);
    }
    for (int i = 0; i < 2; i++) {
        Input *in = &audio.inputs[i];
        while (in->stream && !in->uncorked)
            if (dispatch(deadline)) goto fail;
    }
    /* Dispatching the second uncork can also deliver loss of the first
     * stream. Do not mark the session active after a partial startup. */
    for (int i = 0; i < 2; i++)
        if (audio.inputs[i].stream && !pinned(&audio.inputs[i])) goto fail;
    if (cancelled()) goto fail;
    audio.stop = NULL;
    audio.epoch = pa_rtclock_now();
    return 0;
fail:
    audio_stop();
    return -1;
}

/* The next unread sample lives at now minus measured server latency. Before
 * the first timing update, the readable byte count estimates queued age. */
static int64_t first_slot(Input *in, size_t frames) {
    pa_usec_t delay;
    int ahead = 0;
    int64_t elapsed = (int64_t)pa_rtclock_now() - (int64_t)audio.epoch;
    if (pa_stream_get_latency(in->stream, &delay, &ahead) == 0 && delay < WAIT_US)
        return (elapsed + (ahead ? (int64_t)delay : -(int64_t)delay)) * RATE / 1000000;
    return elapsed * RATE / 1000000 - (int64_t)frames;
}

static int enqueue(Input *in, const void *pcm, int frames, int64_t slot) {
    if (!pcm || frames <= 0 || frames > CAPACITY || in->end < audio.cursor ||
        slot < in->end - RATE / 2 || slot > in->end + RATE / 2) return -1;
    int64_t error = slot - in->end;
    /* Align the first acquired packet. Subsequently tolerate delivery jitter,
     * correcting slower clock skew at most one sample per fragment. */
    int correction = !in->end ? (int)error :
        (error > RATE / 50) - (error < -RATE / 50);
    int skip = correction < 0 ? -correction : 0;
    if (skip >= frames) return 0;
    if (in->end + frames + correction - audio.cursor > CAPACITY) return -1;
    if (correction > 0) {
        for (int j = 0; j < correction; ++j) {
            int16_t *dst = in->ring[in->end % CAPACITY];
            if (j == 0 && in->end) memcpy(dst, pcm, sizeof *in->ring);
            else memset(dst, 0, sizeof *in->ring);
            in->end++;
        }
    }
    const unsigned char *src = pcm;
    for (int j = skip; j < frames; j++, in->end++)
        memcpy(in->ring[in->end % CAPACITY], src + j * sizeof *in->ring, sizeof *in->ring);
    return 0;
}

static int receive(Input *in, int64_t until) {
    if (!pinned(in)) return -1;
    while (in->end < until) {
        size_t ready = pa_stream_readable_size(in->stream);
        if (!ready) return 0;
        if (ready > CAPACITY * sizeof *in->ring || ready % sizeof *in->ring) return -1;
        const void *pcm;
        size_t bytes;
        if (pa_stream_peek(in->stream, &pcm, &bytes) < 0 || !bytes || bytes > ready ||
            bytes % sizeof *in->ring) return -1;
        /* NULL and nonzero length is a hole. Actual zero-valued PCM is valid. */
        int rc = enqueue(in, pcm, (int)(bytes / sizeof *in->ring),
                         first_slot(in, ready / sizeof *in->ring));
        if (pa_stream_drop(in->stream) < 0 || rc) return -1;
    }
    return 1;
}

static int mix(int16_t *out, int frames) {
    audio.levels = 0;
    /* Neither channel of either source may be consumed until every requested
     * source has a complete block. Never substitute stale ring contents. */
    if (audio.failed) return -1;
    for (int i = 0; i < 2; i++) {
        Input *in = &audio.inputs[i];
        if (in->ring && in->end - audio.cursor < frames) return -1;
    }
    for (int f = 0; f < frames; f++, audio.cursor++) {
        for (int ch = 0; ch < CHANNELS; ch++) {
            int sum = 0;
            for (int i = 0; i < 2; i++) {
                Input *in = &audio.inputs[i];
                if (!in->ring) continue;
                int sample = in->ring[audio.cursor % CAPACITY][ch] * in->gain / 100;
                if (abs(sample) >= 32) audio.levels |= 1 << i;
                sum += sample;
            }
            if (abs(sum) >= 32) audio.levels |= 4;
            *out++ = sum < INT16_MIN ? INT16_MIN : sum > INT16_MAX ? INT16_MAX : sum;
        }
    }
    return 0;
}

int audio_levels(void) {
    return audio.levels;
}

int audio_pull(int16_t *stereo, int frames) {
    if (!audio.loop || !stereo || frames < 1 || frames > RATE / 10) return -1;
    pa_usec_t deadline = pa_rtclock_now() + WAIT_US;
    /* Deliver pending stream errors even if both rings are still full. */
    if (pa_mainloop_iterate(audio.loop, 0, NULL) < 0) return -1;
    for (;;) {
        if (audio.failed || pa_context_get_state(audio.context) != PA_CONTEXT_READY ||
            pa_rtclock_now() >= deadline) return -1;
        int ready = 1;
        for (int i = 0; i < 2; i++) {
            Input *in = &audio.inputs[i];
            if (!in->stream) continue;
            int rc = receive(in, audio.cursor + frames);
            if (rc < 0) return -1;
            ready &= rc;
        }
        if (ready) break;
        if (dispatch(deadline)) return -1;
    }
    return mix(stereo, frames);
}

#ifdef KZ_AUDIO_TEST
#include <assert.h>
/* Synthetic only. No sound server connection, playback or input stream. */
int main(void) {
    int16_t sys[] = {0,0, 1,-2, 20000,-20000, 20000,-20000};
    int16_t mic[] = {0,0, 0,0, -10000,10000, 10000,-10000};
    int16_t out[4];
    Input *s = &audio.inputs[0], *m = &audio.inputs[1];
    s->ring = calloc(CAPACITY, sizeof *s->ring);
    m->ring = calloc(CAPACITY, sizeof *m->ring);
    assert(s->ring && m->ring);
    s->gain = 100;
    m->gain = 200;
    assert(enqueue(s, NULL, 4, 0) < 0);
    assert(!enqueue(s, sys, 4, 0) && !enqueue(m, mic, 4, 0));
    assert(!mix(out, 2));
    assert(!audio_levels() && !out[0] && !out[1] && out[2] == 1 && out[3] == -2);
    assert(!mix(out, 1));
    assert(audio_levels() == 3 && !out[0] && !out[1]);
    assert(!mix(out, 1));
    assert(audio_levels() == 7 && out[0] == INT16_MAX && out[1] == INT16_MIN);
    assert(enqueue(m, mic, 4, RATE) < 0);
    assert(enqueue(m, mic, 4, INT64_MIN) < 0);
    assert(enqueue(s, sys, CAPACITY + 1, 0) < 0);
    assert(!enqueue(s, sys, 1, 4));
    assert(mix(out, 1) < 0 && audio.cursor == 4 && out[0] == INT16_MAX);
    assert(!enqueue(m, mic, 1, 4));
    invalidated(NULL, NULL);
    assert(mix(out, 1) < 0 && audio.cursor == 4 && out[0] == INT16_MAX);
    audio.failed = 0;
    assert(!mix(out, 1) && !out[0] && !out[1] && !audio_levels());
    s->end = CAPACITY + audio.cursor;
    assert(enqueue(s, sys, 1, s->end) < 0);
    s->end = m->end = audio.cursor = 0;
    assert(!enqueue(s, sys, 4, 1) && s->end == 5);
    assert(!enqueue(m, mic, 4, -1) && m->end == 3);
    assert(!s->ring[0][0] && s->ring[2][0] == 1 && m->ring[1][0] == -10000);
    s->end = audio.cursor = CAPACITY - 1;
    assert(!enqueue(s, sys, 4, CAPACITY - 1) && s->ring[0][0] == 1);
    Query query = {0};
    strcpy(m->name, "test.mic");
    m->index = PA_INVALID_INDEX;
    pa_source_info info = { .name = "test.mic", .index = 42, .monitor_of_sink = 5 };
    source(NULL, &info, 0, &query);
    assert(m->index == PA_INVALID_INDEX);
    info.monitor_of_sink = PA_INVALID_INDEX;
    source(NULL, &info, 0, &query);
    assert(m->index == 42);
    audio_stop();
    assert(!audio_levels() && !audio.cursor && audio_pull(out, 1) < 0);
    int stopped = 1;
    assert(audio_start("test.monitor", 100, NULL, 0, &stopped) < 0);
    assert(audio_start(NULL, 100, "", 100, NULL) < 0);
    assert(audio_start("test.monitor", 201, NULL, 0, NULL) < 0);
    assert(!audio.loop && !audio.context && !s->ring && !m->ring);
    audio_stop();
    return 0;
}
#endif
