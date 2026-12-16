# Phase 1.4 independent evidence review

I reviewed the Rust worker, listener, external driver and reference probe. I used separate standard-library Python calculations on the four JSONL files without importing the project analysis modules or interacting with the desktop. This checks recorded results from one workstation. The pixel data were discarded, so offline replay cannot verify the imagery anew.

## Accounting and checks

- I checked the SHA-256 values against the existing release binaries, 10 MHz QPC frequency, two 1080p SDR outputs, contiguous sequence numbers, matching scenes and points within pairs, event order and process identity. I recomputed the counts, CPU busy percentages, both target numerators and all **98** distributions in [analysis.json](analysis.json), including calibration and paired differences. Nearest rank uses the lower middle sample at p50 for even counts.
- **86 trials** comprise 76 successful Kirizen requests and ten Snipping Tool requests with five strict matches and five timeouts. All 79 Kirizen PID and creation-time pairs were distinct, counting 76 workers, two listeners and a separate rejected duplicate. No forced cleanup. Direct requests have exit records. For the ten hotkey pilot requests, worker identity comes from the child report and completion from the listener.
- All 75 instrumented source checks reported zero RGB mismatches. I independently derived the half-open rectangle and byte count from each pair of input endpoints and the signed desktop origin. All 38 instrumented crops matched and 37 cancellations produced no crop. The no-argument request reacted to input and exited after Enter without an internal verdict.
- [Focused checks](checks.jsonl) cover a held button through activation, reverse seam selection, one pixel, focus loss, duplicate activation and no-argument launch. Both full initial and selected comparisons passed in the seam and single-pixel cases. The held test observed one presentation, no recorded selection, no button-up queued on the fixture at inspection and a clean Escape. This cannot exclude other click-routing outcomes with a different application already holding pointer capture.

## Timing and attribution

The [alternating study](modes.jsonl) completed 24 pairs at 39.22% batch CPU busy including the driver. All times below start at the external trigger. Medians in milliseconds.

| Mode | Main | Frozen | First submission | Sampled dim state | Sampled response | ≤50 / ≤16.7 ms |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| A | 12.553 | 47.720 | 80.819 | 94.223 | 105.318 | 0/24 and 0/24 |
| B | 11.309 | 47.191 | 79.250 | 92.644 | 104.934 | 0/24 and 0/24 |

A responded earlier in 12/24 pairs. The paired A minus B median was −0.0441 ms, range −30.94 to +33.67 ms. All eight early injections per mode began before first submission and produced a visible edge. The fastest submission in this study was 75.082 ms. The two objectives were missed even before external response detection. The longest interval to worker main across the four studies was 27.379 ms. No first-use or true cold-cache claim follows.

In the six [observer pairs](overhead.jsonl) deferred polling started after the first presentation API return every time. Immediate polling correlated with later submission in five pairs. The paired median difference was +5.813 ms, range −0.298 to +16.643. Even with deferred polling the minimum submission was 71.992 ms. Comparing external responses between these controls would score an intentional wait. Both retain fixture, scheduling and instrumentation costs. There is no basis to subtract a correction. The sampled states bound a demonstrated interaction under these conditions. Physical scanout, transient flashes and earliest possible response remain unknown.

## Resources and reference

The listener's eight resting snapshots matched both private WS counters and its identity. At registration there were 53 handles. After 1, 2, 3, 6, 12, 18 and 24 completed launches there were 58. The three active samples had 60 including one recognized Process and one Thread handle apiece. All 11 histograms matched both surrounding counts. The five retained entries comprise one more Key and four unclassified handles. No progressive growth appeared. Their ownership remains unresolved. This short check leaves the [settled memory qualification](../evidence/qualify.jsonl) intact. See [lifecycle investigation](lifecycle.md).

The [reference pilot](pilot.jsonl) matched the scene, rectangle, injection schedule and dismissal checks in ten alternating pairs. All 20 dim states were observed, median 105.050 ms for Kirizen and 279.772 ms for Snipping Tool. Kirizen showed the strict selection response first in all five pairs with exact interior pixels in both applications. The other five reference attempts timed out on the strict test despite two interior points within two levels per channel. These misses cluster in the first five pairs where index and order changed together. They cannot establish lost input. The ±2 diagnostic favored Kirizen in ten pairs but does not replace the strict test. Polling, tint behavior, deliberate drag spacing, residency and cache uncertainty make a general speed comparison **inconclusive**.

## Recommendation

Keep the [scoped baseline](../../../docs/adr/0003-visible-sdr.md). The detached immutable DIB and separate display buffer preserve exact crop ownership. Require explicit topology and color validation before promotion. Preserve checked dimensions, bind geometry to the borrowed image and test partial native initialization and teardown. No finding warrants a new renderer, retained graphics or weakening the targets.
