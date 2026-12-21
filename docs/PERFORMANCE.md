# Performance contract

## v0.1.0 candidate

Neither setup nor update checking runs at capture activation. No background update schedule, listener preload or busy timer is permitted. Prior Phase 8.1 loaded medians of 146.28 ms direct and 160.65 ms resident exceeded both latency targets. Retain the 1 MiB minimal Windows objective. See the [release report](research/PHASE_13_RELEASE_REPORT.md) for what was remeasured.

PERF-01 sets engineering objectives. Apply this contract to [experiments](TESTING.md) and later regressions. [Process research](research/PERFORMANCE_RESEARCH.md) explains the Windows counters and their limits.

Initial validation is Windows-first on Windows 11 x86-64. The same interaction objectives apply to Linux on Wayland and X11. Linux measurements and a Linux-specific numeric memory limit remain open. [Phase 1.1 results](research/PHASE_1_1_REPORT.md) cover minimal startup and no-op listener behavior only.

## Objectives

| Path | Target | Proof required |
| --- | --- | --- |
| Cold activation | ≤ 50 ms to an interactive capture overlay, stretch ≤ 16.7 ms | External request through a correct displayed and usable frame across intended outputs, with cache evidence |
| Minimal Mode A on Windows | ≤ 1 MiB (1,048,576 bytes) Private Working Set | Combined idle series after registration and after repeated cleanup |
| Mode B | Zero remaining Kirizen-owned processes after completion | External process accounting through the last exit |
| Idle | Approximately zero CPU, zero unnecessary periodic application wakeups, no continuous idle screen capture and no continuous redraw of static interfaces | CPU deltas, scheduler causes, frame acquisitions and presents |
| Input and capture | No animation-induced input blocking or completion delay | Timed input and output comparisons with effects enabled and disabled |

The owner has not chosen an acceptance percentile, reference hardware set or tolerance for “approximately zero.” Report every condition and the fraction meeting each target. Do not select a favorable statistic as a pass rule. A target miss is a finding. Provide raw results, dominant costs, OS and hardware constraints, alternatives tried, possible improvements and a realistic proposed threshold backed by evidence. Only owner approval can replace a target.

## Observable boundaries

Use one request ID with process, thread, output, frame and input IDs as applicable. Preserve overlapping intervals. On Windows use raw QueryPerformanceCounter (QPC) differences divided by recorded frequency. On Linux use a consistent monotonic clock with stated resolution. Correlate external clocks and report synchronization error.

| Event | Record when |
| --- | --- |
| H · hotkey | Timestamp physical actuation with an external reference where possible. Otherwise label the earliest observed OS input or controlled injection. Mark message receipt separately. |
| A · activation request | External driver issues launch or trigger immediately before dispatch. For real hotkeys use H where observable. Preserve shell and scheduling delay. |
| P · process creation | Prefer ETW process start on Windows or observed spawn/exec events on Linux for each new role. If ETW is unavailable, record GetProcessTimes creation time and the uncertainty of any correlation to QPC. Also bracket the launch API. Existing roles have no new P. |
| I · process initialization | Mark earliest instrumented main entry, then completion of essential process setup. Use loader events to investigate the earlier interval. |
| W · window creation | Bracket creation of each valid native window. Mark show separately. |
| G · graphics initialization | Bracket device, target, pipeline and capture-session setup separately. Report preexisting resources. |
| Permission and capture setup | Mark request dispatch, first visible prompt, user response, grant or refusal, source selection, capture initialization start/end and stream readiness separately where observable. Record hidden steps as unknown. |
| F · first valid captured frame | First owned or safely retained usable pixels matching the indexed source, dimensions, topology, color and freshness criteria. Mark GPU submission and actual availability separately. |
| S · first presented overlay frame | Record submission and first confirmed display of an overlay frame per output, including incomplete frames. Use display events or optical observation. |
| V · first visually correct overlay frame | First displayed frame matching the frozen reference and intended controls, without stale imagery, blank flashes or self-capture. Inspect frame contents. |
| R · first interactive overlay frame | Earliest visually correct displayed state with working selection and cancellation. Correlate enabled handlers with timed probes that change selection or cancel. Bound readiness between last failed and first successful probes. |
| C · capture completion | Final requested selection is available to consumers without further acquisition or pixel processing for that capture. Mark selection confirmation separately. |
| K · clipboard completion | Record offer, transfer and independent handoff separately. On Windows close the clipboard after publishing. For persistence, verify paste after exit. Log an unsupported handoff explicitly. |
| X · file export completion | Encoded bytes finalized, handle closed and final name published. Verify by reopening. Report any durability flush separately. |
| Z · cleanup | Session callbacks stopped, resources released and Mode A back at wait or Mode B last process exited. Record last window close and last action finish. |

