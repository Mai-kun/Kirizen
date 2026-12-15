# Phase 1.1 · Windows startup and resident listener qualification

16 December 2026 · P1-A and P1-B only · [Reproduce the probes](../../experiments/phase1/README.md) · [Independent review](../../experiments/phase1/evidence/REVIEW.md)

## 1. Executive summary

**The listener reached the 1 MiB Private Working Set research target.** A normal Rust `std` listener with one blocking message loop used 500–516 KiB of private working set in two five-minute idle intervals. The highest sampled private WS was 588 KiB in the short smoke run. This qualifies the measured no-op case only. Real capture cleanup remains open.

Fresh warm processes reached the child signal marker in about 10 ms at the median in the main comparison. Launch and pre-main work dominated. Two initial launches took 0.745 s and 8.867 s, with almost all the delay inside the launch call. Their cause remains unknown. **Neither the 50 ms nor 16.7 ms interactive-overlay objective can be verified by P1-A or P1-B.**

## 2. Engineering assignments

Three Codex specialists worked concurrently in a shared checkout with separate file ownership. We agreed on QPC ticks, PID plus creation time, a startup pipe record, listener control messages, external observation and JSON Lines before implementation.

- `startup` implemented P1-A in Rust and Python and independently recalculated the 308 launches in the first two batches.
- `listener` implemented the Rust message loop, tests and Python control driver and reviewed both listener runs.
- `observer` implemented external counter collection, analysis and tests, then independently reviewed both sets of raw evidence before qualification.

The lead owned integration, build configuration, external job cleanup, page attribution, clock correlation, offline replay checks, serialized execution, PE inspection, interpretation and documentation.

## 3. Repository and host

Started on clean `main` at `df8ade3`. The Phase 0 and 0.1 reports remain historical. Local validation used a standard interactive account.

