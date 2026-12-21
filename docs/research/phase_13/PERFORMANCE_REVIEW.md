# Phase 13 · Capture and recording performance review

**Static review, execution-unverified.** Competing builds ruled out a quiet comparison during this review. There is no measured Phase 13 speedup, regression estimate or stable-idle result here. The [performance contract](../../PERFORMANCE.md) still applies.

## What the earlier runs establish

| Windows observation | Scope and limit |
| --- | --- |
| [Phase 8.1 activation](../PHASE_8_1_REPORT.md#first-paint-and-resident-dispatch) | Under load, median observed selection response was 146.28 ms direct and 160.65 ms resident. Across six attempts per mode, 0/12 met 50 ms and 0/12 met 16.7 ms. The longest direct response was 2,052.09 ms. Neither cold-cache state nor physical scanout was established. |
| [Phase 8.1 minimal listener](../PHASE_8_1_REPORT.md) | Private Working Set peaked at 804 KiB before and 868 KiB after repeated work. Both series stayed within 1 MiB for 301/301 observations each. Zero recorded CPU increase leaves wakeups and sub-resolution work unresolved. |
| [Phase 12 activation](../phase_12/windows/vs81-direct.jsonl) | The observer deferred after 60 seconds of compiler activity, before sampling. The [portable exercise](../phase_12/EVIDENCE.md) covered launch and cancellation. It supplies no comparable activation distribution. |

## Windows capture and listener

Direct launch and resident dispatch both start a fresh [worker](../../../src/main.rs). It reads [preferences](../../../src/config.rs) before acquisition. The 32 KiB limit remains, while the parser now accepts up to 22 fields including onboarding, clipboard and update choices. Parsing and any change in image loading cost remain inside activation. The [wizard and update check](../../../src/bin/kirizen-settings.rs) belong to Settings. [Clipboard policy](../../../src/session.rs) takes effect at output after selection.

[Capture](../../../src/windows.rs) initializes the source DIB, including reserved bytes, then uses BitBlt and GdiFlush. The [overlay](../../../src/overlay.rs) fills a separate dimmed buffer once, composes hints, submits the popup and checks foreground and focus. At 3840 × 1080 the two packed surfaces alone represent 33,177,600 bytes. This counts logical pixel storage, excluding GDI and compositor costs. The [earlier diagnostics](../phase_12/WINDOWS_REVIEW.md) identify blit and flush and the interval from composition to submission as useful places to measure again. Preserve topology checks, initialized pixels, complete hints and focus checks. Submission precedes demonstrated interaction.

The [listener](../../../src/bin/kirizen-listener.rs) uses RegisterHotKey and waits indefinitely on messages and any tracked capture and tray menu children. It starts no periodic update check, encoder or capture loop. Settings, recording and editing can outlive the capture slot. Include these processes and the temporary menu in aggregate resource observations. Inspect release imports and live modules separately because source separation alone cannot establish residency.

## Windows encoder stalls

In [Phase 12](../phase_12/EVIDENCE.md#recorder-scenarios) the four-second Auto trial failed after 31.25 seconds. NVIDIA H.264 negotiation was logged without a loopback or pause acknowledgement. Separate Software and later Auto attempts decoded 120 and 360 frames respectively. The failed run does not identify a faulty device or prove where the delay occurred.

The [engine](../../../src/record/engine.rs) now distinguishes these waits.

* Startup allows 10 seconds for readiness. Timeout drops the sender before acquisition, so the writer cannot receive the normal end message. The controller can still wait another 20 seconds for the result.
* During acquisition a three-message channel limits queued packets. A full queue retains pixels and accumulates audio for a later packet. A held span over one media second fails. Final packet and end-message sends each allow about three seconds of retries.
* After acquisition the controller waits up to 20 seconds for the writer result before trying to veto publication. A writer that already claimed publication must report its outcome, with no further deadline. A timeout cannot interrupt a blocked native call or guarantee writer teardown. Treat incomplete stages as sensitive.

For Auto MP4 the generic stall and timeout messages suggest **a new recording with Software · H.264**. [Software disables hardware transforms](../../../src/record/mp4.rs). No automatic retry, endpoint change or mid-recording switch occurs. The generic error also covers pacing failures, so the advice cannot diagnose the cause. The helper test covers advice selection only.

## Bounded follow-up for engineering

1. On a quiet Windows 11 synthetic dual-SDR desktop, compare hash-verified private Phase 12 and Phase 13 ordinary release binaries in disposable portable profiles. [The existing driver](../../../tests/compare7.py) maps control 81 to candidate 12. Add explicit 12/13 identities before using it. Start with six matched pairs per mode as a diagnostic screen. Keep first launches, failures, load, both displays' correct pixels, timed selection and cancellation, and last exit. Keep timing builds separate. Use the full contract for acceptance.
2. With tray off, settle for 30 seconds and collect 301 one-second observations before and after 100 capture/cancel cycles. Report the fraction within 1 MiB, CPU time, wakeup causes, capture and present counts, handles and threads. Measure tray, menu and return to minimal mode separately. Require no remaining Kirizen process after Mode B completion.
3. Use controlled writer delays before readiness, before publication and after the publication claim. Check messages, no late publication after veto, collision safety and process exit under an external watchdog. Compare separate four-second Auto and Software attempts on the same moving fixture. Use only generated audio through isolated non-default loopback, never a microphone. Independently decode timestamps, motion IDs and both channels. Preserve failed attempts alongside queue, drop and finalization data.

Native Linux qualification remains deferred. The [earlier Xvfb sample](../phase_12/linux/resume.txt) cannot establish native Wayland or X11 latency, wakeups or a Windows memory result.
