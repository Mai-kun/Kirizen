# Phase 1.2 review · Windows capture and frozen overlays

## 1. Executive summary

**Propose GDI BitBlt plus a Win32 DIB overlay for the first visible SDR experiment in Phase 1.3.** Each won its separate fresh-process comparison. Device setup dominated the GPU candidates even before readback. Only Windows Graphics Capture (WGC) demonstrated isolated window content. Keep that capability conditional on lifecycle work.

| Objective | Status | Scope of evidence |
| --- | --- | --- |
| Correct visible SDR pixels and fastest measured path | Verified | Both outputs, indexed change and seam on this machine |
| Direct window isolation, resize and session lifecycle | Partially verified | Correct content, earlier crashes and unreliable notification |
| WGC Closed within two seconds | Missed | 0/9, eight later destructions confirmed separately |
| Frozen selection, dimensions, keyboard, Escape and static rendering | Verified | Controlled messages and sampled desktop, both renderers |
| First correct interactive display and frame pacing | Partially verified | External reads bound observable states. Physical input, flash-free first scanout and displayed frame counts unverified |
| Resource cost and cleanup | Partially verified | All subjects terminated. Earlier abnormal exits and delayed GPU retirement limit conclusions |
| 50 ms activation and 16.7 ms stretch | Unverified | Requires a single P1-E timeline with capture and input-ready presentation |
| 1 MiB listener after real work, full idle and exit qualification | Not applicable | Reserved for P1-F. The [no-op baseline](PHASE_1_1_REPORT.md) stands |

No integrated launch, Snipping Tool comparison, production code or Linux implementation. Stop for owner review.

## 2. Actual delegation

Before implementation the team agreed on independent release subjects, indexed BGRX, QPC records, a common readback path and a single build and run owner. Three concurrent slots were available alongside the lead. The fourth assignment used a released slot.

- A, `duplication`, implemented GDI and Desktop Duplication, corrected frame filtering and independently recomputed 158 GDI/DXGI records.
- B, `wgc`, implemented monitor and window capture, callback and device protection, resize and closure diagnostics.
- C, `overlay`, implemented the two renderers, selection logic, bilingual fixture and native input loop.
- D, `verification`, wrote the external scene, monitor and pixel checks and offline auditor. D also checked the records independently of the summarizer and delivered the [evidence review](../../experiments/graphics/evidence/REVIEW.md).

The lead integrated shared Rust readback, controller, resource probes and statistics, coordinated corrections including repaint timing and WinRT lifetime, reviewed source, serialized builds and native runs, and replayed the evidence.

## 3. Repository and host

Started on clean `main` at `8ca28a3` in `.`. Prior reports, listener, observer and raw baseline remain unchanged. Local inventory reported Windows 11 Pro x64 26H2 build 26300.9974. This says nothing about general release or minimum support. The 25H2 proposal remains open.

six-core x64 CPU (6 cores, 12 threads), 16 GiB, Balanced power, project NTFS HDD, discrete NVIDIA GPU. Both active displays were 1920 × 1080, SDR, unrotated, 96 DPI, same adapter LUID [0,59043]. Primary source 0 at (0,0) ran at 144.001 Hz. Source 1 at (−1920,0) ran at 74.973 Hz. The controller rechecked topology during runs. No display configuration changes.

## 4. Experimental structure

See the [build and replay guide](../../experiments/graphics/README.md). Separate `capture.exe` and `overlay.exe` in one isolated package, normal Rust std release, Rust/Cargo 1.100.1 MSVC x64, frozen lock, windows 0.62.2 and serde_json 1.0.157. CPython 3.15.2 and NumPy 2.5.5 drive local windows. The controller reuses the earlier identity, timing, counter and job helpers. No graphics linkage was added to the listener.

Each row binds launch, QPC (10 MHz), SHA-256, PID, creation FILETIME and exit. Request immediately precedes Popen. Backend entry follows the fixture guard. Frame times count only after exact validation. Verification work and diagnostic holds are separately visible. No addition of medians. Durations below are milliseconds unless specified.

