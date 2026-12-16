# Phase 1.3 · Integrated region capture and operating modes

## 1. Executive summary

A single request now freezes the visible SDR desktop, takes real pointer and keyboard input, and verifies a crop entirely in memory. The separate optional listener stayed below **1 MiB in all 602 settled samples** before and after 100 real requests. **Both latency objectives were missed in the measured workflows.** Even the earliest initial submission in the alternating mode study took over 110 ms. No cold-cache qualification or percentage-based release threshold follows.

| Objective | Finding |
| --- | --- |
| Frozen source, seam, dimensions, confirmation and cancellation | Verified on this dual-SDR fixture with controlled native input |
| Correct first physical frame, physical input and scanout | Unverified. Desktop reads and injected input bound observable interaction |
| ≤50 ms and ≤16.7 ms activation | Missed on loaded repeated launches. True cold remains unverified |
| Mode A memory after capture | Verified for this listener lifetime, 568–588 KiB after stress |
| Mode B exit | No survivors. Autonomous cleanup only partially verified because one timed-out launch required intervention |
| Idle CPU and unnecessary wakeups | Consistent with approximately zero CPU at the sampled resolution. Wakeup attribution incomplete |
| Production, editor and other platforms | Not applicable to this phase |

## 2. Engineering assignments

The lead verified clean `main` at `15f2702`, reviewed the [prior component evidence](PHASE_1_2_REPORT.md) and [listener baseline](PHASE_1_1_REPORT.md), and defined one signed desktop extent, immutable BGRX source, image-local rectangle, QPC record and launch protocol. Three specialist slots ran concurrently. D took the slot released by A.

- A (`image`) implemented GDI ownership, bounds and crop verification.
- B (`interaction`) owned the native popup, composition, pointer capture, repaint and keyboard logic.
- C (`resident`) implemented the waiting listener and independently reviewed lifetime counters.
- D (`reference`) implemented the SendInput helpers, external paired probes and independent [audit](../../experiments/region/evidence/REVIEW.md).
- The lead implemented integration, exclusion of overlapping sessions, synthetic verification, observation, lifecycle and resource driver, analysis, review and corrections. Only the lead launched builds and desktop tests.

## 3. Experimental structure and host

[Standalone package](../../experiments/region/README.md) using standard Rust, frozen windows-sys 0.61.2 and serde_json 1.0.157. Worker and listener share a directory. Only the worker uses JSON serialization. The observer reuses the unchanged Phase 1.1 QPC, job guard and counter code and Phase 1.2 NumPy scene, display enumeration and desktop reads. No production workspace.

- Worker — `.\experiments\region\target\release\region.exe`
- Listener — `.\experiments\region\target\release\region-listener.exe`

Non-elevated Windows 11 x64, locally reported 26H2 build 26300.10251, six-core x64 CPU, 12 logical CPUs, 16 GiB, discrete NVIDIA GPU. HDD and SSD. Windows release channel and minimum supported build remain undecided. Release profile on MSVC x64, Rust/Cargo 1.100.1, CPython 3.15.2 and NumPy 2.5.5. Profile and binary identity matter more than nominal build names. No byte-identical rebuild claim.

## 4. Owner trial

From the repository root in PowerShell choose either command.

```powershell
& .\experiments\region\target\release\region.exe
& .\experiments\region\target\release\region-listener.exe
```

Direct launch freezes both displays immediately. In temporary listener mode press **Ctrl+Alt+F8**. Left-drag, release, optionally nudge with arrows and press **Enter** to verify and discard. **Escape** cancels. **Ctrl+Alt+F9** unregisters and quits the listener. No install or observer required. The experiment intentionally provides no saved result. For a quick manual check, try a reverse seam drag, one-pixel click, focus switch, repeat activation while busy and quit during a selection.

## 5. Integrated baseline

The [initial checks](../../experiments/region/evidence/base.jsonl) launched the complete copied path first. A session-local mutex rejects overlap before desktop capture. PMv2 enumeration checks bounds and disjoint monitor area. BitBlt writes one top-down DIB, then GdiFlush, DC restoration and topology recheck precede access. The baseline copies the full source into Rust storage, computes a dim background and clones the full composition surface. Each selection update restores the full background. The same worker creates and services the HWND, then closes it and checks the chosen crop row by row. No recapture, pixel IPC or output service.

