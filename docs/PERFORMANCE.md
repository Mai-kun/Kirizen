# Performance contract

PERF-01 sets engineering objectives. None has been achieved or ruled out. Apply this contract to [experiments](TESTING.md) and later regressions. [Process research](research/PERFORMANCE_RESEARCH.md) explains the Windows counters and their limits.

## Objectives

| Path | Target | Proof required |
| --- | --- | --- |
| Cold activation | ≤ 50 ms to an interactive capture overlay, stretch ≤ 16.7 ms | External request through a correct displayed and usable frame across intended outputs, with cache evidence |
| Minimal Mode A | ≤ 1 MiB (1,048,576 bytes) Private Working Set | Combined idle series after registration and after repeated cleanup |
| Mode B | Zero remaining Kirizen-owned processes after completion | External process accounting through the last exit |
| Idle | Approximately zero CPU, zero unnecessary periodic application wakeups, no continuous idle screen capture and no continuous redraw of static interfaces | CPU deltas, scheduler causes, frame acquisitions and presents |
| Input and capture | No animation-induced input blocking or completion delay | Timed input and output comparisons with effects enabled and disabled |

The owner has not chosen an acceptance percentile, reference hardware set or tolerance for “approximately zero.” Report every condition and the fraction meeting each target. Do not select a favorable statistic as a pass rule. A target miss is a finding. Provide raw results, dominant costs, OS and hardware constraints, alternatives tried, possible improvements and a realistic proposed threshold backed by evidence. Only owner approval can replace a target.

## Observable boundaries

Use one request ID with process, thread, output, frame and input IDs as applicable. Preserve overlapping intervals. Durations use differences of raw QueryPerformanceCounter (QPC) ticks divided by recorded frequency on the same host.

| Event | Record when |
| --- | --- |
| H · hotkey | Timestamp physical actuation with an external reference where possible. Otherwise label the earliest observed OS input or controlled injection. Mark message receipt separately. |
| A · activation request | External driver issues launch or trigger immediately before dispatch. For real hotkeys use H where observable. Preserve shell and scheduling delay. |
| P · process creation | ETW process start for each new role. Also bracket the launch API. Existing roles have no new P. |
| I · process initialization | Mark earliest instrumented main entry, then completion of essential process setup. Use loader events to investigate the earlier interval. |
| W · window creation | Bracket creation of each valid native window. Mark show separately. |
| G · graphics initialization | Bracket device, target, pipeline and capture-session setup separately. Report preexisting resources. |
| F · first valid captured frame | First owned or safely retained usable pixels matching the indexed source, dimensions, topology, color and freshness criteria. Mark GPU submission and actual availability separately. |
| S · first presented overlay frame | Record submission and first confirmed display of an overlay frame per output, including incomplete frames. Use display events or optical observation. |
| V · first visually correct overlay frame | First displayed frame matching the frozen reference and intended controls, without stale imagery, blank flashes or self-capture. Inspect frame contents. |
| R · first interactive overlay frame | Earliest visually correct displayed state with working selection and cancellation. Correlate enabled handlers with timed probes that change selection or cancel. Bound readiness between last failed and first successful probes. |
| C · capture completion | Final requested selection is available to consumers without further acquisition or pixel processing for that capture. Mark selection confirmation separately. |
| K · clipboard completion | Required formats transferred, clipboard closed and usable independently. Verify paste after exit separately. |
| X · file export completion | Encoded bytes finalized, handle closed and final name published. Verify by reopening. Report any durability flush separately. |
| Z · cleanup | Session callbacks stopped, resources released and Mode A back at wait or Mode B last process exited. Record last window close and last action finish. |

Score activation as R − A, full hotkey latency as R − H, capture work as C minus confirmation, output costs from dispatch to K or X and cleanup from last work/window to Z. Report human dwell separately. For multi-display use the latest required readiness and report skew. A missing event is unknown or a failed attempt. Never silently omit timeouts. Neither a created window, returned Present call nor queued input proves readiness.

## Conditions and protocol

1. Build optimized release binaries once, then let builds finish. Use a standard user for the subject. Keep profiling privileges separate. Fix source scene, action, topology, power state and background workload. Record deviations, randomize or alternate comparison order and separate initialization from repeat use.
2. **Fresh/warm** starts a new process after priming files. **Fresh/cold** needs independent evidence of uncached image and file reads from faults and disk traces. Identify which assets were cold. Label partial or ambiguous state mixed or unknown. Do not evict caches. **First after boot** is a distinct, costly sample per boot, possibly prefetched. Never pool these populations.
3. **Resident** labels a registered, quiescent listener with any fresh worker identified. **Repeated** records sequence, elapsed gap and retained resources within a session. Cross-label cache, process and activation mode. Warm and repeated runs are readily controlled. True cold and first-boot tails may remain unresolved.
4. Use synthetic numbered scenes and a timed click, drag and cancel in separate trials. Correlate frame IDs with compositor/display traces where reliable. Validate with synchronized external video if necessary. Report dropped events, scanout and camera resolution, probe spacing, clock alignment and any uncertainty interval crossing a target. If visibility is unknown, report submission latency only.
5. Calibrate empty marker pairs and compare equivalent traced and untraced runs. Buffer bounded timestamps and write after critical work. Use detailed ETW stacks in diagnostic runs. No forced working-set trimming, `EmptyWorkingSet`, artificial paging or selective low samples.

## Resource accounting

Sample externally after startup, stable idle, capture, editing and cleanup. Record per-PID identity and creation time, simultaneous aggregate and peak over time for all owned processes, including short-lived workers. Report unavailable stages explicitly. Use event markers for transitions missed by sampling.

- Report Private Working Set (resident private bytes), total Working Set (includes shared pages), Private Bytes and process commit charge (the same private commitment on these Windows targets). Do not add equivalent counters. Record system committed bytes as context and shared commit where available.
- Report per-process lifetime peak working set and commit plus maxima of synchronized aggregate samples. Summed working sets can double-count shared pages. Record sampling interval and potential missed peaks.
- Track GPU local/nonlocal usage, budget and owned surfaces per adapter separately. Distinguish usage, allocation and residency. Record CPU staging buffers, handles, threads and post-session trends.
- For the proposed idle trial, settle for 30 s and observe 5 min at 1 Hz externally. Repeat after 100 capture/cancel cycles. Report the full series, CPU time in ms and percent of one logical CPU, attributed wakeups by cause, and capture/present counts. Use a separate higher-rate diagnostic pass for transient peaks. Separate observer activity from application work.

## Reporting

Start with 30 exploratory trials per cheap condition. For finalists aim for at least 1,000 successful independent trials per condition across multiple batches for a preliminary p99 (only about ten upper-tail observations). Increase for unstable tails. Use nearest-rank p50, p95 and p99 with min, max, attempted, successful, failed and timed-out counts. Label small-sample quantiles descriptive only and show individual scarce cold/boot samples. Report batch spread and uncertainty. Correlated repeats cannot support an independent tail claim.

Save raw event and resource rows with run ID, condition, sequence, role, counter or event, ticks, frequency, value, units, outcome and failure category. Attach source revision, binary hash, compiler, target, build profile, flags, instrumentation overhead, OS build, CPU, RAM, storage, GPU and driver, display arrangement, DPI, refresh, color mode, power, cache evidence and load. Keep private traces local. Publish only reviewed synthetic data and reproducible analysis steps.
