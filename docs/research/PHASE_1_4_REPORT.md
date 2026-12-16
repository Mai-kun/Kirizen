# Phase 1.4 · Final qualification and visible SDR architecture

## 1. Executive summary

Keep the owner-tested interaction and submit [ADR 0003](../adr/0003-visible-sdr.md) for review. On a less busy desktop all 76 Kirizen requests completed without forced cleanup. Both modes demonstrated selection after about 105 ms at the median. Neither met the 50 ms objective or 16.7 ms stretch objective. The largest measured intervals were desktop acquisition and showing the popup. The listener stayed within its memory budget. No reproduced defect justified changing the application path.

## 2. Engineering assignments

The lead verified clean main at `7f73857b8d3f203177ae1d084aa7be3118f453d4`, coordinated three concurrent specialists, extended the existing driver and audit, ran the single native batch and integrated the results. The owner authorized normal shutdown of the pre-existing idle test listener. It exited before benchmarking.

- A, timing14, reviewed polling, first launches and the reference protocol and wrote the [paired analysis](../../experiments/region/qualification/analyze.py).
- B, reliability14, reconstructed the incident and implemented [handle sampling](../../experiments/region/qualification/lifecycle.py) and the [lifecycle review](../../experiments/region/qualification/lifecycle.md).
- C, architecture14, reviewed Rust ownership and the decision backlog, drafted the ADR and independently checked the raw records, outcomes and [all 98 distributions](../../experiments/region/qualification/REVIEW.md).

## 3. Owner manual acceptance

The owner reported instantaneous perceived appearance, a slight perceived advantage over Win+Shift+S, perfectly smooth region selection, no startup flash or flicker, correct dual-monitor operation and consistently fast repeated activation. No other issues were reported. This is successful qualitative acceptance of the tested prototype. It establishes neither a measured speed advantage nor a latency or scanout guarantee.

## 4. Representative conditions

Windows 11 x64, locally reported 26H2 build 26300.10251, six-core x64 CPU with 12 logical processors, 16 GiB installed, discrete NVIDIA GPU. Both 1920 × 1080 SDR outputs were at 96 DPI, unrotated. Primary at x=0 ran at 144.001 Hz and left at x=−1920 at 74.973 Hz. One 3840 × 1080 indexed scene per request, matched within pairs. No display changes.

The unchanged project-drive release binaries match the [final worker](../../experiments/region/evidence/final.jsonl) and [listener](../../experiments/region/evidence/qualify.jsonl) SHA-256 values. Worker prefix `2d7298b1e4`, listener `0ba3303d67`. Same locked MSVC x64 Rust release configuration as [Phase 1.3](PHASE_1_3_REPORT.md). The earlier main studies used worker `2aa2626c37` before a label iterator refactor. The file hash read primes the executable. Fresh worker processes, unknown loader, driver and filesystem cache residency. No verified cold start.

BuildMgr admitted the serial desktop controller after the other managed compilation finished. Admission showed 82% system CPU. All four later preflight samples met the bounded headroom check on their first two-second window. Batch CPU includes scene preparation, subject work, sampling and other processes. These are reasonable working conditions on this host, not an idle-machine floor.

| Study and raw records | Preflight CPU | Batch CPU | GPU spots during series | Disk queue spots | Pass / attempts |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Modes](../../experiments/region/qualification/modes.jsonl) | 35.8% | 39.22% | 8–20% | 0 | 48/48 |
| [Observer control](../../experiments/region/qualification/overhead.jsonl) | 26.0% | 28.75% | 5–16% | 0 | 12/12 |
| [Interaction](../../experiments/region/qualification/checks.jsonl) | 12.8% | 29.05% | 5–15% | 0 | 6/6 |
| [Reference](../../experiments/region/qualification/pilot.jsonl) | 12.4% | 33.42% | 7–13% | 0 | 15/20 |

GPU and disk readings are global snapshots at series boundaries and every 12 requests. Short bursts and per-process GPU allocations remain unknown.

## 5. Previous and new activation results