The first four controls passed. They include expensive full-frame comparisons before input. Use the rotating [screen series](../../experiments/region/evidence/screen.jsonl) for latency instead. A 3840 × 1080 frame occupies 16,588,800 bytes. All measurements here use one request timeline. No Phase 1.2 medians were added.

## 6. Optimization

Three variants ran in rotating triples against the same geometry, binary and edge probe. All 90 passed. Values in ms are nearest-rank p50 unless specified. The background interval includes label preparation. Response spans launch to an externally observed selection edge.

| Variant, 30 each | Freeze transfer | Background after dim | Down → changed return | Response min / p50 / p95 / p99* / max |
| --- | ---: | ---: | ---: | --- |
| Full copies | 11.55 | 11.06 | 4.94 | 164.83 / 210.94 / 968.00 / 1212.53 / 1212.53 |
| Copied source, redraw previous selection only | 12.08 | 0.10 | 2.46 | 142.27 / 212.44 / 514.58 / 567.11 / 567.11 |
| Direct source DIB and partial recomposition | 0.01 | 0.09 | 2.63 | 123.78 / 190.63 / 671.09 / 1062.52 / 1062.52 |

Retain the direct path. It owns the detached bitmap until the last immutable borrow ends, drops a full-frame transfer, and needs only one additional display buffer. The earlier selection alone needs re-dimming, followed by the new selection and label. Presentation still uploads the whole frame. Changed-frame return improved in all 30 triples for both reduced-composition variants. The direct path won **19/30** overall with paired median saving 13.85 ms, range −894.97 to +1014.00. CPU busy was 96.08%. The intermediate path alone did not improve the overall median. These data support less copying and lower memory, with substantial uncertainty for user-visible savings.

## 7. End-to-end results by mode

[Initial mode rows](../../experiments/region/evidence/modes.jsonl) and [continuation](../../experiments/region/evidence/continuation.jsonl) cover one schedule, alternating order across 30 pairs. The listener stayed registered but uninvolved during B in this study. Separate B-only runs establish exit in isolation. All samples came from loaded sessions, with host busy 97.88% and 95.22% across the two segments. Fresh processes, SHA-256 file read before the series, repeated file use, driver and system cache state unknown.

| Mode | Attempts / OK / errors / timeouts | A → S p50 | A → sampled V p50 | A → observed response min / p50 / p95 / p99* / max | ≤50 / ≤16.7 |
| --- | --- | ---: | ---: | --- | --- |
| A · hotkey + new worker | 30 / 30 / 0 / 0 | 140.89 | 162.04 | 135.83 / 178.29 / 621.08 / 940.66 / 940.66 | 0/30 and 0/30 |
| B · direct worker | 30 / 28 / 1 / 1 | 159.62 | 176.13 | 144.61 / 195.28 / 565.71 / 1539.06 / 1539.06 | 0/30 and 0/30 |
| A · separate stress | 100 / 100 / 0 / 0 | 118.44 | 137.18 | 119.27 / 151.62 / 222.69 / 714.90 / 951.51 | 0/100 and 0/100 |

A beat B in only 11/28 complete pairs. Paired median B minus A was −5.58 ms. Missing pairs and outliers make the separate medians poor evidence of a mode advantage. No speed winner. Confirmation to verified crop p50 was 30.60 / 31.60 ms for A / B, including window teardown. Final input to observed exit was 61.75 / 61.42 with post-action verification. The one [ordinary shell](../../experiments/region/evidence/shell.jsonl) invocation took 166.24 through ShellExecuteExW, 366.90 to sampled visibility and 382.79 to response. Single diagnostic only.

The mode study's median BitBlt cost was 52.44 / 49.90 ms, show through submission 37.72 / 38.76, and launch wrapper 7.39 / 8.34. These overlap other markers and cannot be summed. Even the separate stress median reached flushed pixels only at 72.27 ms. Eliminating the measured normal process launch alone would leave the capture and show bottlenecks.

## 8. First use and attribution

| Condition | Launch wrapper | Main or listener registration |
| --- | ---: | ---: |
| H worker first observed | 788.99 | main 807.43 |
| Next three H launches | 5.23–6.78 | main 15.86–16.75 |
| First temporary listener copy, missing-worker test | 939.48 | registered 953.63 |
| First listener from release path | 422.68 | registered 440.38 |
| First identical worker copy on the temporary volume | 878.63 | main 901.57 |