| Item | Observed configuration |
| --- | --- |
| Windows | Windows 11 Pro x86-64, 26H2 build 26300.9974, ge_release. The exact build appears in [Microsoft's General Availability Channel table](https://learn.microsoft.com/en-us/windows/release-health/windows11-release-information) for 10 November 2026, KB5132061. Local flight settings did not establish enrollment. |
| Hardware | six-core x64 CPU, 6 cores / 12 logical CPUs, 16 GiB RAM, 4 KiB pages, Balanced power. discrete NVIDIA GPU. |
| Desktop | Primary 1920 × 1080 at 144 Hz. [Phase 0 inventory](PHASE_0_REPORT.md) also recorded a left 1080p output at 74.973 Hz, both 100% SDR. No fresh secondary DPI/HDR validation or display timing in these headless tests. |
| Storage | NTFS project volume, SATA HDD, release directory. NTFS temporary volume, SATA SSD, private temporary staging directory. |
| Tools | rustc 1.100.1 (20ddd0171), LLVM 23.1.5, Cargo 1.100.1 (3acc79c0c), x86_64-pc-windows-msvc, MSVC 14.44.35207, dumpbin 14.44.35230.0, SDK 10.0.26100.0, 64-bit CPython 3.15.2. |
| Profiling | WPR 10.0.26100.9818 available and inactive at inspection. Kernel Process provider, logman, tracerpt, typeperf and PerfMon memory counters available. WPA, xperf and VMMap absent from checked locations. |

No elevation or Performance Log Users membership. We avoided a machine-wide recording given [ETW permissions](https://learn.microsoft.com/en-us/windows/win32/api/evntrace/nf-evntrace-starttracew) and unrelated trace contents. This limits attribution. Windows 11 25H2 build 26200 remains a [proposed floor](WINDOWS_11_REVISION.md), untested here. Neither probe checks release versions.

## 4. Experimental structure

One unpublished [package](../../experiments/phase1/Cargo.toml) with two independent GUI-subsystem PE files, edition 2024, default Cargo release profile, no custom runtime, linker flags or allocator. The frozen lock pins windows-sys 0.61.2 and windows-link 0.2.1. The Python standard-library observer is external measurement equipment. Each subject has exactly one process, no helper and no child launches, so its counters are also the full application aggregate for that run.

| Image | Bytes | Import and module findings |
| --- | ---: | --- |
| [startup.exe](../../experiments/phase1/evidence/startup-pe.txt) | 123,904 | Kernel, NT, synchronization and CRT imports. Held sample loaded self, kernel32, KernelBase, ntdll, ucrtbase and VCRUNTIME140. |
| [listener.exe](../../experiments/phase1/evidence/listener-pe.txt) | 144,896 | Adds USER32 imports for queue and hotkeys. Samples also show win32u, IMM32, GDI32, gdi32full and msvcp_win. No drawing or graphics device creation. |

Smoke samples additionally included apphelp.dll. The linked PE excerpts give both build hashes and symbol lists. Neither probe loads image codecs, capture libraries, networking engines or a UI framework in the inspected snapshots. Transient loads between samples remain unobserved.

## 5. P1-A method and result

The parent marks request before Popen setup and brackets CPython's CreateProcess wrapper. The first Rust main operation samples QPC. The next child marker precedes a synchronous 24-byte pipe write of entry, PID and ready ticks. The observer separately records read and exit confirmation. It checks the original process handle and PID against the payload and [creation and exit FILETIMEs](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes). No window or user input path exists.

[Finalist batch](../../experiments/phase1/evidence/paired-summary.json), 120 warm pairs. All times in ms. QPC frequency was 10,000,000 Hz. Medians of different intervals need not add.

| Interval | HDD p50 | HDD p95 | SSD p50 | SSD p95 |
| --- | ---: | ---: | ---: | ---: |
| Request to launch wrapper | 0.1824 | 0.4599 | 0.1736 | 0.3820 |
| Request to OS creation estimate | 0.8695 | 1.6727 | 0.9327 | 2.0911 |
| Launch wrapper | 5.4355 | 8.3761 | 5.2908 | 8.7077 |
| Wrapper return to main | 4.5178 | 10.4585 | 4.3931 | 12.4510 |
| Request to main | 9.8592 | 17.4263 | 10.0449 | 21.2923 |
| Main to child marker | 0.0012 | 0.0023 | 0.0012 | 0.0022 |
| Child marker to observer receipt | 0.0600 | 0.0806 | 0.0598 | 0.0993 |
| Request to receipt | 9.9196 | 17.4856 | 10.1119 | 21.3769 |
| Request to observed exit | 12.7848 | 26.7925 | 12.7695 | 30.9745 |

For both warm groups the reader started before the marker and main followed launch return. The harness allows overlap. Two precise UTC/QPC anchors estimate when the OS created the process. The initial-anchor estimates all fell inside the launch bracket. Maximum disagreement between anchors was 0.0694 ms HDD and 0.0018 ms SSD. This checks drift without bounding OS timestamp granularity. The interval up to main includes process creation, scheduling, loader and runtime work. Even the entire launch-start to main interval (p50 9.7170 and 9.9045 ms) is only a loose upper bound on the Rust share.

The held diagnostic children pause after signaling. The finalist HDD/SSD readings respectively were 388/392 KiB private WS, 4,304/4,308 KiB total and peak WS, 644/648 KiB private commit, 656/660 KiB peak commit, 1,120/1,122 faults, four threads and 44 handles each. Each reported one read operation and zero read bytes. Neither I/O accounting nor aggregate faults distinguish hard faults, cached image mapping or storage traffic. Page metadata showed 49/50 nonshareable private-mapping pages plus 40 image pages each. Individual initial heap allocations and stacks remain unattributed.

## 6. Storage and cache

Both volumes ran the exact same release bytes, SHA-256 `0274efca875dcd963fb10cfc793bba3e97139cfdc645217349e3e8caa0838c9f`, checked before and after each batch. Hashing reads the files. Each run primed H then C, alternated pair order and ended with one held diagnostic per volume. Every attempt used a fresh process. Warm denotes deliberately primed paths without proof of every cached page. No reboot, cache manipulation, prefetch change or security exclusion.

| Request to child marker, ms | Successes / attempts | Min | p50 | p95 | p99* | Max |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Exploratory](../../experiments/phase1/evidence/startup-summary.json) HDD warm | 30/30 | 7.6980 | 9.1469 | 12.2351 | 14.6344 | 14.6344 |
| Exploratory SSD warm | 30/30 | 7.3886 | 9.1641 | 11.2193 | 12.8794 | 12.8794 |
| Finalist HDD warm | 120/120 | 6.9372 | 9.8619 | 17.4277 | 38.2529 | 39.2866 |
| Finalist SSD warm | 120/120 | 6.8236 | 10.0466 | 21.2947 | 36.4141 | 37.4614 |

\* Descriptive nearest rank throughout. No failures or timeouts. All four primes and four diagnostics in these two batches also exited successfully. The unknown-cache primes were 744.5997/8,866.8907 ms in exploration and 12.8207/12.2610 ms in the finalist batch, HDD/SSD. The two slow calls alone occupied 735.4404/8,859.6487 ms inside the API bracket. The five-second signal and exit timeouts start after launch returns. Storage, security inspection and scheduling causes cannot be separated here. **No evidenced cold-cache or first-after-boot trials.**

Host busy time across warm intervals rose from 54.59% to 79.23% including the harness. All our compilations had finished. The close pilot and changing load warranted 120 pairs. HDD was slower in 60 of 120. The paired HDD minus SSD median was −0.0076 ms with range −18.9864 to +24.4335 ms. No consistent warm storage advantage was resolved. Further spot checks showed unrelated managed compilation and high CPU use. No quiet follow-up was available during the review. Repeat under low load before estimating deployment latency.

For orientation, subtracting median warm launch from 50 ms leaves 40.14/39.95 ms and from 16.7 ms leaves 6.84/6.65 ms, before real work. Already 8/120 HDD and 14/120 SSD markers exceeded 16.7 ms. All 240 warm markers fell within 50 ms. None is a measurement of a cold interactive frame.

## 7. P1-B method

After a [short smoke trial](../../experiments/phase1/evidence/smoke-summary.json) with two seconds of observation on each side, we ran the [full protocol](../../experiments/phase1/evidence/listener-summary.json). The observer sampled the waiting process just after thread queue creation, then after [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey). The listener blocked in GetMessageW. No HWND was required. A one-bit busy state accepts one no-op until cancellation.

Each full idle interval began after a separate 30 s settle. A 1 Hz observer collected both endpoints for 301 samples over five minutes, before and after the trigger tests. It also sampled immediately after stress and immediately before shutdown. All samples used the original handle and PID plus creation FILETIME. A kill-on-close job guarded against observer loss without working-set or CPU limits. No watchdog runs in the listener.

## 8. Listener memory

[Raw full series](../../experiments/phase1/evidence/listener.jsonl). Sizes below in KiB. Private commit is Private Bytes. Peak columns record OS lifetime peaks at the sample. Total WS includes shared pages. Do not sum these columns.

| State | Private WS | Total WS | Commit | Peak WS | Peak commit | Threads | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Queue ready | 528 | 5,512 | 856 | 5,512 | 868 | 3 | 53 |
| Registered | 528 | 5,516 | 856 | 5,516 | 868 | 3 | 53 |
| First idle | 500–516 | 5,488–5,528 | 800–832 | 5,516–5,528 | 868 | 1–2 | 53 |
| Immediately after stress | 516 | 5,540 | 832 | 5,540 | 868 | 2 | 53 |
| Second idle | 500–516 | 5,536–5,556 | 800–832 | 5,540–5,556 | 868 | 1–2 | 53 |
| Before shutdown | 516 | 5,556 | 832 | 5,556 | 868 | 2 | 53 |

All 602 idle observations were ≤ 1,048,576 bytes. Each series had p50 512,000 bytes and p95, descriptive p99 and max 528,384 bytes. None of the four additional full-run samples or ten smoke samples crossed the target either. Smoke private WS was 602,112 bytes throughout. Aggregate system commit during the full run ranged from 17.72 to 22.43 GiB, including unrelated activity.

[PSAPI EX2](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2) supplied the target metric. A separately queried x64 native process record matched all 606 full-run and ten smoke readings. This is a layout-sensitive cross-check on this host. At registration, QueryWorkingSet counted 51 nonshareable private-mapping and 73 nonshareable image pages (204 + 292 KiB). Only two of these nonshareable image pages mapped to listener.exe. Before shutdown, the same walk counted 48 private-mapping and 73 image pages. These diagnostic page walks and EX2 snapshots differ by eight pages (32 KiB) at each full-run diagnostic barrier. Keep the difference unattributed and use the full EX2 reading for qualification. Shared commit was not separately logged. No GPU device or surfaces were requested. GPU counters were not collected.

## 9. Hotkey behavior and dispatch

Both runs passed registration, ordinary-key rejection before registration, F24 collision (Win32 1409), preservation of F23, successful F24 rebind, reacquisition of F23, rejection of a stale event, bounded busy behavior and explicit unregistration. The observer saw exit code 0 and independently reacquired F24 after each exit. Full-run registration, collision and rebind processing took 14.3, 11.0 and 36.7 µs respectively, one observation each.

Four injected F23 down events followed by one release produced one accepted event with MOD_NOREPEAT. All 30 separate F24 taps then dispatched once. Another process held foreground at each of the 31 pre-injection checks. The listener registers only these keys, installs no keyboard hooks and never polls. The driver checks for already-held modifiers before injection. Physical repeats, ordinary typing under varied layouts, secure desktops, Print Screen and Win+Shift+S were not exercised.

| Full run, ms | Successes / attempts | Min | p50 | p95 | p99 | Max |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| SendInput start to message receipt, single taps | 30/30 | 0.2519 | 0.3652 | 0.8339 | 0.9116 | 0.9116 |
| SendInput start to processed, same taps | 30/30 | 0.2520 | 0.3652 | 0.8339 | 0.9117 | 0.9117 |
| Posted to processed, accepted | 100/100 | 0.0248 | 0.0432 | 0.1240 | 0.2010 | 0.3443 |
| Posted to processed, busy | 100/100 | 0.0266 | 0.0352 | 0.0944 | 0.1111 | 0.6632 |

No failed or timed-out dispatches. The separate repeat sequence took 0.5064 ms through processing. The clock starts immediately before [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput) or PostThreadMessageW. It includes call and scheduling overhead. Processing ends at the state change, before writing the reply. Median additional reply latency was 0.0438 ms for single taps. Posted tests skip keyboard routing. Each busy event was followed by cancellation, with no pending work at the end. No result measures physical key latency or a screenshot.

## 10. Idle activity

Intervals lasted 300.001 and 300.000 s. User and kernel deltas were 0 ms each, or 0% of one logical CPU at accounting precision. Process cycles increased by 500,275 and 601,755 respectively. System busy time was 63.38% and 87.56%. The managed build slot was clear at launch. An unrelated compilation was active when checked after stress. Treat both series as loaded observations. The quiet-host condition remains unverified.

At second 270 of the first observation a second thread appeared alongside a 500,275-cycle increase, 11 faults and 16 KiB more private WS. A [live check](../../experiments/phase1/evidence/thread-check.json) matched PID and creation time, then mapped [thread start addresses](https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntqueryinformationthread) to listener.exe for the message thread and ntdll.dll for the other. The extra thread had exited by second 42 of the second observation. Another 1→2 change appeared at second 240. The two increases occurred near process ages 300 and 600 s. This suggests possible recurring activity and warrants a scheduler trace. The start module cannot identify the cause. The aggregate live-thread context-switch change was +1 then 0, with −1 and +1 cancelling during the second interval. The listener source creates no application worker, timer, polling loop, capture or render work. Without scheduler stacks, context-switch totals across live threads cannot establish wakeup causes or prove absence of all periodic OS work.

## 11. Process topology

Direct no-op dispatch in a single process sufficed. Separate experimental binaries isolate imports. Neither result decides whether a production listener and active session should share an image or process. A worker launch would expose at least another launch path with potentially overlapping work. Without a real payload, no additional topology, general IPC, pre-initialized Mode C or native control was warranted. The test pipes and thread messages do not provide production peer authentication.

## 12. Qualification

| Objective | Status and scope |
| --- | --- |
| Minimal fresh warm startup and termination | Verified on this host with fully correlated subject identities |
| Cold and first-boot startup | Unverified. No independent storage trace or eligible boot |
| Windows listener private WS ≤ 1,048,576 bytes | Verified for sampled synthetic idle before and after no-op stress, 602/602. Recheck with capture in P1-F |
| Approximately zero idle CPU | Partially verified. Zero charged idle CPU time, small nonzero cycle deltas. Tolerance remains open |
| Zero unnecessary periodic wakeups | Partially verified. Blocking loop and no timers by inspection. Full scheduler attribution unavailable |
| Hotkey correctness and shutdown | Verified for controlled keys and messages. Physical input and ordinary typing remain unverified |
| No idle capture or redraw | Verified by source, import and lifecycle inspection. Neither path exists |
| 50 ms interactive overlay and 16.7 ms stretch | Unverified. Both require visible correctness and input readiness |
| Production Mode B exit, real post-capture cleanup, animation impact | Not applicable to this phase. The measured processes did exit |
| Byte-identical independent rebuilds | Missed. Functional builds succeeded, linker metadata differed |

No objective was weakened and no acceptance percentile was set.

## 13. Optimization decision

Retain the measured `std` baseline. No avoidable allocation, import or timer was identified that warrants a runtime change. Sub-microsecond state updates and a 1.2 µs median main-to-marker path leave little demonstrated work to remove there. The pre-main share of Rust initialization remains unknown. No optimized variant or speedup is claimed. Investigate long first-launch calls with authorized loader and file tracing before considering a reduced runtime.

## 14. Uncertainty and reproducibility

[Calibration](../../experiments/phase1/evidence/calibration-summary.json) recorded 100/100 successful back-to-back Python QPC pairs. Min, p50, p95, descriptive p99 and max were 1.4, 1.8, 2.6, 5.1 and 5.7 µs. A 100 ns tick is not a guarantee of accuracy. Child Rust calls bypass Python. Sub-tick state changes sometimes read as zero. Pipe signaling, scheduling and query cost remain in their corresponding intervals. No guessed correction was subtracted. Expensive page and module inspection was confined to diagnostic barriers. No traced/untraced control was available.

Observer snapshot duration p50/p95/max was 7.13/26.18/74.37 ms before and 10.01/46.54/326.44 ms after stress. Start spacing across both series ranged from 980.26 to 1,020.36 ms. The external sampler, harness load and job assignment can perturb scheduling. Their absolute impact is unresolved. The smoke and full lifetimes are distinct. Within-run samples and successive taps are correlated, and a 1 Hz series may miss transient peaks. All quantiles use nearest rank. No important decision required an independent p99 estimate or a thousand trials. Results cannot establish a hardware-independent floor.

## 15. Linux implications

Windows loader, MSVC PE linkage, USER32 queue and registration, job handle, QPC and working-set results are Windows-specific. Keep the event vocabulary, attempt accounting, paired ordering, pure busy/cancel semantics and descriptive analysis. Linux will need separate lifecycle, shortcut authorization and service-cost observation. Report private resident pages, USS where available, RSS and PSS distinctly per the [performance contract](../PERFORMANCE.md). RSS cannot substitute for Windows private WS. No Linux work ran.

## 16. Checks and limits

- Balanced BuildMgr handled every compilation. The first queue wait timed out after approximately 30 minutes before compilation. A serialized retry succeeded. Additional FIFO wait, resource admission duration and managed runtime including children are individually unknown. No remaining build blocker. Frozen release build of both bins, release tests (two Rust tests), Clippy with warnings denied, formatting and a separate release build directory passed.
- Rebuilds matched sizes, imports and x64 GUI headers with dynamic base and NX. Binary comparison found 19 differing bytes each, confined to PE/debug timestamps and CodeView RSDS GUIDs. No linker or hardening changes. Exact measured binaries were used for all storage comparisons.
- All 11 Python tests passed, including live identity checks and independent replay of saved summaries. Native negative checks returned the expected exit codes for non-pipe startup output (2), invalid diagnostic release byte (4) and listener launched without `--probe` (1). Both listener sessions and every recorded startup exited. A separate process check found no surviving experiment. The hash-verified temporary SSD copy was removed.
- No persistent integration, system configuration changes, network functionality, forced paging, trimming, WSL, installed tools, private screen data or production code. No sensitive traces in the evidence. No Snipping Tool comparison.

## 17. Choices made within the experimental scope

We chose one package, two executables, CPython for external observation, anonymous pipes, F23/F24, x64 counter cross-checks, a temporary kill-on-close job and staged pair counts. These are local test choices. We retained the loaded runs and all initial outliers. No production architecture or new platform requirement was accepted.

## 18. Open questions

Which part of early launch stalls is repeatable under controlled cache and load conditions? How much does active capture and rendering add to launch, dispatch and post-cleanup residency? Do combined imports justify a separate image or worker? The [decision backlog](../adr/README.md) remains Proposed, including the minimum Windows 11 release.

## 19. Recommendation

Stop here for owner review. If separately authorized, start Phase 1.2 with P1-C and P1-D, carrying forward the clock and identity checks. Test valid pixels, actual display and input independently on a quiet host. Reserve P1-E/F, post-capture requalification and the equivalent Snipping Tool reference for Phase 1.3. No Phase 1.2 work has begun.

## 20. Local commits

- `6802fa679d05a9ea9abf64561eda3616cab1cb28` — Windows experiment sources and observer.
- `475a5418f561eaaf2208c602c46ee6bc63617818` — qualification evidence, review, replay checks and documentation gates.
- Resolve the report commit with `git log -1 --format=%H -- docs/research/PHASE_1_1_REPORT.md` in this checkout. Its own hash is external to its contents.
