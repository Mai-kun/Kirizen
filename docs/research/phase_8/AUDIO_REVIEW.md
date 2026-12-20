# Phase 8 audio review

**Execution-unverified.** This independent static review covers the initial Phase 8 working changes to [WASAPI capture](../../../src/record/audio.rs), [acquisition and publication](../../../src/record/engine.rs), [test playback](../../../src/record/loop_fixture.rs), [MP4 output](../../../src/record/mp4.rs) and [the decoder](../../../tests/video7.rs). The [milestone report](../PHASE_8_REPORT.md) tracks integrated changes and execution evidence. No device or recording was opened for this review.

The owner's missing audio remains unexplained. [Phase 7](../PHASE_7_REPORT.md) demonstrated generated PCM through the MP4 writer. That path bypassed device selection, WASAPI transfer, clock alignment and the production mixer. It cannot establish that the owner received packets, heard either selected source or encountered a particular driver defect.

## What can produce silence

- The previous queue could discard a whole stream if the device repeatedly supplied a zero timestamp without the error flag. Relative to a positive QPC epoch, each packet could end before frame zero. The revised `packet_time` treats zero and flagged timestamps as unavailable. The new fallback also handles repeated stamps. This is a plausible failure mechanism. No device trace confirms it occurred.
- A named endpoint can be active and yield no packets, silent packets, or samples below the gain-adjusted threshold. These differ from a failed activation or device loss reported by WASAPI. The reviewed source rejects an empty ID, checks direction and state, and reopens the selected production IDs after pause. It skips zero gain. The engine considers any present selection requested, so a present zero-gain choice would still request AAC and fail the signal check. Keep muted choices absent from the plan.
- `check_audio` checks packet counts, each source peak after gain and the mixed peak. A missing source, complete silence or full cancellation sets the publication veto before the end message. The encoder attempts finalization. On successful finalization the veto prevents rename. A separate capture, write or finalization failure may leave unusable media. In particular, `run` prefers a specific acquisition error over a concurrent encoder error. A signal error alone cannot promise a playable stage.
- One sample at magnitude 32 can satisfy the peak threshold. The initial counters and signal bits survived pause even though the mixer was recreated. A follow-up resets the live bits on pause. The publication check still uses session totals. A good first segment followed by a packetless or silent resumed segment can still publish. Track each active segment separately and distinguish an interval with no packets from a genuine quiet interval. Treat a peak as evidence of PCM reaching the mixer only. AAC output requires a separate decode.

## Synchronization risks

`Mix` starts at frame −1,440. At 48 kHz this holds back 30 ms of audio. The delay restarts at resume. Pause and stop discard the pending tail as described in [ADR 0008](../../adr/0008-recorder.md). The encoder supplies both tracks with the start of the same scheduled video interval. It computes audio duration from the interleaved stereo length. A 60 FPS first interval spans only 800 frames, so it can contain just padding despite receiving a valid packet.

The initial late-packet fallback could introduce persistent lag. Consider an empty queue with cursor 4,800 and previous end 4,320. Supply separate 480-frame blocks at stamps 4,320, 4,800 and 5,280 without a discontinuity. The first ends at the cursor. The initial fallback placed it at 6,240, which is 1,920 frames or 40 ms after its stamp. The next valid blocks also ended behind the new queue tail and followed the shifted packet. A follow-up preserves progressing stamps and adds a regression for trimming and recovery. Confirm the result against the existing holdback.

## Synthetic playback boundary

The test pattern excludes microphone input and limits the loopback case to ten media seconds. In the reviewed version, `loop_fixture::start` chooses an idle render endpoint, including defaults as a fallback. Resume repeats selection. Active-session snapshots can miss short foreign playback. The signal filter accepts very quiet blocks and can accept unrelated sound superimposed on a tone. It runs after capture. Neither check guarantees isolation.

A follow-up excludes default endpoints and pins the selection on resume. Use an externally isolated synthetic-only output. Do not exercise this endpoint-mix test on a personal or shared output. Keep device identifiers and raw samples out of diagnostics. A process-scoped substitute would require a separate coverage label because production captures the chosen render mix.

The initial 10 ms energy check could also reject a genuine ramp. Construct 432 frames of zeros followed by the first 48 frames of the generated 5 ms fade in both channels. The partial cycle train can exceed the quiet threshold while its projected 1 kHz energy fraction falls below 18%. A follow-up uses shorter windows. Test onset and release at all 48 cycle offsets, including partial windows at both video rates, then test unrelated tones and mixtures. Changing the detector cannot replace isolation.

## Checks requested from the execution owner

1. Exercise missing and repeated stamps, recovery after a late packet, silent and missing packets, cancellation, pause and restart with generated PCM. Verify the destination remains absent after a veto. Independently decode a finalized synthetic stage when available.
2. With assured render isolation, compare the prebuilt recorder test and independent decoder using matching sample settings. Record packet counts, source and mix peaks, every flash and tone offset, drift and post-resume behavior. Preserve separate evidence for direct generated PCM and actual endpoint loopback.
3. Check both channels per pulse, including duration and quiet gaps. The reviewed reader checks both overall peaks but derives spectrum and event times only from the left channel. A brief right-channel signal can hide subsequent loss. The 100 ms fixture tolerance does not qualify long-session drift, real desktop capture timing, microphone input or combined sources. Keep [R6a–R6c](MATRIX.md) distinct.