[Storage diagnostic](../../experiments/region/evidence/storage.jsonl) used five alternating pairs with equal SHA-256 and 90.05% busy. Subsequent four SSD launches reached main in 21.52–39.24 ms. Five HDD launches ranged 20.00–72.28 ms. No compelling storage preference. Retain every outlier. A repeated B launch at sequence 55 took 1119.70 to main despite an 11.38 wrapper, and 1539.06 to response. Stress sequence 35 took 370.07 to main with a 7.04 wrapper. These differ from the first-launch pattern.

The [previous](PHASE_1_1_REPORT.md) 745 / 8867 ms stalls and [component](PHASE_1_2_REPORT.md) 487–620 ms first uses remain unexplained. WPR was installed. No privileged attribution trace was collected. Neither Popen, system load nor the observed volume identifies a cause. No cache purge or settings changes. A bounded follow-up would correlate process creation, image loads, file I/O and scheduling on a quiet machine with permission for appropriate tracing.

## 9. Visibility and input

QPC at 10 MHz. A immediately precedes launch, or H at SendInput. Instrumented worker launches generally have an API bracket, actual PID and creation FILETIME. FILETIME is an identity and lifetime check, not an exact QPC process-start event. Child main, discovery, DIB allocation and initialization, BitBlt, flush, retained F, transfers, dim, create, show, submission S, return, focus, input, confirm, crop C, cleanup and external exit Z are separately recorded. Probe-only validation precedes cleanup and output. It does not delay initial interaction.

The brushless window has a composed image before show. It presents immediately afterward. Foreground, hit-test and scan-line reads check the indexed dim state on both outputs. A changed white edge at the injected point bounds successful selection. Full diagnostic reads include dimensions. The last negative sample where available and first match bracket only the observed state. Marker reads can miss transients. True first R, physical input, scanout and a totally flash-free first frame remain unknown. No optical or compositor trace. Response is a conservative external bound. Since even S was late, these misses cannot be explained solely by observer delay.

The ordinary fast probe acts on matching desktop samples. Early probes inject at observed foreground and correct hit test, without waiting for any child message. In 18/20 early mode trials and all 25 early stress trials the down began before the first API return. All produced a changed edge. The worker checks focus and pointer capture, blocks on GetMessage, suppresses identical states and repaints invalidations. No hooks or shell changes.

## 10. Geometry and fidelity

Both displays were unrotated 1920 × 1080 SDR at 96 DPI, adapter [0,57466]. Primary at (0,0) 144.001 Hz, left at (−1920,0) 74.973 Hz. Positive extents, checked area, up to 32 outputs and 64 Mi pixels. Gaps and overlapping outputs fail closed. Local mouse positions are clipped and transformed into half-open image coordinates. The [checks](../../experiments/region/evidence/check.jsonl) included [1919,199,1920,200) for a one-pixel selection and [1743,250,2131,582) for a reverse seam drag. The overlay label and border never enter the crop.

Indexed B,G encode low x,y and R encodes the index plus horizontal block and 17 times vertical block. Require exact RGB, ignore reserved X. The observer checks all source pixels before launch and expected dimmed markers afterward. The worker verifies the internal pattern after interaction and independently checks the crop. A change behind the open overlay preserved the prior crop. An opaque 320 × 160 WS_EX_LAYERED fixture with alpha 255 matched with SRCCOPY alone and with CAPTUREBLT in both controls. Retain CAPTUREBLT for visible layered windows. Translucency and other composition paths remain open.

## 11. CPU and memory

Ten stress snapshots, every tenth request during selection. All sampled requests were confirmation cases. Median worker private WS 32.82 MiB, total WS 43.04 MiB, private commit 33.33 MiB, four threads and 146 handles. Maximum observed lifetime peak through sampling was 56.54 MiB WS and 33.34 MiB commit. Median worker CPU time across 100 workers was 109.375 ms including final verification. CPU is summed thread time, not elapsed time.

Listener and worker were sampled sequentially over 12.81–28.69 ms. Maximum approximate combined private WS 35,033,088 bytes, summed WS 50,806,784 and private commit 35,913,728. Total WS can count shared pages twice. Private Bytes and private commit denote the same counter. These snapshots miss brief peaks and later teardown allocations. The listener showed 600 KiB, three threads and 60 handles in all ten active samples. GPU PID allocations were unavailable. Do not infer zero. The OS, DWM and harness are outside the subject totals.