## 5. Capture capability and performance

[Final comparison](../../experiments/graphics/evidence/replicate-summary.json) uses 30 rotating triples, primary static SDR, all 90 successful. Native means a flushed DIB or usable texture reference. CPU means a separate tightly packed top-down buffer. Each row gives request to CPU percentiles and separate backend-entry medians.

| Candidate | Source and limit | Min | p50 | p95 | p99* / max | Init → native | Init → CPU |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| GDI | Visible SDR, one rectangle including span | 33.710 | 35.230 | 44.346 | 47.172 | 20.838 | 23.561 |
| DXGI | Output-specific, separate cursor updates possible | 264.527 | 276.913 | 298.611 | 301.119 | 258.661 | 262.750 |
| WGC | Monitor item, OS border retained | 360.836 | 371.007 | 427.998 | 979.864 | 354.358 | 359.105 |

Nearest-rank p99* equals max for 30 attempts. The [earlier run](../../experiments/graphics/evidence/capture-summary.json) also passed 90/90 with request medians 36.218, 272.566 and 292.403. A [loaded check](../../experiments/graphics/evidence/control-summary.json) passed nine more. The large separation persisted across batches. Escalating to hundreds of trials would add little to this ranking. Absolute tails and other hardware remain uncertain.

## 6. Pixel verification

Before launch a full desktop read checked the opaque synthetic scene. The independent Rust comparison required zero RGB errors. B and G encode low coordinate bytes, R encodes the frame index plus horizontal 256-pixel block and 17 times the vertical block modulo 256. Ignore reserved X only. Check bounds, row pitch, orientation, channel order, exact size and index. At 1080p the packed result has 7,680 bytes per row and 8,294,400 bytes total. No conversion or lossy tolerance. The external checker itself uses GDI, so independent pixel generation and comparison cannot rule out every common display-path error.

All 189 comparative captures matched. Change trials advance one index at a controlled boundary. Four early DXGI results matched the old index at every pixel. A request timestamp preceded scene generation and could admit the old image. Moving the boundary to repaint start and releasing older presents gave five consecutive exact changes, each after one rejection. All 30 final static DXGI attempts skipped a pointer-only notification. A successful acquisition alone cannot qualify freshness. GDI and WGC passed their staged changes. Continuous motion and arbitrary application freshness remain open.

## 7. Monitor and direct window coverage

[Final diagnostics](../../experiments/graphics/evidence/final.jsonl) cover both refresh rates, negative coordinates and a 3840 × 1080 seam. Single observations, including separately initialized sequential left and right GPU paths, are illustrative.

| Path | Primary init → CPU | Left init → CPU | Span init → CPU | Native / source skew |
| --- | ---: | ---: | ---: | --- |
| GDI | 20.605 | 27.324 | 36.904 | One blit, no source timestamps |
| DXGI | 264.926 | 266.200 | 555.52 | 235.723 / 235.736 |
| WGC | 370.884 | 354.990 | 605.69 | 257.286 / 256.933 |

DXGI used outputs 1 then 0 on adapter 0. Compare DXGI LastPresentTime ticks within QPC and WGC frame timestamps within their own 100 ns domain. Sequential setup contributes to skew. No atomic desktop claim. GDI used SRCCOPY without cursor composition. DXGI did not add a separate pointer. WGC reported supported, cursor disabled and border required. No claim about every hardware cursor or border appearance.

Direct WGC was the only isolated path tested. The final ordinary 800 × 600 window took 343.357 from init to CPU. The three coverage suites verified exclusion of an unrelated occluder, exclusion of a default owned popup, and explicit inclusion of only its overlapping 80 × 120 pixels. Eight corrected resizes passed, including a final 0.820 pool recreation. No grant prompt was needed in these trials. Never route a denial to another backend. Secure desktops, capture exclusions and protected surfaces were left alone.

