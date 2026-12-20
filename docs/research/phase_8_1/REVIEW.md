# Phase 8.1 · Integrated Windows review

**Keep 0.1.1 private.** The controlled playback path now has decoded evidence across pause. The [reported loss of sound](../PHASE_8_REPORT.md#owner-evidence-from-phase-7) remains unexplained. Microphone and simultaneous-source capture, production audio selection through playback of the saved result, and installer transactions remain release blockers.

This is an independent, execution-unverified review of the candidate sources through `5a43f77` and the linked evidence collected by the lead. The [matrix](MATRIX.md) and [qualification report](../PHASE_8_1_REPORT.md) track the integrated results.

## What protects the destination

The first [recorder gate](gate.txt) exposed an unexpected successful rename while the Media Foundation stream was open. The [writer](../../../src/record/mp4.rs) now reserves the new stage before opening the stream and holds a separate handle denying deletion through finalization. A metadata handle survives writer close. The [publisher](../../../src/record/file.rs) compares both live file identities after exclusive reopen and carries that same exclusive handle into the no-replace rename. GIF retains its writer handle throughout.

- Both later gates passed the rename and same-length replacement regression. It writes eight bytes through a real Media Foundation byte stream, checks preservation of both files on substitution and checks successful publication without substitution. Codec finalization has separate [media evidence](media.jsonl).
- The gate also covers empty, oversized and multiply linked stages, destination races and GIF exclusivity. The [separate redirect test](symlink.txt) passed even when the link pointed to the original file.
- In the [interruption fixture](interruption.jsonl), terminating the test child left a zero-byte stage and no destination. Introducing a competing file left its bytes unchanged and a 258,834-byte stage. Neither outcome establishes recoverability. A writer with access to the same file can still alter its contents. Keep the [trusted-directory boundary](PRIVACY.md).

## What reached the decoder

The [ordinary recorder](preferences.jsonl) exercised defaults, relaunch, unavailable identities, invalid shortcuts and concurrent edits. The [control runs](controls/controls.jsonl) exercised format switching, GIF audio disablement and cancellation in both languages and themes. The [Russian MP4](controls/recorder-russian-dark-mp4.png) and [English GIF](controls/recorder-english-light-gif.png) images show focus on Format. They leave long device names and other scales untested.

The [ordinary panel run](panel/indicator.json) showed pause, resume and a saved status with both inputs off. The [driver](../../../tests/indicator7.py) checked the file size. Its active client capture had zero range. Neither decoded content nor visual exclusion of the panel follows from that run.

The [timing harness](../../../src/bin/kirizen-recorder.rs) exercises the engine separately. The [audio review](AUDIO.md) covers the non-default loopback tone and prior successful baseline. The [quiet fixture](media.jsonl) simulated packet progress, required a warning and decoded both AAC channels with peak zero. The [missing-packet fixture](veto.txt) required a veto and an absent destination. Both bypass WASAPI. A source peak early in a segment can still mask later silence while packets continue.

The four-second [moving desktop trials](media.jsonl) at 1080p delivered 120 and 219 decoded samples at requested rates of 30 and 60 FPS. The [reader](../../../tests/video7.rs) saw 118 and 204 marker changes with no reversals. Including the first image gives 119 and 205 distinct IDs. The 60 FPS trial missed 21 slots. The [fixture](../../../tests/moving8.py) counts GDI submissions during startup and finalization too. These measurements cannot establish sustained throughput.

Three dual-display attempts reported unconfirmed pointer separation after approximately two seconds. The harness requests exclusion even when moving the pointer. The earlier [Phase 8 success](../phase_8/media.jsonl) and the present refusals leave repeatability open. No inclusion claim follows.

## Activation and listener lifetime

The [overlay](../../../src/overlay.rs) now initializes the display in one pass. Halving each byte gives the same values as the masked word shift used when restoring a rectangle. The [portable overlay check](portable.jsonl) compared RGB outside the hints. The new timing marks separate hint setup and composition from submission. Only the [external observer](../../../tests/performance45.py) measures visible response to input. A shorter internal interval alone cannot establish either activation objective.

The [presenter](../../../src/tray_menu.rs) inherits no handles and enters a one-process job at creation. Closing the job cancels presentation. The [listener](../../../src/bin/kirizen-listener.rs) retains shortcut ownership and defers a competing capture until presenter exit.

The [first Russian Exit attempt](tray.jsonl) failed after the label check. The [second run](tray2.jsonl) delivered the localized mnemonic through WM_CHAR and observed presenter code 83, listener exit and released shortcuts. Escape, capture while open, stop and abrupt parent loss also completed. The [driver](../../../tests/tray81.py) injects notification callbacks. Actual Explorer interaction and physical keyboard layouts remain separate checks.

In the [settings run](settings.jsonl), the same listener measured 812 KiB private working set initially, 848 KiB with the icon, 904/920/920 KiB after dismissals and 920 KiB six seconds after disabling the tray. Handles rose from 92 to 99. The largest sampled private working set total during presentation was 3,895,296 bytes across listener, presenter and Settings. These sequential snapshots can miss peaks. The [idle objective](../../PERFORMANCE.md#objectives) requires the separate minimal-mode series.

## Build and package evidence

After an ordinary-build lint failure, the final [gate](gate.txt) completed formatting, both strict lints, timing-enabled release tests (123 passed, 16 ignored) and ordinary builds. The [input comparison](inputs.json), [MSI inspection](msi.txt) and [portable run](portable.jsonl) identify the same seven shared payload files. The [integrity probes](tamper.jsonl) rejected the substituted MSI even with replacement adjacent metadata. The [shipped guide](../../../packaging/USAGE.md) distinguishes playback persistence, microphone consent, quiet warnings and missing packets.

The portable run used a limited token on build 26300 and explicitly recorded `standard_user=false`. [Parsing installer scripts](package.txt) leaves standard-user installation, upgrade, rollback, repair and removal unobserved. Keep the [distribution and rights review](RELEASE.md) and [blocked-network checks](PRIVACY.md) open.

## Follow-up evidence review

The [direct](vs8-direct.jsonl) and [resident](vs8-resident.jsonl) comparisons each contain six requests per build. Raw labels 32 and 45 identify Phase 8 and 8.1 respectively. Under load, nearest-rank median response fell from 157.75 to 146.28 ms direct and from 165.27 to 160.65 ms resident. All 24 observations exceeded both 50 and 16.7 ms. The candidate was faster in four of six matched pairs in each mode. These samples leave cold-cache performance and a repeatable improvement unresolved.

The slowest candidate direct trial was sequence 2. Launch returned at 7.77 ms and foreground was observed at 100.80 ms. The observer counted 276 misses before seeing the correct scene at 2,038.83 ms and selection response at 2,052.09 ms. Most of the delay lies between foreground and observed pixels. The three [instrumented launches](vs8-timing.jsonl) used a different binary and cannot explain that outlier.

The [loaded stability record](stability.jsonl) follows one listener through 301 observations, 100 worker requests and another 301 observations. Its final samples in the two idle windows show 804 and 816 KiB private working set and 88 and 93 handles respectively. Recorded CPU time stayed flat within each window while cycle counts increased. The listener exited cleanly. Compilation was visible during both windows. Keep this as lifecycle evidence only, with quiet idle and wakeup attribution open. The [driver](../../../tests/lifetime8.py) deliberately omits activation timings in this mode.

The [layered desktop run](layered.jsonl) reports zero source or crop mismatches across 48 comparisons and unchanged handle and GDI counts in three fault rounds. The [functional editor run](editor-functional.jsonl) reports five independently decoded outputs. Both ran under load. The [GIF pixel result](gif.json) matches the [recorded GIF digest](media.jsonl) and covers 5,184,000 RGB bytes, exactly 30 frames at 320 × 180. This establishes pixel order and content for the generated sequence. Wider palettes and dropped-frame behavior remain separate cases.
