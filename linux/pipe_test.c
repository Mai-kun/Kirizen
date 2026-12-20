/* Injectable PipeWire lifecycle checks. Use the real serialized frame slot,
 * substitute only stream activation and flush. Never open a remote. */
#include <assert.h>
#include <stdio.h>
#include <pipewire/pipewire.h>

static int starts, stops, flushes, inject_failure;
static int active(bool on) {
    if (on) starts++;
    else stops++;
    return inject_failure ? -1 : 0;
}
#define pw_stream_set_active(s, on) active(on)
#define pw_stream_flush(s, drain) (++flushes, 0)
#define pw_stream_get_state(s, err) PW_STREAM_STATE_PAUSED
#include "pipe.c"

static void reset(void) {
    pipe_stop();
    pw_init(NULL, NULL);
    cast.loop = pw_thread_loop_new("fixture", NULL);
    assert(cast.loop && !pw_thread_loop_start(cast.loop));
    cast.started = true;
    cast.pending.w = 2;
    cast.pending.h = 1;
    starts = stops = flushes = inject_failure = 0;
}

static void push(int flags) {
    unsigned char data[8] = {10, 20, 30, 255, 40, 50, 60, 255};
    struct spa_chunk chunk = {.stride=8, .size=8, .flags=flags};
    struct spa_data plane = {.type=SPA_DATA_MemPtr, .data=data, .maxsize=8, .chunk=&chunk};
    struct spa_buffer b = {.n_datas=1, .datas=&plane};
    pw_thread_loop_lock(cast.loop);
    receive(&b);
    pw_thread_loop_unlock(cast.loop);
}

static void read_pixels(void) {
    Frame out = {0};
    assert(!pipe_frame(&out, 0));
    assert(out.w == 2 && out.h == 1 && out.bytes == 8);
    assert(out.data[0] == 10 && out.data[6] == 60);
    free(out.data);
}

int main(void) {
    Frame out = {0};
    reset();
    assert(!pipe_alive() && pipe_frame(&out, 0) < 0);
    push(0);
    push(0);
    assert(pipe_dropped() == 1);
    read_pixels();
    assert(pipe_alive() && pipe_frame(&out, 0) == 1);
    push(SPA_CHUNK_FLAG_CORRUPTED);
    assert(pipe_dropped() == 2 && pipe_frame(&out, 0) == 1);

    /* A healthy but static source can deliver identical fresh pixels. */
    cast.last_ms -= QUIET_MS;
    assert(pipe_frame(&out, 0) == 1 && stops == 1 && !pipe_alive());
    state_changed(NULL, PW_STREAM_STATE_STREAMING, PW_STREAM_STATE_PAUSED, NULL);
    assert(pipe_frame(&out, 0) == 1 && starts == 1 && flushes == 1);
    push(0);
    read_pixels();
    assert(pipe_alive());
    assert(!pipe_pause(1) && pipe_alive() && pipe_frame(&out, 0) < 0);
    assert(!pipe_pause(0) && !pipe_alive() && pipe_frame(&out, 0) < 0);
    push(0);
    read_pixels();

    /* No acknowledgement and no replacement may extend reuse past grace. */
    cast.last_ms -= QUIET_MS;
    assert(pipe_frame(&out, 0) == 1);
    cast.last_ms -= GRACE_MS;
    assert(pipe_frame(&out, 0) < 0 && !pipe_alive());
    reset();
    push(0);
    read_pixels();
    cast.last_ms -= QUIET_MS;
    assert(pipe_frame(&out, 0) == 1);
    state_changed(NULL, PW_STREAM_STATE_STREAMING, PW_STREAM_STATE_PAUSED, NULL);
    assert(pipe_frame(&out, 0) == 1 && starts == 1);
    cast.last_ms -= GRACE_MS;
    push(0); /* late frame after an acknowledged restart */
    assert(pipe_frame(&out, 0) < 0 && !pipe_alive());
    reset();
    push(0);
    read_pixels();
    cast.last_ms -= QUIET_MS;
    inject_failure = 1;
    assert(pipe_frame(&out, 0) < 0 && !pipe_alive());
    reset();
    push(0);
    pw_thread_loop_lock(cast.loop);
    state_changed(NULL, PW_STREAM_STATE_STREAMING, PW_STREAM_STATE_UNCONNECTED, NULL);
    pw_thread_loop_unlock(cast.loop);
    assert(pipe_frame(&out, 0) < 0 && !pipe_alive() && !out.data);
    reset();
    push(0);
    read_pixels();
    assert(!pipe_pause(1));
    pw_thread_loop_lock(cast.loop);
    core_error(NULL, 0, 0, -EPIPE, NULL);
    pw_thread_loop_unlock(cast.loop);
    assert(!pipe_alive() && pipe_pause(0) < 0);
    pipe_stop();
    pipe_stop();
    assert(!pipe_alive());
    puts("PipeWire injected static refresh, stale timeout, revoke, pause and failure OK");
    return 0;
}
