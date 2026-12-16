# Reliability review · Phase 1.4

## What the earlier failures establish

The [historical Mode B trial 23](../evidence/continuation.jsonl) requested a fresh direct worker on the normal visibility-first cancel path. Popen returned in 11.8271 ms. The driver recorded a PID and creation time, then forced cleanup and observed exit at 10,067.7427 ms. Host busy was 97.48% over this trial. There is no foreground match, injection, worker result or stall trace in that row. Exit code 1 followed the forced stop.

The [driver](../run.py) allows four seconds for the initial desktop match. On an exception it attempts WM_CLOSE for a matching worker window and, in a finally block, asks for a result via the [channel](../../graphics/probe.py) with a six-second timeout. That second exception can hide the original error. The blank reason and elapsed time fit this sequence. A worker only emits its record after teardown. Silence cannot distinguish startup delay, a missed window or focus match, a blocked thread or an observer scheduling problem. There is no direct evidence of deadlock. Preserve the timeout as an unresolved failure. In a recurrence, record the first exception before secondary waits, time-stamped worker liveness, own-window and foreground matches and the close attempt.

In the [last release checks](../evidence/final.jsonl), duplicate and no-argument workers exited normally after the [input guard](../reference.py) interrupted their interactions. The duplicate child had already reported busy. Its original worker logged cancellation without a drag. A [follow-up](../evidence/last.jsonl) stopped before launch. The preceding cancellation test recorded its synthetic release. This does not identify the source of the held state. Never synthesize a release for an unknown physical press.

## Review of the unchanged subject

The [overlay](../src/overlay.rs) starts a selection only on a fresh foreground left-down, checks pointer capture and ignores motion or release without an anchor. Escape cancels. Confirmation requires a completed selection and current focus. A focus or display change invalidates pending work. A gesture that began in another application may already belong to it. Do not promise control over routing before activation or seize another application's capture.

The [listener](../src/bin/region-listener.rs) owns at most one Child, waits on its process handle and the queue, then takes, reaps and drops it. The diagnostic completion line is emitted immediately before the final drop. Compare counts after returning to rest. On explicit shutdown the listener requests WM_CLOSE only for its own worker, with a bounded termination fallback. This fallback is separate from the direct-mode test supervisor.

## Handle accounting

Historical listener deltas were +5 in all six sessions with successful worker launches across [resident controls](../evidence/resident.jsonl), [modes](../evidence/modes.jsonl), [continuation](../evidence/continuation.jsonl), [qualification](../evidence/qualify.jsonl) and the [two](../evidence/pilot.jsonl) [pilots](../evidence/pilot2.jsonl). The missing-sibling control retained zero extra handles. The 100-request session recorded 60 handles in all ten active samples, 53 initially and 58 after settling. This suggested a first-launch cost.

The [helper](lifecycle.py) uses the existing child handle to verify process identity and bracket a Windows [handle snapshot](https://learn.microsoft.com/en-us/windows/win32/api/processsnapshot/ne-processsnapshot-pss_capture_flags) with independent counts. It records only aggregate [type names](https://learn.microsoft.com/en-us/windows/win32/api/processsnapshot/ns-processsnapshot-pss_handle_entry) while the walk marker is live. It requests neither object names nor a memory clone. No system-wide tracing. Unidentified entries stay unknown. Counts can race a real transition. Type counts alone cannot prove object identities or identify the allocating call.

The [new alternating study](modes.jsonl) used one listener lifetime. The walk totals matched both surrounding counts and separate process samples on every check. The observer waited 150 ms before each resting sample and took active samples after the timing probe.

| State | Samples | Total handles | Key | Unknown | Process | Thread | Private WS KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Registered | 1 | 53 | 3 | 14 | 0 | 0 | 556 |
| Worker active on requests 1, 6, 24 | 3 | 60 | 4 | 18 | 1 | 1 | 608–628 |
| After requests 1, 2, 3, 6, 12, 18, 24 | 7 | 58 | 4 | 18 | 0 | 0 | 608–628 |

Process and Thread denote recognized handle types. The listener itself had four live threads in these short observations. All other recognized types stayed constant, including seven Event, two Semaphore and one Mutant. The +5 appeared on the first launch, then stayed flat. No evidence of progressive leakage or a growing queue of process handles. The four unclassified additions leave exact ownership unresolved. There is no basis to close unknown resources or change process lifetime. The unchanged listener's [long idle check](../evidence/qualify.jsonl) remains the relevant memory qualification.

## Focused regression results

- **Verified in the new trials.** Across the alternating series, [observer controls](overhead.jsonl) and [interaction checks](checks.jsonl), 42/42 direct subjects exited with code zero and matching lifetime records. The same schedule slot B23 again exercised visibility-first cancellation and exited normally. All 34 resident requests, including [reference pairs](pilot.jsonl), reported a matching worker PID and clean completion. Both listeners exited normally. Across these 76 requests, 75 probe results had zero source mismatches. All 38 instrumented confirmations had the expected rectangle and zero crop mismatches. The 37 instrumented cancellations emitted no crop.
- **Held activation.** A synthetic down over the verified fixture preceded launch. The observer moved and released over the matched foreground overlay. No button-up was queued on the underlying fixture at the check. The worker recorded one presentation, zero repaints, no drag, no update, no crop and clean Escape cancellation. The next request verified a reverse seam crop, followed by a one-pixel confirmation. Initial and selected full-frame checks matched in both. The focus change canceled. The duplicate child reported busy while the original completed its drag and canceled. The no-argument request visibly reacted to input and exited after Enter. This last result has no internal crop verdict.
- **Remaining uncertainty.** The historical timeout did not recur. Neither its cause nor the earlier held-state origin was established. The new driver captures the first interaction failure category and owned-window, foreground and liveness state before cleanup can mask the error. No product-path change is supported by the evidence. Held-input coverage is limited to this injected gesture and sampled fixture queue. Physical input, a different application already owning capture, and prolonged operation remain unverified.