## 12. Post-work idle

[Qualification series](../../experiments/region/evidence/qualify.jsonl) with a single listener identity. Two independent private-resident counter paths agreed for all 602 observations. The same process remained alive between samples.

| Metric | Registered idle | After 50 confirms and 50 cancels |
| --- | ---: | ---: |
| Settle / observation seconds | 30.0003 / 300.0057 | 30.0004 / 300.0053 |
| Samples ≤1,048,576 bytes | 301/301 | 301/301 |
| Private WS KiB min / p50 / p95 / p99 / max | 508 / 508 / 528 / 528 / 528 | 568 / 568 / 588 / 588 / 588 |
| Handles / threads | 53 / 1–2 | 58 / 1–2 |
| Recorded CPU ms / cycles added | 0 / 722,584 | 15.625 / 952,695 |
| Host busy | 57.42% | 73.27% |

Post-stress CPU was 0.00521% of one logical CPU. Scheduled at 1 Hz with catch-up, maximum inter-start gaps 2.06 / 2.53 seconds. One observation took 1.62 seconds. These are sampled bounds. Five extra handles and 60 KiB remained relative to initial idle. No increasing trend in the ten active samples. Attribution and long-session leakage remain open. Thread-start module mapping showed an extra ntdll.dll thread around ages 300.32 and 600.70 seconds, absent again by 670.72. No causal stack. Zero measured CPU ticks cannot establish zero activity.

## 13. Cleanup and operating modes

[Resident smoke](../../experiments/region/evidence/resident.jsonl) demonstrated binding conflict 1409, missing sibling failure, busy rejection, controlled worker termination code 43 and subsequent successful confirmation. The listener waits on its message queue and a maximum of one worker handle. A fixed sibling path excludes final-file reparse points. Keep the installation directory trusted. WM_QUIT unregisters and releases the listener. The active F9 test closed the live worker and listener. The direct path needs neither listener nor Python. A no-argument trial succeeded, and a competing direct launch returned busy.

Mode B sequence 11 stopped before dispatch because the synthetic desktop was not fully matched. Sequence 23 returned from Popen but never yielded foreground or a result within the observation deadlines. The guard killed the owned subject after roughly 10 seconds. Attribution is unknown. All other mode trials completed. Keep this failure in the denominator. The controller also tested real focus transfer, ordinary WM_CLOSE, injected WM_DISPLAYCHANGE and WM_CANCELMODE during a drag. These last messages simulate cancellation paths. Hardware topology changes and actual external pointer-capture theft were not reproduced.

## 14. Windows Snipping Tool pilot

Microsoft.ScreenSketch 11.2609.15.0 on the same host. A SnippingTool process with no visible main window was observed before the first stratum, two before the second. Prior user activation, internal state, default preferences and cache residency are unknown. No reference settings changed. Each pair used the same indexed scene and physical rectangle (348,455) to (923,825) on the primary. Alternate order, SendInput Ctrl+Alt+F8 versus Win+Shift+S, desktop reads across the seam, Escape while held and verification of restored markers before release. Both applications were judged externally.

The common endpoint required four exterior points still dim and two interior points exactly restored. The reference dim test allowed a black blend retaining 10–96% with four RGB levels of tolerance. Kirizen used exact half channels. Visibility was sampled in every attempt. Times are median [min, max] in ms. The two rows per application reflect different probe schedules.

| Study | Application | H → dim | H → verified drag | Passes |
| --- | --- | --- | --- | --- |
| [Immediate](../../experiments/region/evidence/pilot.jsonl) | Kirizen | 207.57 [182.00, 239.13] | 236.40 [208.28, 271.42] | 3/3 |
| Immediate | Snipping Tool | 988.49 [576.46, 1140.61] | no strict match | 0/3 |
| [Staged](../../experiments/region/evidence/pilot2.jsonl) | Kirizen | 163.64 [140.82, 327.59] | 318.53 [222.50, 388.82] | 7/7 |
| Staged | Snipping Tool | 448.79 [392.03, 682.48] | 557.73 [535.25, 659.54] | 5/7 |