## 8. Initialization and transfers

Final static p50. Each interval is measured independently. Map includes waiting for the GPU. Submission intervals do not isolate GPU execution.

- GDI DC 0.064, DIB allocation 1.233, BitBlt 19.369, blit through flush 19.399, native to owned bytes 2.842.
- DXGI selection 17.666, D3D11 device 232.627, duplication 0.679, first AcquireNextFrame return 0.599, available to usable texture 6.066, native to CPU 3.568, ReleaseFrame 0.054.
- WGC item 50.421, device and wrapping 248.299, frame pool 0.641, session setup through start 9.189 including StartCapture 0.913, acquisition 6.950, native to CPU 3.825. Device setup reached 828.595 in the slow tail. Earlier to final WGC pre-item medians rose from 10.174 to 36.420, item creation from 9.958 to 50.421. Build and load changed, preventing causal attribution.
- DXGI / WGC staging 0.214 / 0.179, copy submission 0.014 / 0.013, submission through Map 1.749 / 1.943, row packing 1.537 / 1.680. Even eliminating readback leaves the measured device setup cost.

## 9. Overlay comparison

Both subjects independently generated the same frozen background, dimmed unselected RGB by half, drew a white one-pixel inner edge and displayed SIZE / РАЗМЕР with dimensions. Both used an opaque borderless HWND. No capture subject supplied pixels. [Balanced comparison](../../experiments/graphics/evidence/balanced-summary.json) gives request to first changed selection marker in 30 alternating pairs.

| Method | Correctness and maintenance | Min | p50 | p95 | p99* / max | First API return p50 / p95 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Win32 DIB | Exact checks, straightforward CPU composition, full-buffer scaling cost | 39.707 | 45.551 | 49.421 | 50.899 | 33.532 / 36.654 |
| D3D11 flip discard, Present(1) | Exact checks, cached textures, additional COM, swap-chain and recovery work | 306.168 | 327.156 | 361.297 | 370.754 | 311.139 / 346.414 |

DIB won all 60 matched pairs across both batches. [Earlier medians](../../experiments/graphics/evidence/overlay-summary.json) were 45.840 / 315.617. Image generation 3.323 / 3.377, dimming 4.386 / 4.626, window creation 4.805 / 4.720, submission to return 0.976 / 1.644. Flip added device 263.345, chain 3.916 and upload 10.266. The fixed bitmap label does not exercise shaping, accessible controls or scaled vector drawing. Revisit DirectWrite and Direct2D with those workloads. No toolkit comparison or editor decision follows from this fixture.

## 10. Presentation and interaction

Fast trials posted pointer-down immediately after the first reply to the verified process HWND. DIB / flip median API return to trigger 0.260 / 0.298, trigger to receipt 0.092 / 0.195, trigger to updated selection 0.092 / 0.195 and trigger to observed marker 11.744 / 13.095. The selection handler was live. Physical routing, focus and hardware latency were outside the probe.

Separate visual trials held the initial state for a full read. Final primary request to initial marker / end of exact full read was 45.877 / 67.287 for DIB and 305.304 / 325.579 for flip. The last negative sample when present and first matching read bound the observed transition. One pixel cannot certify the entire surface. Across 150 overlay trials, 1,938 input replies and 78 full RGB comparisons passed including seam geometry, duplicate release suppression and right-arrow movement. Escape closed all 150. Preparation precedes ShowWindow, but presentation immediately follows showing. A transient before the first correct sample cannot be excluded. There was no compositor trace or optical scanout measurement.

## 11. Frame pacing and static cost

[Final series](../../experiments/graphics/evidence/final-summary.json), p50 interval per drag, DIB / flip. Visual uses 24 acknowledged moves with marker reads. Pace uses 48 with intermediate reads removed.

