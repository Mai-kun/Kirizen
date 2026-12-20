/* A single portal-granted stream. Only the recorder worker calls the public
 * functions, serially. PipeWire callbacks run under the thread-loop lock,
 * never in RT mode. The pending slot owns its pixels, never a borrowed spa
 * buffer. A slow encoder loses older pending frames without growing a queue. */
#include "kz.h"
#include <errno.h>
#include <inttypes.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <pipewire/pipewire.h>
#include <spa/param/video/format-utils.h>
#include <spa/param/buffers.h>

/* Damage-driven desktops can be silent for long periods. After five seconds
 * without a usable image ask the granted stream for a new initial frame.
 * A live daemon alone cannot prove the screen producer is still working. */
enum Refresh { CURRENT, WAIT_PAUSE, REACTIVATE, WAIT_FRAME };
enum { QUIET_MS = 5000, GRACE_MS = 1000 };

static int64_t now_ms(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) return -1;
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static struct {
    struct pw_thread_loop *loop;
    struct pw_context *context;
    struct pw_core *core;
    struct pw_stream *stream;
    struct spa_hook core_hook, stream_hook;
    bool started, failed, paused, swap, alpha, core_attached;
    enum Refresh refresh;
    int64_t last_ms;
    bool has_frame;
    int dropped;
    Frame pending;
} cast;

static void lost(void) {
    cast.failed = true;
    pw_thread_loop_signal(cast.loop, false);
}

static void core_error(void *data, uint32_t id, int seq, int res, const char *message) {
    (void)data; (void)id; (void)seq; (void)res; (void)message;
    lost();
}

static void state_changed(void *data, enum pw_stream_state old,
                          enum pw_stream_state state, const char *error) {
    (void)data; (void)error;
    if (state == PW_STREAM_STATE_PAUSED && cast.refresh == WAIT_PAUSE) {
        cast.refresh = REACTIVATE;
        return;
    }
    if (state == PW_STREAM_STATE_ERROR || state == PW_STREAM_STATE_UNCONNECTED ||
        (old == PW_STREAM_STATE_STREAMING && state != PW_STREAM_STATE_STREAMING && !cast.paused))
        lost();
    else
        pw_thread_loop_signal(cast.loop, false);
}

static void format_changed(void *data, uint32_t id, const struct spa_pod *param) {
    (void)data;
    if (id != SPA_PARAM_Format || cast.failed)
        return;
    struct spa_video_info_raw raw = {0};
    uint32_t type, subtype;
    if (!param && (!cast.pending.w || cast.paused || cast.refresh != CURRENT))
        return;
    if (!param || spa_format_parse(param, &type, &subtype) < 0 ||
        type != SPA_MEDIA_TYPE_video || subtype != SPA_MEDIA_SUBTYPE_raw ||
        spa_format_video_raw_parse(param, &raw) < 0) {
        lost();
        return;
    }
    const uint32_t w = raw.size.width, h = raw.size.height;
    /* Reject known incompatible colorimetry and geometry. Unspecified
     * colorimetry is common on desktop streams and implies no HDR guarantee. */
    if (!w || !h || w > 16384 || h > 16384 || w * h > 16u * 1024 * 1024 ||
        (cast.pending.w && (cast.pending.w != (int)w || cast.pending.h != (int)h)) ||
        (raw.flags & SPA_VIDEO_FLAG_MODIFIER) || raw.views > 1 ||
        raw.interlace_mode != SPA_VIDEO_INTERLACE_MODE_PROGRESSIVE ||
        (raw.pixel_aspect_ratio.num && raw.pixel_aspect_ratio.num != raw.pixel_aspect_ratio.denom) ||
        raw.color_range == SPA_VIDEO_COLOR_RANGE_16_235 ||
        (raw.color_primaries && raw.color_primaries != SPA_VIDEO_COLOR_PRIMARIES_BT709) ||
        (raw.transfer_function && raw.transfer_function != SPA_VIDEO_TRANSFER_SRGB &&
         raw.transfer_function != SPA_VIDEO_TRANSFER_BT709 &&
         raw.transfer_function != SPA_VIDEO_TRANSFER_GAMMA22) ||
        (raw.format != SPA_VIDEO_FORMAT_BGRx && raw.format != SPA_VIDEO_FORMAT_BGRA &&
         raw.format != SPA_VIDEO_FORMAT_RGBx && raw.format != SPA_VIDEO_FORMAT_RGBA)) {
        lost();
        return;
    }
    cast.swap = raw.format == SPA_VIDEO_FORMAT_RGBx || raw.format == SPA_VIDEO_FORMAT_RGBA;
    cast.alpha = raw.format == SPA_VIDEO_FORMAT_BGRA || raw.format == SPA_VIDEO_FORMAT_RGBA;
    cast.pending.w = (int)w;
    cast.pending.h = (int)h;
    cast.pending.nm = 1;
    cast.pending.monitors[0] = (Box){0, 0, (int)w, (int)h};

    uint64_t storage[64];
    struct spa_pod_builder b = SPA_POD_BUILDER_INIT(storage, sizeof(storage));
    const struct spa_pod *buffers = spa_pod_builder_add_object(&b,
        SPA_TYPE_OBJECT_ParamBuffers, SPA_PARAM_Buffers,
        SPA_PARAM_BUFFERS_buffers, SPA_POD_CHOICE_RANGE_Int(3, 2, 4),
        SPA_PARAM_BUFFERS_blocks, SPA_POD_Int(1),
        SPA_PARAM_BUFFERS_dataType, SPA_POD_CHOICE_FLAGS_Int(
            (1 << SPA_DATA_MemFd) | (1 << SPA_DATA_MemPtr)));
    if (!buffers || pw_stream_update_params(cast.stream, &buffers, 1) < 0)
        lost();
}