Times in ms. Mode A starts at Ctrl+Alt+F8 injection. B starts immediately before process launch. The listener remained registered but uninvolved during paired B trials. Each pair alternated order relative to the preceding pair. The edge endpoint is the first external match at the injected point. All failures remain in the attempt counts.

| Condition | Mode | OK / attempts | Error / timeout | A → submission p50 | A → sampled dim p50 | A → observed edge min / p50 / p95 / p99* / max |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| [1.3 loaded](PHASE_1_3_REPORT.md), 95–98% CPU | A | 30/30 | 0/0 | 140.89 | 162.04 | 135.83 / 178.29 / 621.08 / 940.66 / 940.66 |
| 1.3 loaded | B | 28/30 | 1/1 | 159.62 | 176.13 | 144.61 / 195.28 / 565.71 / 1539.06 / 1539.06 |
| 1.4 representative | A | 24/24 | 0/0 | 80.82 | 94.22 | 96.41 / 105.32 / 120.08 / 139.79 / 139.79 |
| 1.4 representative | B | 24/24 | 0/0 | 79.25 | 92.64 | 95.51 / 104.93 / 117.48 / 132.00 / 132.00 |

Nearest rank. Small-sample p99* equals the maximum and has no predictive tail significance. A responded earlier in 12/24 new pairs. Paired A minus B median −0.044 ms, range −30.94 to +33.67. There is no consistent mode advantage. The earlier series had much higher load and a different worker build. The improvement cannot be attributed to a code optimization or CPU load alone.

## 6. Observer overhead and boundaries

At 10 MHz QPC, process creation is bracketed by the launch call. Creation FILETIME identifies the process separately. Median launch wrappers took 4.04/4.31 ms for A/B, trigger to worker main 12.55/11.31, retained verified pixels F 47.72/47.19, submission S 80.82/79.25 and first API return 82.70/80.75. The source oracle runs after interaction. The individual intervals overlap. Never sum their medians.

The observer pumps messages, checks actual foreground and reads a scan line across both screens. Reading even one changed pixel creates a temporary GDI surface and synchronizes a blit. In A/B the last failed dim-read start to first match end spanned median 14.81/15.03 ms. Final matching dim reads alone took 7.92/8.03 ms, button-down injection 6.43/6.07 and edge reads 6.68/6.51. Median back-to-back observer QPC cost was 1.1 µs in the mode series. Process scheduling, the pipe reader and the work of the observer remain part of the conditions.

All 16 early down injections began after foreground and hit testing but before initial submission. Each produced the visible response, with p50 99.84 ms in both modes. The remaining 16 per mode injected after the dim match and reached 107.14/105.38 ms. The displayed edge demonstrates interaction by that observation. It includes a real routed synthetic action beyond first appearance. The owner could reasonably perceive an immediate usable surface while this more demanding check runs longer. Neither observation locates physical scanout or the earliest possible R.

Six matched B pairs alternated normal observation with delaying the first poll by 250 ms after launch setup. All deferred polls began after API return. Compare internal markers only. Immediate polling correlated with later S in 5/6 pairs, paired median +5.81 ms [−0.30, +16.64] and later return by median 5.91 ms. Even the earliest deferred S was 71.99 ms. Observer effects are plausible and variable. No subtraction. Both controls retain the pre-launch full fixture check, QPC and in-memory event logging. Probe output, post-interaction RGB verification and active resource checks occur after response. Their individual effects on ordinary execution remain unisolated.

## 7. Target compliance

| Objective | Status | Evidence |
| --- | --- | --- |
| ≤50 ms and ≤16.7 ms | **Missed** on measured activation | A 0/24 and B 0/24 at each limit. Earliest S in these 48 was 75.08 ms. |
| True cold, earliest visible usable frame and physical scanout | **Unverified** | No cold-cache trace, optical clock or physical input timing |
| Listener ≤1 MiB Private Working Set | **Verified** for sampled lifetimes | 602/602 prior settled observations and 8/8 new resting spot checks |
| Mode B completion | **Verified** for this batch | 42/42 direct exits, including 18 with no registered listener. No forced cleanup. |
| Approximately zero idle CPU and zero unnecessary periodic wakeups | **Partially verified** | Prior post-stress CPU 15.625 ms in 300 s, no app timer loop. Scheduler causes unresolved. |
| No continuous idle capture or static rendering | **Verified** by implementation and sampled behavior | Blocking message wait, one acquisition per request and change-driven presentation. No full scheduler trace. |
| General reference speed advantage | **Inconclusive** | Five unmatched reference drags |