| Display | Visual marker spacing | Pace API-return spacing | Visual trigger → state | Visual trigger → marker |
| --- | ---: | ---: | ---: | ---: |
| 144 Hz | 6.726 / 6.994 | 2.255 / 6.947 | 0.053 / 0.071 | 6.694 / 6.967 |
| 75 Hz | 6.983 / 13.332 | 2.100 / 13.332 | 0.048 / 0.061 | 6.958 / 13.215 |
| Span | 7.162 / 7.103 | 3.755 / 6.931 | 0.052 / 0.061 | 6.884 / 6.855 |

Above 1.5 refresh periods, flip had 2/47 paced return gaps per single display and 1/23 visual marker gaps on the left. Other single-display marker series and DIB paced returns had zero. These count long intervals only. GDI reads can outpace scanout. Missed physical refreshes and sustained 144 Hz remain unknown. Reads took several ms and synchronous replies pace the sender.

All 18 half-second static checks saw no added application presents. The final checks showed zero CPU-time delta at counter precision, with nonzero cycle deltas including probes. The message loop blocks between events. These brief checks cannot establish absence of every scheduler wakeup or DWM activity.

## 12. Resource costs

Single final primary diagnostic snapshots after readback or drag. MiB, PSAPI and per-PID GPU Process Memory while the original process lived. Peaks are through observation. CPU is median whole-process kernel plus user ms from the corresponding 30-trial batch, including checks and teardown. Window CPU is omitted for lack of a comparable series.

| Subject | Private WS | Total WS | Commit | Peak WS / commit | Threads / handles | GPU dedicated / shared | CPU ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| GDI | 16.58 | 34.24 | 17.04 | 34.24 / 17.04 | 4 / 83 | unavailable | 46.875 |
| DXGI | 23.83 | 47.82 | 63.17 | 47.82 / 63.18 | 16 / 296 | 15.95 / 8.80 | 296.875 |
| WGC monitor | 24.35 | 55.56 | 64.79 | 55.56 / 64.82 | 21 / 360 | 24.39 / 8.80 | 328.125 |
| WGC window | 12.16 | 43.36 | 50.86 | 43.36 / 50.86 | 21 / 360 | 11.49 / 2.71 | — |
| DIB | 24.65 | 31.66 | 25.11 | 31.66 / 25.11 | 4 / 91 | unavailable | 46.875 |
| Flip | 16.84 | 42.29 | 72.20 | 56.55 / 87.21 | 19 / 330 | 40.38 / 2.65 | 328.125 |

Spanning increased overlay private WS to 48.39 / 21.79 and flip dedicated memory to 73.14. Lower flip private WS coexisted with higher commit and GPU allocations. Do not sum overlapping counters. Basenames, CPU and raw counters remain in diagnostic rows. Snapshotting pauses the diagnostic subject for several ms and can miss transient peaks. Timed comparisons omit these holds. No forced trimming. Fixture, controller and shared OS overhead are outside per-subject totals. GPU engine utilization by process and post-exit retirement remain unverified.

## 13. Cleanup and failure handling

GDI / DXGI / WGC median backend cleanup took 0.494 / 14.965 / 21.187 before final buffer verification and release. DIB / flip cleanup took 4.516 / 23.256 and Escape through observed exit 9.799 / 31.590. The controller checks identities, bounds pipe waits at six seconds, bounds normal exit waits at five seconds and guards the child with a job. Desktop probes restore selected objects and release DCs. Mapped rows are copied before unmap and frame release. WGC removes handlers and closes sessions and pools. Overlay COM resources belong to the window thread.