Score activation as R − A, full hotkey latency as R − H, capture work as C minus confirmation, output costs from dispatch to K or X and cleanup from last work/window to Z. Keep mandatory user-visible waits inside the end-to-end interval. Report human dwell separately as a diagnostic component. For multi-display use the latest required readiness and report skew. A missing event is unknown or a failed attempt. Never silently omit timeouts. Neither a created window, returned Present call nor queued input proves readiness.

For each portal or OS picker path, distinguish first request, reusable grant, prompted grant, denial, revocation and cancel. Show the complete wall time alongside application work, service response, prompt dwell, initialization, first frame, presentation and input readiness. Do not subtract overlapping waits or score a grant-to-ready interval as activation. If the OS provides only a picker or a final image, record those outcomes separately. Do not count the picker as Kirizen readiness or claim an overlay result when R is absent.

## Conditions and protocol

1. Build optimized release binaries once, then let builds finish. Use a standard user for the subject. Keep profiling privileges separate. Fix source scene, action, topology, power state and background workload. Record deviations, randomize or alternate comparison order and separate initialization from repeat use.
2. **Fresh/warm** starts a new process after priming files. **Fresh/cold** needs independent evidence of uncached image and file reads from faults and disk traces. Identify which assets were cold. Label partial or ambiguous state mixed or unknown. Do not evict caches. **First after boot** is a distinct, costly sample per boot, possibly prefetched. Never pool these populations.
3. **Resident** labels a registered, quiescent listener with any fresh worker identified. **Repeated** records sequence, elapsed gap and retained resources within a session. Cross-label cache, process and activation mode. Warm and repeated runs are readily controlled. True cold and first-boot tails may remain unresolved.
4. Use synthetic numbered scenes and a timed click, drag and cancel in separate trials. Correlate frame IDs with compositor/display traces where reliable. Validate with synchronized external video if necessary. Report dropped events, scanout and camera resolution, probe spacing, clock alignment and any uncertainty interval crossing a target. If visibility is unknown, report submission latency only.
5. Calibrate empty marker pairs and compare equivalent traced and untraced runs. Buffer bounded timestamps and write after critical work. Use detailed ETW stacks in diagnostic runs. No forced working-set trimming, `EmptyWorkingSet`, artificial paging or selective low samples.

## Resource accounting

Sample externally after startup, stable idle, capture, editing and cleanup. Record per-PID identity and creation time, simultaneous aggregate and peak over time for all owned processes, including short-lived workers. Report unavailable stages explicitly. Use event markers for transitions missed by sampling.

- On Windows report Private Working Set (resident private bytes), total Working Set (includes shared pages), Private Bytes and process commit charge (the same private commitment on these Windows targets). Do not add equivalent counters. Record system committed bytes as context and shared commit where available.
- Report per-process lifetime peak working set and commit plus maxima of synchronized aggregate samples. Summed working sets can double-count shared pages. Record sampling interval and potential missed peaks.
- Track GPU local/nonlocal usage, budget and owned surfaces per adapter separately. Distinguish usage, allocation and residency. Record CPU staging buffers, handles, threads and post-session trends.
- For the proposed idle trial, settle for 30 s and observe 5 min at 1 Hz externally. Repeat after 100 capture/cancel cycles. Report the full series, CPU time in ms and percent of one logical CPU, attributed wakeups by cause, and capture/present counts. Use a separate higher-rate diagnostic pass for transient peaks. Separate observer activity from application work.