The first three pairs used 0/4/8 ms post-dim delays with one move. Three failed reference checks stopped the series. In the remaining seven pairs both subjects used prepositioning, 0/10/20/40/80/120/160 ms offsets and three moves with nominal 12 ms gaps. Pairs 3 and 4 timed out with both interior samples within two levels but neither exact. These could be rendering differences. They do not prove lost clicks. The five matched successes yielded 318.53 [237.44, 387.62] versus 557.73 [535.25, 659.54]. The probes include deliberate drag spacing, scheduling and readback. **No defensible general speedup** given the five unmatched attempts, changing probe method, background load and unknown reference state.

## 15. Limitations

All desktop series were loaded observations. The main batches spanned 60–98% system CPU busy including harness time. The observer log records global GPU and disk spot samples, which miss spikes. No quiet-host, true cold-cache or boot result. System memory and disk pressure triggered BuildMgr throttling. Small-sample p99* is descriptive. Success distributions exclude failures, which remain in the attempt counts. Percentile differences do not estimate paired savings. Timed checks are instrumented. No guessed overhead was subtracted. External reads share GDI with capture and can perturb pacing. The probe verifies the source after interaction and adds cleanup cost. No-argument smoke tests provide limited comparison only.

HDR, mixed DPI, rotation, other adapters, real device or capture loss, session interruption, hardware mouse input and protected sources remain unverified. Only run this SDR experiment on suitable desktops. It does not negotiate HDR. Geometry changes cancel the session when detected. No denied access fallback. GDI covers visible content only. WGC retains its [earlier access violations and missed close events](PHASE_1_2_REPORT.md). Keep window isolation conditional. An already authorized standard desktop does not prove availability on restricted sessions.

## 16. Architecture proposals

The [decision backlog](../adr/README.md) remains Proposed. Continue visible SDR BitBlt with CAPTUREBLT, an immutable detached DIB and a separately composed Win32 overlay. Preserve explicit signed origin and image-local half-open selection. Copy only the verified region for longer-lived use. Mode B should continue with a single request process. Mode A can use that same binary plus a minimal separate listener for event-driven completion and fault isolation. Keep trusted placement and lifetime checks. A local name collision can deny launch. A named mutex is not authentication.

No image IPC, async framework, new rendering stack or additional dispatch variant is justified here. The dominant repeat costs lie inside capture and showing the window. A retained listener is useful for hotkeys, without a demonstrated latency advantage. Investigate preload only if follow-up measurements isolate enough safe, repeatable setup to close a material part of the gap and support its idle and recovery costs. No Mode C implementation, approval or weaker threshold. Keep 50 and 16.7 ms unchanged.

## 17. Linux implications

Reuse checked row math, selection, crop verification and separation between source and UI chrome where valuable to a future editor. The detached bitmap, foreground rules, output origins, hotkey grant and message wait are Windows-specific. Wayland capture requires compositor-authorized sources and may allow selection only inside an application window. Account for user grant time and stream scale explicitly. X11 visibility and global bindings have separate limits. Clipboard ownership may require a persistent peer after exit. No clipboard payload was published here. Linux RSS is not Windows private WS. No portability framework or Linux implementation.

## 18. Verification and reproducibility

See the [instructions](../../experiments/region/README.md), [raw files](../../experiments/region/evidence) and [nearest-rank summary](../../experiments/region/evidence/summary.json). The 11 main studies on worker `2aa2626c37` and listener `0ba3303d67` yielded 306 trial rows. 299 passed including the expected termination exercise, one failed fixture validation and six timed out. Independent replay checked 224 distributions, identities, crops and ordering. The 291 instrumented worker trial results recorded zero source mismatches. All 143 recorded crops and fourteen initial and fourteen selected full-frame comparisons matched. The program stores no image or clipboard data. Output files include numeric evidence, module basenames and synthetic coordinates only.

PE inspection found GDI32 and DWMAPI direct imports on the worker only. User32 also loaded GDI modules in the listener. Neither executable imported DXGI, D3D, WGC, codecs or a networking stack. Verified by source inspection and loaded-module samples within observation limits. No global setting, persistent binding, installation or registry change. No unrelated process terminated. Prior packages and reports unchanged.

BuildMgr seconds below separate FIFO, admission and managed duration including children. Cargo elapsed is nested. Jobs requested Balanced. The first Clippy pass ran under manager-reported Conservative with low headroom. It identified a constant chunk-size lint. The final edit uses fixed-size label rows. Release tests passed all six Rust cases. Three Python offline tests, formatting and corrected Clippy with warnings denied passed. Benchmarks used one managed Python controller at a time, with manager containment and unverified internal worker limits.

