# Phase 12 focused Windows source review

Independent static review, execution-unverified at handoff. The lead owns all execution. [Phase 8.1](../PHASE_8_1_REPORT.md) remains historical evidence.

## Combined acquisition

In the timed test build, the desktop fixture with loopback reaches the production DXGI grabber, WASAPI mixer, queue and MP4 writer through a test entry. The engine checks changed frames against the synthetic scene before enqueueing. Playback uses a guarded non-default endpoint. After a pause the fixture pins the same device and resumes the tone schedule at the active media offset. Preserve the refusal if isolation or scene checks fail. This exercises neither interactive device selection nor a physical microphone.

For a combined run, require the pause acknowledgement, frozen media progress, advancing decoded scene identifiers, bounded stream durations, stereo 48 kHz negotiation, audible pulses on both channels and the 1 kHz spectral check in `tests/video7.rs`. Its desktop reference is the first decoded video timestamp in each media second. This measures pulse alignment to the media timeline. Physical synchronization to a simultaneous visual event remains unmeasured. The decoder checks native channel count and sample rate. The writer specifies AAC. Neither the historical generated-video run nor this source review resolves the owner's earlier silent recording.

## Cursor exclusion

`src/record/desktop.rs` needs evidence of a separate pointer on the output containing the visible pointer. The first-frame wait is bounded. An update on a different monitor cannot establish exclusion on this output. A timeout alone cannot establish that the driver baked in a cursor. Preserve safe refusal on ambiguous dual-output sessions. A single-output fixture with the pointer on another display can test audio acquisition independently of this limitation.

## Screenshot costs

Phase 8.1 already removed the redundant desktop-sized clear. In its loaded diagnostics the blit and flush took about 44–50 ms, hint setup under 3 ms and the composition-to-submission interval about 26–29 ms. The latter includes native window work. Internal boundaries do not establish physical display latency. Keep the topology checks, focus handling and complete initial hints. No additional full-frame clear or repeated mandatory work stood out in the reviewed first-paint path. The historical matched direct and resident medians of 146.28 and 160.65 ms both missed 50 and 16.7 ms. Keep slow launches in the final comparison.