### Linux accounting for later validation

Use [Linux process accounting](https://docs.kernel.org/filesystems/proc.html) and the [cross-platform measurement notes](research/CROSS_PLATFORM_ARCHITECTURE.md). Record kernel, distribution, package format, desktop, compositor, session protocol, portal backend versions, PipeWire, graphics stack, permissions and observer overhead.

| Measure | Interpretation |
| --- | --- |
| RSS | Resident pages mapped by each process. Aggregate sums can count shared pages repeatedly. Never equate RSS to Windows Private Working Set. |
| PSS | Count shared resident pages proportionally. Sum across owned processes at each observation. Other processes can change the share. |
| Private resident and USS | Record `Private_Clean` and `Private_Dirty` from `smaps_rollup` or `smaps` where readable. Report their sum as a private resident estimate. Document the source and page accounting of any USS value, including huge-page exceptions. Keep swap separate. |
| Shared services | Take matched idle and active observations of compositor, portal frontend and backend, PipeWire and external clipboard service where attributable. Report incremental CPU, wakeups and memory, baseline variability and unknown attribution separately. |
| Graphics | Report per-process and service GPU allocations, shared buffers, residency where exposed and duplicate mappings. Avoid adding CPU and GPU views of the same allocation. |

Include all Kirizen-owned helpers and distribution runtimes through exit, even detached descendants. Keep shared services visible without charging their entire baseline to Kirizen or double-counting shared pages. A surviving external desktop service is compatible with Mode B. A surviving Kirizen helper is a failure. Compare like scenarios, task outcomes, CPU time, resident footprint trends and cleanup across platforms. Preserve platform-specific units and counter definitions.

## Reporting

Start with about 30 exploratory trials per cheap condition. Increase to roughly 100–200 for important finalist comparisons if results are unstable, contradictory or close enough to affect the decision. Use 1,000 or more independent trials across batches only for an important decision requiring meaningful p99 evidence. Even 1,000 yields only about ten upper-tail observations. Stop when further sampling cannot change the decision. Preserve failures, timeouts and outliers.

Use nearest-rank p50, p95 and p99 with min, max, attempted, successful, failed and timed-out counts. Label small-sample quantiles descriptive only and show individual scarce cold/boot samples. Report batch spread and uncertainty. Correlated repeats cannot support an independent tail claim. A time series of idle samples describes one listener lifetime. It is not a collection of independent launches.

Save raw event and resource rows with run ID, condition, sequence, role, counter or event, ticks, frequency, value, units, outcome and failure category. Attach source revision, binary hash, compiler, target, build profile, flags, instrumentation overhead, OS build, CPU, RAM, storage, GPU and driver, display arrangement, DPI, refresh, color mode, power, cache evidence and load. Keep private traces local. Publish only reviewed synthetic data and reproducible analysis steps.

## Editor and capture regression gate

Use the [Phase 3.2 worker and listener](research/PHASE_3_2_REPORT.md) on the same fixtures, alongside the current default release. Pair by index and mode, report launch outliers, load and observer work, and isolate the instrumented build. For explicit Open, bracket process launch to the first observed correct canvas sample. Measure pointer down to a visible stroke sample, Save to a published file, snapshots at undo/redo and peak working set through sampling. Include every overlapping editor when reporting aggregate usage. Editor launch and output stay outside capture readiness. Check fresh minimal and tray-enabled listeners and the same process after tray removal. A short screen cannot establish long-term idle behavior. [Current results](research/PHASE_4_5_REPORT.md) leave the original activation objectives missed.

## Offline tool qualification

Keep the original activation objectives and listener budget. Compare releases on the same display fixture with matched selection probes. Account for first use separately. Preserve the outer launch interval, main, settings, capture, first valid pixels, prepared frame, window, submission, externally observed markers and selection. Synchronous return is not proof of physical scanout. Log the workload per trial and keep interrupted or loaded screens separate.

Use the [Phase 6 evidence](research/PHASE_6_REPORT.md) for the editor and optional costs. Compare initial content, drag preview, long-history commit and uncached replay separately. A measured stroke midpoint can still reflect preview pixels. Record per-format dimensions, entropy, settings, file bytes and total publication time. Separate first OCR engine initialization from later requests. Report installed-language limitations. For scrolling and history report peak process WS alongside logical image bytes. For the listener separate cold registration, post-capture, idle tray, opened menu and tray removal. A brief idle sample cannot replace the established stable-idle gate. See [reproduction](research/phase_6/REPRODUCE.md).

## Phase 7 qualification

Pair the unchanged desktop observer with verified Phase 6 executable hashes. Report direct and resident activation separately, plus tray and minimal costs. Preserve the 50 ms and 16.7 ms misses. For media distinguish acquired changes, reused frames, skipped slots, encoded sample rate, container duration and active wall time. Report queue saturation, output bytes, finalization and process resource observations. Decode independent flashes and audio pulses against the same sample clock. A synthetic mux test cannot establish endpoint synchronization. See [evidence](research/PHASE_7_REPORT.md).

## Phase 8 comparisons

Use the preserved hashes of the Phase 7 ordinary release, disposable portable profiles, the same desktop and the same external input and RGB observer. Report first executions and outliers. Keep timing-feature QPC diagnostics separate from ordinary measurements. Include busy time, load, queue occupancy and uncertainty. Compare recorder samples, acquisition duplicates, missed timeline slots and distinct decoded fixture IDs separately. Count actual workload across all owned processes, including transient menu presentation. Repeat 30 seconds settling and 301 one-second observations on each side of real work in minimal mode. The [candidate report](research/PHASE_8_REPORT.md) carries the results. Both activation objectives remain open.

## Qualified comparisons for 8.1

Use the preserved Phase 8 binaries, current packaged hashes and identical foreground fixture. Report setup, first use, response and steady observations separately. Record the [paired comparison](research/PHASE_8_1_REPORT.md) including both slow and failed attempts. Account for the temporary menu process while visible, the listener after dismissal and after disabling tray, then the minimal profile before and after 100 real worker requests. Treat quiet audio, received packets and decoded signal as distinct measurements.

## Combined Linux implementation evidence

The [Xvfb smoke](research/phase_9_11/xvfb.txt) records one listener after two requests, its memory breakdown and two CPU tick readings. Other fixture processes can affect shared-page accounting. Neither this interval nor a requested video rate establishes native performance. Measure aggregate PSS, private clean and dirty pages, wakeups, graphics allocations and child lifetimes on the selected desktop. Keep the listener, tray, clipboard owner, editor and recorder costs visible separately. [ELF inspection](research/phase_9_11/linux.txt) distinguishes GTK linkage from recorder-only dependencies.

The Windows 50 ms and 16.7 ms activation goals remain missed. The 1 MiB minimal Windows Private Working Set objective is unchanged. This port supplies no replacement latency measurement or Linux numeric memory limit.

## Private 0.1.2

The [source review](research/phase_12/WINDOWS_REVIEW.md) retained the single-pass dimming path. Removing mandatory validation, focus or first-paint work would change the benchmark contract. The 0.1.1 reference was verified for a six-pair direct and resident comparison. The [observer](research/phase_12/windows/vs81-direct.jsonl) stopped before sampling after 60 seconds of competing compilation. The later preflight still saw a compiler. No 0.1.2 percentile or comparative gain is available. The [0.1.1 loaded observations](research/PHASE_8_1_REPORT.md) remain historical.

In the [final isolated Xvfb exercise](research/phase_12/linux/resume.txt) listener RSS was 11,476 KiB, PSS 3,802 KiB and private clean plus dirty 1,472 KiB. CPU tick counters were unchanged across two seconds. This is diagnostic only. Account for the AppImage runtime and blocked launcher shells when used. Neither native Linux performance nor Windows Private Working Set is established by this sample.