No objectives or acceptance percentiles changed.

## 8. Reliability investigation

The previous B23 launch returned in 11.83 ms and required forced cleanup near 10 s. The four-second initial observation and six-second result wait can mask the first error. No foreground or worker report survives. A deadlock, input routing issue, scheduling delay and observer timeout cannot be distinguished. The new observer preserves the primary exception category and worker, foreground and window state. The same schedule slot canceled normally. No recurrence across the 42 direct requests.

The two incomplete interaction checks and subsequent pre-launch stop in Phase 1.3 involved an unexpected held input of unknown origin. A controlled left-down over the covered fixture before activation, movement and release over the overlay produced no selection, unwanted update or crop. No release was queued on the fixture at inspection. Escape and subsequent reverse seam and one-pixel confirmations worked. The two full initial and selected RGB comparisons were exact. Focus loss canceled, duplicate activation returned busy, and the no-argument request reacted and exited after Enter. Its crop has no external verdict. Physical drags or another application already owning capture remain unverified.

## 9. Listener resource lifecycle

The [handle review](../../experiments/region/qualification/lifecycle.md) found 53 handles at registration and 58 after requests 1, 2, 3, 6, 12, 18 and 24. One additional Key and four unclassified handles persisted. Active snapshots had 60, adding one Process and one Thread absent at rest. This supports a bounded first-launch increase. The allocator and identities of the remaining entries are unresolved. No progressive leak was observed.

Private WS was 556 KiB before and 608–628 KiB between requests. The short checks do not replace the unchanged listener's [settled qualification](PHASE_1_3_REPORT.md) with 100/100 real cycles and 568–588 KiB afterward. No invalidation warranted repeating ten minutes of sampling. Three sequential worker plus listener samples during selection peaked at approximately 35,053,568 private resident bytes and 35,950,592 private committed bytes. Those are different counters and sampled maxima. Median worker CPU time including probe checks was 78.125 ms in each mode.

## 10. First-use launches

No new binary was built. First direct activation reached main in 27.379 ms with 4.952 ms in launch. This was the longest of the 75 instrumented primary requests. The two listener registrations took 22.50 and 11.53 ms. No substantial startup stall recurred. Preserve [1.1](PHASE_1_1_REPORT.md) 745/8,867 ms first observations, [1.2](PHASE_1_2_REPORT.md) 487–620 ms first uses and [1.3](PHASE_1_3_REPORT.md) 807/902 ms HDD/SSD launches, a 1,120 ms repeated launch and the 618 ms label rebuild. Attribution remains open. On recurrence correlate the launch bracket with authorized process, file and scheduling events.

## 11. Snipping Tool comparison

Microsoft.ScreenSketch 11.2609.15.0. Two SnippingTool processes had no visible main window at preflight. Prior use, actual grant and cache state at each trigger are unknown. No setting changes. Alternate ten pairs using the same index, Win+Shift+S or Ctrl+Alt+F8, prepositioned pointer, no deliberate post-dim wait and three moves spaced by nominal 12 ms from down. Primary drag (348,455) to (923,825). Escape before release, confirmed restoration for both. Both endpoints below are external and include GDI observation. The pilot polls immediately from injection, unlike the mode study.

| Trigger to sampled state, median [range] ms | Kirizen | Snipping Tool |
| --- | --- | --- |
| Dim, 10/10 each | 105.05 [98.66, 111.67] | 279.77 [252.93, 357.51] |
| Strict response in five complete pairs | 160.10 [153.53, 160.47] | 341.00 [313.28, 389.87] |

The strict response required four dim exterior and two exact restored interior markers. Kirizen passed 10/10 and was earlier in all five matched pairs. The first five reference attempts timed out despite both interiors within two levels per channel. All ten matched the separate ±2 diagnostic. Color index and order varied together. Dim recognition differs by application and frequent sampling can contend with capture. These outcomes support the direction of the owner's impression on this fixture, with an **inconclusive** general speed comparison. No inference of lost input.