| Stage | Queue | Admission | Managed | Cargo elapsed |
| --- | ---: | ---: | ---: | ---: |
| Listener build | 209.227 | 0.763 | 26.63 | 26.51 |
| Both binaries | 0.011 | 0.818 | 4.07 | 3.33 |
| Baseline | 380.429 | 0.768 | 6.25 | — |
| Direct checks | 175.448 | 1.538 | 13.60 | — |
| Resident checks | 77.921 | 0.762 | 6.60 | — |
| Idle and stress | 320.690 | 0.788 | 717.19 | — |
| Comparisons until fixture stop | 80.701 | 0.806 | 94.17 | — |
| Remaining mode schedule | 0.013 | 0.803 | 51.62 | — |
| Shell and active quit | 0.023 | 0.798 | 5.54 | — |
| First reference segment | 0.013 | 1.538 | 15.13 | — |
| Reference continuation | 558.906 | 0.797 | 17.44 | — |
| Clippy with lint | 0.008 | 0.783 | 55.98 | unknown |
| Clippy corrected | 102.295 | 0.770 | 2.44 | 2.16 |
| Unit tests | 0.007 | 0.770 | 8.53 | 3.33 |
| Final release rebuild | 536.581 | 0.780 | 6.04 | 4.83 |
| Final direct checks | 103.492 | 0.776 | 13.08 | — |
| Guarded follow-up | 137.960 | 0.784 | 1.47 | — |

The final local worker `2d7298b1e4` reached main on first launch in 617.59 ms, with 603.42 in Popen. [Final checks](../../experiments/region/evidence/final.jsonl) passed 13/15 including seven exact crops and eight pairs of full reads. The duplicate request was refused as intended, but the observer detected held input before completing that interaction and the no-argument check. Both workers exited. A [follow-up](../../experiments/region/evidence/last.jsonl) stopped before launch on held input. The preceding synthetic drag logged button-up. Windows subsequently reported the left button held. Its origin was unclear, so the observer did not force a release. The driver now checks for an idle desktop and held buttons before starting and stops immediately on interference. Final no-argument confirmation and a new long listener run with the label-only rebuild remain unverified. Listener image unchanged.

All 13 files replayed against 284 distributions. Total **322 trial rows, 312 successful, four errors and six timeouts**. All observed Kirizen processes terminated. The earliest submission across 305 instrumented trial results was 89.44 ms. Back-to-back external QPC samples took median 1.9 µs in 390 pairs. Final matching edge reads in stress took median 7.19 ms, range 3.88–21.96. Global GPU spot readings ranged 17–38%, physical disk queue 0–59. The power scheme was Balanced. No background workload correction or exclusion.

## 19. Engineering choices

The team chose a rectangular, contiguous virtual desktop, strict SDR fixture, fixed bilingual label, Enter confirmation, two temporary chords and a session-local overlap guard. The serial comparison used the same binary with controlled copy flags. Probe modes and full-frame diagnostics stayed separate. We retained the strict reference criterion after misses and changed the motion schedule only for the remaining pairs. The held-input guard takes priority over completing any one injected trial.

## 20. Proposed Phase 2 scope

After separate approval, start with checked SDR image ownership and crop tests. Keep the experimental binaries as regression controls. Before promoting a capture path, investigate the timed-out launch, reproduce the transfer and first-show timings on a quiet machine, validate real mixed DPI and display changes, examine the five residual handles and test denial behavior. Keep per-source selection, HDR conversion, WGC reliability, Linux integration, editor toolkits, recording, OCR, installer, updates and minimum Windows release open. No Phase 2 work or production approval is implied.

## 21. Local commits

- `41fd6afad61797d484fbfbd560dc14f177b4226c` — integrated worker and temporary listener used in the main studies
- `6148959889e2a65669514c35e7c74002ce4e6264` — typed label rows used for the final release check
- `7838aebee4a675b462b329d1b3e74d9f81b3707e` — measurement, reference, analysis and replay tools
- `1855b816e0a7876bd14548e39fb92f808921dabd` — sanitized evidence and independent review

Resolve the report commit locally with `git log -1 --format=%H -- docs/research/PHASE_1_3_REPORT.md`. No push.