static void dropped(void) {
    if (cast.dropped < INT_MAX)
        ++cast.dropped;
}

static void receive(const struct spa_buffer *buffer) {
    const int w = cast.pending.w, h = cast.pending.h;
    if (w <= 0 || h <= 0 || !buffer || buffer->n_datas != 1 || !buffer->datas ||
        (buffer->n_metas && !buffer->metas)) {
        lost();
        return;
    }
    const struct spa_data *plane = buffer->datas;
    const struct spa_chunk *chunk = plane->chunk;
    const struct spa_meta_header *header =
        spa_buffer_find_meta_data(buffer, SPA_META_Header, sizeof(*header));
    const struct spa_meta_region *crop =
        spa_buffer_find_meta_data(buffer, SPA_META_VideoCrop, sizeof(*crop));
    const struct spa_meta_videotransform *transform =
        spa_buffer_find_meta_data(buffer, SPA_META_VideoTransform, sizeof(*transform));
    if (!chunk || (plane->type != SPA_DATA_MemPtr && plane->type != SPA_DATA_MemFd) ||
        (crop && spa_meta_region_is_valid(crop) &&
         (crop->region.position.x || crop->region.position.y ||
          crop->region.size.width != (uint32_t)w || crop->region.size.height != (uint32_t)h)) ||
        (transform && transform->transform != SPA_META_TRANSFORMATION_None)) {
        lost();
        return;
    }
    if ((chunk->flags & SPA_CHUNK_FLAG_CORRUPTED) ||
        (header && (header->flags & SPA_META_HEADER_FLAG_CORRUPTED))) {
        dropped();
        return;
    }
    bool neutral = (chunk->flags & SPA_CHUNK_FLAG_EMPTY) ||
                   (header && (header->flags & SPA_META_HEADER_FLAG_GAP));
    if (!neutral && !chunk->size) {
        dropped();
        return;
    }
    /* Do not read through padding, wraparound or a partial final row. */
    size_t row = 4u * w;
    if (!neutral && (!plane->data || chunk->stride < 4 * w ||
        chunk->offset > plane->maxsize || chunk->size > plane->maxsize - chunk->offset ||
        (size_t)chunk->stride * (h - 1) + row > chunk->size)) {
        lost();
        return;
    }
    int64_t now = now_ms();
    if (now < 0 || (cast.has_frame && now - cast.last_ms >= QUIET_MS + GRACE_MS)) {
        lost();
        return;
    }
    cast.last_ms = now;
    cast.has_frame = true;
    cast.refresh = CURRENT;
    cast.pending.bytes = row * h;
    if (cast.pending.data)
        dropped();
    else if (!(cast.pending.data = malloc(row * h))) {
        lost();
        return;
    }
    if (neutral) {
        memset(cast.pending.data, 0, row * h);
        pw_thread_loop_signal(cast.loop, false);
        return;
    }
    const unsigned char *src = (const unsigned char *)plane->data + chunk->offset;
    for (int y = 0; y < h; ++y) {
        const unsigned char *s = src + (size_t)y * chunk->stride;
        unsigned char *d = cast.pending.data + y * row;
        if (!cast.swap && !cast.alpha) {
            memcpy(d, s, row);
            continue;
        }
        for (int x = 0; x < w; ++x, d += 4, s += 4) {
            /* An authorized monitor should be opaque. Never reveal hidden
             * color underneath a nonopaque compositor pixel. */
            if (cast.alpha && s[3] != 255) {
                memset(d, 0, 4);
                continue;
            }
            d[0] = s[cast.swap ? 2 : 0];
            d[1] = s[1];
            d[2] = s[cast.swap ? 0 : 2];
            d[3] = 0;
        }
    }
    pw_thread_loop_signal(cast.loop, false);
}