## 12. Optimization decision

Zero application optimization iterations. A/B median BitBlt 31.97/32.17 ms and show through submission 21.34/21.50 dominate. Dim cost 5.35/5.55 ms and retained transfer below 0.004 ms at the median support keeping the detached original and incremental composition. The minimum main-to-S interval already exceeded 63 ms in each mode. Removing normal launch cost alone cannot close the gap. Defer more work until production acquisition and first-show profiling can isolate a replaceable operation under equivalent correctness and load. No evidence supports preloading or starting another backend comparison.

## 13. Proposed architecture freeze

Approve [ADR 0003](../adr/0003-visible-sdr.md) for the initial Windows visible SDR path only. Keep Rust std, narrow windows-sys, GDI BitBlt, a frozen top-down source separate from the event-driven Win32 DIB overlay, checked coordinates and deterministic cleanup. Mode B launches directly. Mode A adds one minimal hotkey listener and one fresh bounded worker at a time. No image IPC. The ADR is Proposed pending owner review.

## 14. Remaining limitations

The [backlog](../adr/README.md) keeps other sources, HDR and color, editor, recording, audio, OCR, Linux, packaging, updater, final crate boundaries and minimum Windows 11 release open. The prototype does not enforce SDR eligibility. Require separate coverage for mixed DPI, gaps, rotation, multiple adapters, denied or protected sources and real topology loss. WGC isolation retains earlier access violations and unreliable closure. GPU paths may warrant review for different workloads. Checked image logic can transfer to Linux. Authorization, placement and resource lifetime depend on the platform.

## 15. Phase 2 plan

Follow the [ordered implementation plan and gates](../ROADMAP.md#phase-2-implementation-plan) after separate authorization. Start with one package, checked borrowed rows and owned crops, then validated desktop discovery, bounded native acquisition and lifecycle tests. Compare exact synthetic pixels, release performance and live bytes before expanding. Keep the approved interaction experiment as a regression control. No production files were created.

## 16. Verification

The [reproduction guide](../../experiments/region/README.md) covers the single managed batch and offline replay. 86 attempts, 81 successful, five reference timeouts, zero other failures. 79 distinct Kirizen process identities including two listeners and the rejected duplicate. All 75 probed sources matched, 38 exact crops and 37 cancellations without output. All workers completed, both listeners quit, and no experimental processes remained. No persistent integration, system configuration changes, network path or retained desktop pixels.

BuildMgr Balanced reported queueSeconds **98.643**, admissionSeconds **0.784**, managed runtime including children **83.94 s**. The manager contained the Python controller with internal worker counts unverified. No compilation. Rust source, dependencies and binaries were unchanged. Reused the locked release, Clippy and Rust unit evidence from Phase 1.3. Ran formatting, six Python unit tests, native integration, [analysis](../../experiments/region/qualification/analysis.json) regeneration, identity and lifecycle audit, historical region replay (284 distributions) and independent verification. Replaying logs cannot reconstruct discarded images.

## 17. Engineering choices

Selected 24 mode pairs, six observer pairs, six correctness checks and ten reference pairs. Used up to three two-second preflight windows with CPU below 40%, GPU below 60% and disk queue at most one as scheduling preferences. Kept the prior early-input cadence and exact reference criterion. Used process snapshot types without object names, no privileged trace, and a 150 ms pause before brief resting samples. No production work, new threshold or speculative runtime.

## 18. Local commits

- `4cd34d9131b943cdefbb94e3134ee89dbf983193` — observer, checks and replay
- `16f3005660f18f6c9abdc89db6b5d760c35f8bf0` — raw evidence, analysis and independent reviews
- `558c282851b4a94633b68e1b6fbf38fe0f55ebb9` — scoped decision proposal and roadmap

Resolve this report's containing commit with `git log -1 --format=%H -- docs/research/PHASE_1_4_REPORT.md`. No push. Stop for owner review before Phase 2.