- Four stale DXGI failures are detailed in section 6. Acquisition has a two-second deadline and a 16-stale-frame cap. Three injected access-loss checks after real acquisition returned 0x887A0026 with release confirmed. Physical device loss, session interruption and topology changes were not induced.
- WGC initially rejected a 736 × 536 content area backed by an 800 × 600 allocation (0x80070057). The correction validates backing extent and pitch and copies only content. The first closure test timed out. Eight later tests confirmed destruction via the controller and IsWindow after waiting about two seconds. **All nine missed timely Closed notification.** Count those eight as successful fallback checks only.
- One early monitor trial and four early dual WGC attempts ended with unexpected EOF and 0xC0000005. The supervisor recorded forced-cleanup flags. Callback lifetime and multithread protection were tightened. Keeping WinRT initialized across both outputs was followed by 5/5 successful targeted pairs and one final success. The association does not establish root cause or long-run stability. No crash dump was collected.
- All 426 subject exits were observed. 421 returned zero, including some failed validations. Row verdicts include pixel and protocol checks. No subject remained at final inspection.

## 14. Load, reproducibility and uncertainty

Each [raw series](../../experiments/graphics/evidence) has a matching `-summary.json`. Attempts below include every outlier. Success includes three injected-error checks. Error and timeout columns count scenario outcomes. Host busy includes subject, controller, fixture and unrelated activity across the batch.

| Run | Attempts | OK | Errors | Timeouts | Busy % |
| --- | ---: | ---: | ---: | ---: | ---: |
| smoke | 23 | 19 | 3 | 1 | 31.46 |
| overlay | 60 | 60 | 0 | 0 | 34.00 |
| recovery | 12 | 9 | 3 | 0 | 25.18 |
| recheck | 12 | 12 | 0 | 0 | 14.49 |
| extended | 31 | 30 | 1 | 0 | 21.56 |
| capture | 90 | 90 | 0 | 0 | 24.26 |
| pair | 3 | 0 | 3 | 0 | 21.79 |
| apartment | 5 | 5 | 0 | 0 | 28.53 |
| final | 31 | 31 | 0 | 0 | 33.36 |
| balanced | 60 | 60 | 0 | 0 | 33.07 |
| control | 9 | 9 | 0 | 0 | 41.49 |
| replicate | 90 | 90 | 0 | 0 | 30.35 |
| Total | 426 | 415 | 10 | 1 | — |

Loaded desktop observations. Spot samples showed 15–33% global GPU and zero total physical disk queue. Short spikes remain possible. Builds and measured batches ran serially. The lightweight prebuilt smoke used a clear slot. BuildMgr managed subsequent benchmark batches. Some earlier runs reported Conservative despite the Balanced request. The final comparison uses the Balanced repeats. No changes to system settings.

Fresh processes with a primed executable read for SHA-256, unknown dependency and driver cache states. No true cold-cache claim. Frame copies, QPC and JSON markers, scheduling, DWM, GDI visibility reads and pipe replies affect timings. CPU counters are coarse. No correction was subtracted. Only successes contribute to distributions. Do not pool diagnostic, corrected and earlier builds. Hash prefixes identify capture smoke `e21a48768a`, recovery `add2f05d06`, main `be5e941c84` and final `0b49ae5463`. The first two intermediate revisions lack independent source commits. Overlay stayed `9219615b22`.

## 15. Startup outliers

The first observed launch of each of the five images reached main after about 539, 487, 620, 548 and 488 ms in run order. Corresponding outer Popen intervals were 526, 473, 611, 540 and 480 ms. Subsequent launch brackets were under 19 ms. The stalls preceded instrumented graphics work. No ETW attribution to storage, security or loader behavior. They warrant a first-use stratum in future tests, without changing the repeated-run ranking. Phase 1.1's 745 and 8,867 ms outliers, cold-cache uncertainty, ntdll-associated threads around 300/600 seconds, background compilation and byte-identical rebuild question remain unresolved.

## 16. Linux implications

The byte oracle, checked row packing, selection rectangles, editor operations and statistical approach can transfer. Win32 HWND/DC behavior, DXGI output identity, WGC permissions, COM lifetime and D3D texture ownership cannot be presumed on Linux. Keep extent, stride, orientation, color metadata, scale, origin and ownership explicit. Borrowed GPU frames need a bounded copy or retained lifetime. Re-evaluate [Wayland and X11](LINUX_PLATFORM.md) separately, including portal grants, PipeWire stream geometry, cursor metadata, compositor placement, X11 visibility and potential shared editor logic. Neither exact SDR nor arbitrary desktop positioning follows from this experiment. No common backend or crate boundary selected.

