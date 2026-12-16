# Independent evidence review · Phase 1.2

I wrote the external synthetic fixture and [offline auditor](../audit.py). The lead integrated the driver and updated the auditor for the final drag count and WGC content bounds. I replayed every JSONL file with the auditor, then read the raw records separately with standard-library Python without importing the auditor or summarizer. This verifies recorded decisions on one host. The discarded pixel buffers cannot be reconstructed from mismatch counts.

## Accounting

- Across 12 runs there were **426 distinct PID and creation-time pairs**. No request preceded the previous subject's exit. All records had a 10 MHz QPC. I found 415 successful scenarios, 10 errors and one timeout. Of the successes, three were expected DXGI error-handling checks, separate from valid captures.
- I compared all 12 saved attempt totals and 470 group/metric combinations of nearest-rank p50, p95 and descriptive p99 against independent calculations. These included startup, native and CPU availability, device initialization, first return and first response marker where present. The final executable hashes matched [final](final.jsonl), [replicate](replicate.jsonl), [control](control.jsonl) and [balanced](balanced.jsonl) for their respective subjects.
- All 48 initial diagnostic snapshots matched the two private WS counter paths. The 18 follow-up overlay samples refer to their original subjects. Samples miss transient allocations. GPU usage fields can be null, particularly for GDI. System and compositor overhead remain outside the subject totals.

## Capture

Fresh primary SDR processes, 30 per backend per run. Values are median milliseconds. Each initialization interval starts at the child's backend entry. Request-to-CPU uses the parent's earlier request.

| Backend | [Earlier build](capture.jsonl) init to CPU | [Final build](replicate.jsonl) init to native | Final init to CPU | Final request to CPU |
| --- | ---: | ---: | ---: | ---: |
| GDI | 24.7655 | 20.8380 | 23.5612 | 35.2296 |
| DXGI | 261.1884 | 258.6611 | 262.7504 | 276.9126 |
| WGC | 280.7162 | 354.3578 | 359.1046 | 371.0066 |

Both runs passed all 90 attempts. Final DXGI and WGC median device setup alone took 232.6274 and 248.2989 ms. Native-to-CPU medians were 3.5677 and 3.8253 ms. Avoiding readback alone cannot explain the lead of GDI. WGC pre-item and item-creation medians increased from 10.1735 and 9.9583 ms to 36.4196 and 50.4212 ms between batches. Binary and background conditions differed, so the cause remains open.

The [final extended checks](final.jsonl) passed RGB, stride, orientation and extent checks on both outputs and across the negative-origin seam. Sequential source timestamp differences were 235.7360 ms for DXGI and 256.9326 ms for WGC. Equal scene indices cannot establish simultaneous exposure. Window tests distinguish true isolation, explicit popup inclusion clipped to the target, and resizing from visible desktop semantics.

### Failure ledger

- [Smoke](smoke.jsonl) and [recovery](recovery.jsonl) contain four stale DXGI changes. All 2,073,600 pixels matched the preceding index and differed from the new one. The five successful change tests across [recheck](recheck.jsonl), [extended](extended.jsonl) and final each recorded a stale frame release before the accepted image. This is a staged transition check, not arbitrary streaming freshness.
- Smoke contained one WGC resize error and one close timeout. Eight subsequent resizes passed. **None of nine window-close trials proved timely Closed delivery.** The eight later successes each recorded a notification timeout, a destroyed HWND and bounded fallback after 2.000–2.014 s. Credit the fallback separately from notification reliability.
- One smoke WGC monitor request and four early WGC pair attempts ([extended](extended.jsonl) and [pair](pair.jsonl)) logged unexpected EOF, forced cleanup flags and exit status 0xC0000005. The remaining 421 processes returned zero, including validation failures. The [apartment trial](apartment.jsonl) and final run yielded six successful WGC pairs after the lifetime revision. A small clean series does not prove the crash eliminated on other systems.

## Overlay

All 150 overlay trials exited cleanly after posted Escape. The replay checked 1,938 input responses, including duplicate pointer-up suppression, half-open rectangles and keyboard shifts. All 78 full desktop comparisons recorded zero mismatching RGB pixels, including bilingual labels. All 18 static intervals lasted at least 500 ms and had zero added application presents.

- Median request to first API return in [balanced](balanced.jsonl) was 33.5320 ms DIB and 311.1390 ms flip. Median request to the first changed desktop marker was 45.5513 and 327.1559 ms. The [other 30-pair batch](overlay.jsonl) gave 45.8396 and 315.6166 ms to the marker. A one-pixel marker after direct message injection cannot prove physical input, full first-frame correctness or scanout.
- Final paced drag median API-return spacing on the primary and left outputs was 2.2550 and 2.0997 ms for DIB versus 6.9466 and 13.3318 ms for flip. DIB return can outrun the monitors. Neither these intervals nor the separate desktop reads establish displayed frame counts. Reads and synchronous replies perturb timing. The window is shown before the first presentation call. Earlier flashes cannot be ruled out.

## Recommendation

Measure GDI plus DIB first for equivalent visible SDR work. Retain direct WGC as a distinct window-isolation path with lifecycle caveats. Only test a GPU challenger if the experiment isolates a shared device or texture-transfer benefit. The component evidence does not select a production architecture or editor.

Five early launches reached main after 487–620 ms, predominantly in the launch bracket. No independent storage attribution or cold-cache proof exists. Host busy time was about 24% for the earlier capture batch, 30% for replication and 33% for balanced overlay. No P1-C/D sum establishes the 50 ms or 16.7 ms end-to-end objective.