static void process(void *data) {
    (void)data;
    struct pw_buffer *buffer = pw_stream_dequeue_buffer(cast.stream);
    if (!buffer)
        return;
    if (!cast.failed && !cast.paused &&
        (cast.refresh == CURRENT || cast.refresh == WAIT_FRAME))
        receive(buffer->buffer);
    if (pw_stream_queue_buffer(cast.stream, buffer) < 0)
        lost();
}

static const struct pw_core_events core_events = {
    .version = PW_VERSION_CORE_EVENTS,
    .error = core_error,
};
static const struct pw_stream_events stream_events = {
    .version = PW_VERSION_STREAM_EVENTS,
    .state_changed = state_changed,
    .param_changed = format_changed,
    .process = process,
};

void pipe_stop(void) {
    if (!cast.loop)
        return;
    if (cast.started)
        pw_thread_loop_stop(cast.loop);
    if (cast.stream) {
        spa_hook_remove(&cast.stream_hook);
        pw_stream_destroy(cast.stream);
    }
    if (cast.core) {
        if (cast.core_attached)
            spa_hook_remove(&cast.core_hook);
        pw_core_disconnect(cast.core);
    }
    if (cast.context)
        pw_context_destroy(cast.context);
    pw_thread_loop_destroy(cast.loop);
    free(cast.pending.data);
    memset(&cast, 0, sizeof(cast));
    pw_deinit();
}

int pipe_start(int fd, uint32_t node, uint64_t serial) {
    if (fd < 0)
        return -1;
    if (cast.loop || !node || node == PW_ID_ANY) {
        close(fd);
        return -1;
    }
    pw_init(NULL, NULL);
    cast.loop = pw_thread_loop_new("kirizen-screen", NULL);
    if (!cast.loop) {
        close(fd);
        pw_deinit();
        return -1;
    }
    cast.context = pw_context_new(pw_thread_loop_get_loop(cast.loop), NULL, 0);
    if (!cast.context) {
        close(fd);
        goto failed;
    }
    /* connect_fd consumes the portal socket even on failure. Never open
     * the default remote or reconnect to a potentially recycled node ID. */
    cast.core = pw_context_connect_fd(cast.context, fd, NULL, 0);
    if (!cast.core)
        goto failed;
    if (pw_core_add_listener(cast.core, &cast.core_hook, &core_events, NULL) < 0)
        goto failed;
    cast.core_attached = true;
    struct pw_properties *p = pw_properties_new(PW_KEY_MEDIA_TYPE, "Video",
        PW_KEY_MEDIA_CATEGORY, "Capture", PW_KEY_MEDIA_ROLE, "Screen",
        "node.dont-fallback", "true", NULL);
    if (!p)
        goto failed;
    if (serial && pw_properties_setf(p, PW_KEY_TARGET_OBJECT, "%" PRIu64, serial) < 0) {
        pw_properties_free(p);
        goto failed;
    }
    cast.pending.topology = serial ? serial : node;
    cast.stream = pw_stream_new(cast.core, "Kirizen", p);
    if (!cast.stream)
        goto failed;
    pw_stream_add_listener(cast.stream, &cast.stream_hook, &stream_events, NULL);
    uint64_t storage[128];
    struct spa_pod_builder b = SPA_POD_BUILDER_INIT(storage, sizeof(storage));
    const struct spa_pod *format = spa_pod_builder_add_object(&b,
        SPA_TYPE_OBJECT_Format, SPA_PARAM_EnumFormat,
        SPA_FORMAT_mediaType, SPA_POD_Id(SPA_MEDIA_TYPE_video),
        SPA_FORMAT_mediaSubtype, SPA_POD_Id(SPA_MEDIA_SUBTYPE_raw),
        SPA_FORMAT_VIDEO_format, SPA_POD_CHOICE_ENUM_Id(5, SPA_VIDEO_FORMAT_BGRx,
            SPA_VIDEO_FORMAT_BGRx, SPA_VIDEO_FORMAT_RGBx, SPA_VIDEO_FORMAT_BGRA, SPA_VIDEO_FORMAT_RGBA),
        SPA_FORMAT_VIDEO_size, SPA_POD_CHOICE_RANGE_Rectangle(
            &SPA_RECTANGLE(1920, 1080), &SPA_RECTANGLE(1, 1), &SPA_RECTANGLE(16384, 16384)));
    if (!format || pw_stream_connect(cast.stream, PW_DIRECTION_INPUT, serial ? PW_ID_ANY : node,
            PW_STREAM_FLAG_AUTOCONNECT | PW_STREAM_FLAG_MAP_BUFFERS | PW_STREAM_FLAG_DONT_RECONNECT,
            &format, 1) < 0 || pw_thread_loop_start(cast.loop) < 0)
        goto failed;
    cast.started = true;
    return 0;
failed:
    pipe_stop();
    return -1;
}