## 17. Tests and verification

Formatting, frozen release compilation, Clippy with warnings denied, eight Rust tests and four Python tests passed. Rechecked five capture tests after the final lifetime change. Exercises included stale content, bounds, geometry, seam and labels, order, timeouts, integrated native controller/subject runs, registration-free cancellation and error paths. [Independent review](../../experiments/graphics/evidence/REVIEW.md) checked unique identities, non-overlap, counts and 470 metric sets. Lead replay reproduced all 12 complete summaries. No pixels were serialized, so offline replay verifies recorded decisions only. No native HDR, rotation, mixed-DPI, second adapter or restricted-session evidence. No network functionality, persistent integration or setting changes introduced.

Selected BuildMgr times in seconds. Managed includes child work. Cargo elapsed is nested. Dash means inapplicable or unavailable.

| Stage | Queue | Admission | Managed | Cargo elapsed |
| --- | ---: | ---: | ---: | ---: |
| Overlay release | 149.185 | 1.525 | 10.45 | 10.00 |
| Final capture release | 0.004 | 0.767 | 2.07 | 2.01 |
| Final capture tests | 0.004 | 0.770 | 3.01 | 0.96 |
| Final all-target Clippy | 0.005 | 0.765 | 0.73 | 0.57 |
| Earlier overlay | 0.004 | 0.769 | 21.00 | — |
| Earlier capture | 0.004 | 0.771 | 28.67 | — |
| Final extended | 0.004 | 0.759 | 24.14 | — |
| Balanced overlay | 0.004 | 0.764 | ~21 estimated | — |
| Capture replication | 0.004 | 0.765 | 32.07 | — |

Early wait was roughly 34 minutes combined, split unavailable. Initial library managed runtime 41.83 s. A missing copy argument and a typed-slice lint were corrected before qualification. No complete compiler-only breakdown for intermediate iterations.

## 18. Conditional Phase 1.3 shortlist

Use **GDI + DIB** for the first visible SDR path. Require a fully correct initial desktop and immediate tested interaction on one timeline. Preserve direct WGC as an isolation-specific option after closure and reliability checks. No second general challenger justified. Reopen GPU comparison if a concrete shared-device workload avoids the measured setup or sustained composition becomes limiting. No fallback on denial. P1-E/F, the reference comparison and production development await approval.

## 19. Open decisions

How much time remains after real capture and presentation on the same timeline? Can first-use delays and transient visibility be bounded? Can WGC reliably terminate on target loss? What happens on other drivers, HDR and mixed scale? Keep [architecture proposals](../adr/README.md), process lifetime, editor framework and minimum Windows build open. Approximately zero idle CPU, zero unnecessary periodic wakeups and no continuous idle capture or static rendering remain required.

## 20. Engineering choices without separate owner direction

The team chose a standalone locked package, synthetic indexed step transitions, strict RGB with reserved X ignored, posted local input, desktop sample bounds, single-host replication and bounded diagnostic suites. We retained failure evidence, used a conservative target-destruction check and declined wider toolkit trials given the measured startup gap. These choices constrain interpretation to the tested workloads.

## 21. Local commits

- `922a9b398627178cd97fbbacf7914f61bf8edd55` implements the isolated experiments and observers.
- `9fb4af1d873894e6de6a12996b13b2f553c6916c` extends WinRT lifetime across paired captures.
- `3c03167e820dc2c90ceda7161a51d701d9f7701a` records evidence, review, reproduction and proposed decisions.
- Resolve the report's own commit with `git log -1 --format=%H -- docs/research/PHASE_1_2_REPORT.md` from the review checkout. No push.
