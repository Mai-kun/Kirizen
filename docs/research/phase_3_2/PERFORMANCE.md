# Independent performance review

**Execution-unverified by the specialist.** I reviewed the [controller](../../../tests/product.py), [replay](../../../tests/replay_product.py), sampled raw records and the lead's [summary](summary.json). The lead owns all execution. The three host headers identify the same builds, 10 MHz clock and two SDR displays.

## Activation

The [direct study](direct.jsonl) alternates 20 pairs. The [resident study](resident.jsonl) uses four five-request blocks, ten pairs. The probes check both dim markers before injecting a drag, sample a white edge, then cancel. These times bound the demonstrated response. They include observer scheduling and readback. They cannot establish first scanout, earliest usable input or cold-cache latency.

- Direct response p50 was 114.27 ms for 3.1 and 109.47 ms for 3.2. Six pairs had a compiler visible after at least one request. The summary retains these and separates them from the other 14. Version 3.2 responded earlier in 3/6 and 7/14 respectively. The [interrupted series](interrupted.jsonl) remains separate.
- Direct pair zero illustrates the variability. The first 3.2 worker took 58.81 ms in the launch bracket and 169.39 ms through the sampled edge, 61.39 ms longer than its control. Attribution remains open.
- Resident response p50 was 125.66 ms for 3.1 and 111.83 ms for 3.2. Version 3.2 responded earlier in 5/10 pairs. Median per-trial host CPU busy differed substantially at 85.61% and 38.84%. Endpoint compiler checks cannot exclude shorter overlap.

Neither study supports a speedup or a clear systematic regression. Both targets remain missed on every scored attempt. Small-sample p99 equals the maximum. The highest sequential combined private working set observed during 3.2 resident selection was 35,479,552 bytes. The two samples spanned up to 12.37 ms. They can miss transients and later output costs.

## Resident costs

The [resource series](resources.jsonl) used separate processes with 30-second settles, ten samples over approximately nine seconds on each side of five requests, including two decoded PNG saves per process. Minimal private working set rose from 756 to 812 KiB, with 88 then 93 handles. Tray mode rose from 992 to 1,012 KiB, with 130 then 132 handles. Its initial registration sample reached 1,040 KiB. Shell32 appeared in the tray process and was absent from the minimal endpoint module lists.

All 20 minimal resting samples met 1 MiB. Tray mode had just 12 KiB headroom after work. Zero recorded CPU deltas over short intervals cannot establish zero wakeups. Stable counts within those windows leave long-term retention open. This screening does not repeat the [Phase 3.1 sustained idle qualification](../PHASE_3_1_REPORT.md#resource-and-lifecycle-checks).