int pipe_dropped(void) {
    if (!cast.started)
        return 0;
    pw_thread_loop_lock(cast.loop);
    int count = cast.dropped;
    pw_thread_loop_unlock(cast.loop);
    return count;
}

/* The worker drives this from its existing frame clock. No extra timers,
 * daemon reconnection or change to the authorized source. Only an actual
 * frame after the acknowledged pause can complete a refresh. */
static void check_freshness(int64_t now) {
    if (cast.failed || cast.paused || !cast.has_frame) return;
    int64_t age = now - cast.last_ms;
    if (age < 0 || age >= QUIET_MS + GRACE_MS) {
        lost();
    } else if (cast.refresh == CURRENT && age >= QUIET_MS) {
        cast.refresh = WAIT_PAUSE;
        if (pw_stream_set_active(cast.stream, false) < 0) lost();
    } else if (cast.refresh == REACTIVATE) {
        cast.refresh = WAIT_FRAME;
        if (pw_stream_flush(cast.stream, false) < 0 ||
            pw_stream_set_active(cast.stream, true) < 0) lost();
    }
}

/* Paused sessions age no frames. At stop, withhold publication if the
 * freshness request has not yet been answered or the grant was lost. */
int pipe_alive(void) {
    if (!cast.started) return 0;
    pw_thread_loop_lock(cast.loop);
    check_freshness(now_ms());
    int healthy = !cast.failed && (cast.paused || (cast.has_frame && cast.refresh == CURRENT));
    pw_thread_loop_unlock(cast.loop);
    return healthy;
}

/* Called after the initial frame. Wait for an acknowledged pause before
 * permitting resume. No pending slot or in-flight packet belongs to both
 * segments. The consumer must also discard its own last-frame cache. */
int pipe_pause(int paused) {
    if (!cast.started)
        return -1;
    pw_thread_loop_lock(cast.loop);
    if (paused && !cast.paused && (cast.refresh != CURRENT || !cast.has_frame))
        lost();
    if (!cast.failed && cast.paused != !!paused) {
        free(cast.pending.data);
        cast.pending.data = NULL;
        cast.has_frame = false;
        if (paused) {
            cast.paused = true;
            struct timespec until;
            int rc = pw_stream_set_active(cast.stream, false);
            if (!rc)
                rc = pw_thread_loop_get_time(cast.loop, &until, 1000000000);
            while (!rc && !cast.failed &&
                   pw_stream_get_state(cast.stream, NULL) != PW_STREAM_STATE_PAUSED)
                rc = pw_thread_loop_timed_wait_full(cast.loop, &until);
            if (rc || pw_stream_flush(cast.stream, false) < 0)
                lost();
        } else {
            if (pw_stream_set_active(cast.stream, true) < 0)
                lost();
            cast.paused = false;
        }
    }
    int result = cast.failed ? -1 : 0;
    pw_thread_loop_unlock(cast.loop);
    return result;
}

/* 0 transfers pixels, 1 means no new frame yet, -1 invalidates the session.
 * The owner checks portal_alive() independently of the media connection. */
int pipe_frame(Frame *out, int timeout_ms) {
    if (!out || !cast.started || timeout_ms < 0)
        return -1;
    struct timespec until;
    pw_thread_loop_lock(cast.loop);
    int rc = pw_thread_loop_get_time(cast.loop, &until, (int64_t)timeout_ms * 1000000);
    while (rc == 0 && !cast.failed && !cast.pending.data && timeout_ms)
        rc = pw_thread_loop_timed_wait_full(cast.loop, &until);
    int result = -1;
    check_freshness(now_ms());
    if (!cast.failed && !cast.paused && cast.has_frame &&
        (!rc || rc == -ETIMEDOUT || rc == ETIMEDOUT)) {
        result = 1;
        if (cast.pending.data) {
            *out = cast.pending;
            cast.pending.data = NULL;
            result = 0;
        }
    }
    pw_thread_loop_unlock(cast.loop);
    return result;
}
