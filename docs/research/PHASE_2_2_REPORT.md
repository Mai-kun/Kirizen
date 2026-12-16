# Phase 2.2 · Windows clipboard and local PNG

## Executive summary

Implemented two independent synchronous outputs for checked SDR crops. **PNG export verified** on local NTFS. Windows GDI+ independently decoded 90/90 synthetic PNGs exactly. **Clipboard partially verified.** Preparation, native readback before transfer, contention, cleanup and injected failures passed. Windows denied creation of the isolated clipboard. Actual handoff, publication latency and paste after exit remain unverified. No personal clipboard content was replaced.

The 50 ms and 16.7 ms interactive activation objectives remain [missed](PHASE_1_4_REPORT.md). This work measures output after selection. No activation path, overlay, listener or Phase 3 integration was added.

## Work and ownership

Started from a clean `main` at `003550b6b113deaeeb488ecd8199a91bcbd510ea`. The lead defined the borrowed-view API, independent results and operation budgets. Three specialists worked concurrently on disjoint files.

- **clipboard22** implemented [native clipboard publication](../../src/clipboard.rs), transfer guards, the private station check and unit tests.
- **export22** implemented [streaming PNG and file publication](../../src/export.rs), encoder error tests and [filesystem tests](../../tests/export.rs).
- **qa22** designed the [cross-component fixtures](../../tests/outputs.rs), audited native ownership and dependencies, checked both series independently and wrote the [review](phase_2_2/REVIEW.md).
- The lead integrated the package, reviewed the implementation, added the third compression setting after file handoff, owned all builds and native runs, authored the controller, independent decoder checks, isolated station reader, replay and documentation. No prior experiment or capture implementation changed.

## Implementation and dependency decisions

The [library contract](../ARCHITECTURE.md#image-outputs) and [proposed ADR 0004](../adr/0004-image-outputs.md) describe scope, alternatives and error semantics. Pass `crop.view()` separately to `clipboard::publish` and `export::save_png` after closing the frozen source when possible. Neither consumes or mutates the image. Keep the two results separately. Cancel before each call. There is no mid-call interrupt or time bound.

- A bottom-up 24-bit CF_DIB retains BGR, zeroes output padding and omits the reserved X byte. No profile or transparency requires DIBV5. Immediate transfer avoids a resident rendering helper. A separate marker requests exclusion from Windows history and sync. Prepare both movable allocations and the owner window before clearing. Stop on marker failure. An image failure after clearing can leave only the marker. Never assume recovery of previous data or automatically repeat an operation after ownership transferred.
- The [file publisher](../SECURITY.md#explicit-outputs) rejects implicit or remote paths and unsafe aliases. It creates a new file without sharing beside the requested destination, flushes the encoder and buffered writer and publishes by handle with replacement disabled. A directory must already exist and be trusted. Permissions are inherited. A process crash or failed cleanup can leave a temporary file. No durability or universal filesystem atomicity claim.
- The only new direct Rust dependency is [png 0.18.1](https://docs.rs/png/0.18.1/png/). It adds ten active releases counting itself, including two miniz_oxide versions. All offer MIT licensing. The optional zlib-rs entry is in the lockfile only on this build. No general image library, other codecs, async runtime or new executable. The existing windows-sys 0.61.2 features now include DataExchange, Memory, WindowsAndMessaging and FileSystem. StationsAndDesktops is for tests and instrumentation. The first test build includes dependency compilation. There is no isolated estimate of incremental build or load cost.

## Verification and failure coverage

Formatting, frozen release build, Clippy on all targets with warnings denied and the final 15 library plus two file integration tests passed. The focused run omitted earlier capture experiments. The [prebuilt controller](../../tests/check_outputs.py) then ran selected ignored tests separately. [Commands and requirements](../TESTING.md#image-outputs) include safe reproduction.

- **Verified** exact RGB, dimensions, orientation, varying X, nonzero padding, odd widths, one pixel, a 511 × 241 crop across the 1920 seam, gradients, solid color, high entropy, 1080p and dual-width fixtures. GDI+ decoded every file to opaque pixels. CRC and RGB8 checks allowed only IHDR, IDAT and IEND. The source remained unchanged. Fixtures and PNGs were deleted after evaluation.
- **Verified** one winner in a two-writer race, existing file unchanged, Unicode path, missing parent left absent, invalid paths rejected, temporary cleanup and a real disposition failure on a test-owned handle lacking delete access. A transient injected storage-full error while writing IDAT, short writes and deliberately incomplete encoder input exercised failure handling. The sink preserves the first write error even when a chunk destructor ignores it. No actual disk exhaustion, hostile directory changes or process crash was induced.
- **Verified** native GlobalAlloc/Lock/Unlock readback of an unpublished DIB, zero padding, real competing clipboard opens ending in bounded unavailability, and 18 preparation and release cycles. Allocation, lock, owner-window and marker/image submission failures were simulated. Submission tests use a substitute receiver. The contention check only opened and closed the clipboard.
- **Deferred** real EmptyClipboard and SetClipboardData, post-transfer cleanup fault, exclusion behavior, actual reader interoperability and paste after process exit. [Window stations](https://learn.microsoft.com/en-us/windows/win32/winstation/window-stations) have distinct clipboards. [CreateWindowStationW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createwindowstationw) returned access denied (5) for a new named station. An unnamed create-only probe found an existing station (183). The interactive clipboard was occupied. No escalation or destructive fallback. The [private reader](../../tests/output_station.py) is designed to check CF_DIB, the marker and a synthesized bitmap after the publisher exits. This path remains unexecuted.
- All four measured process instances exited successfully with matching identity and no forced stops. No test process or temporary output directory remained. No installation, OS setting change, network functionality or personal pixel artifact was introduced.

## Compression choice

Use **DEFLATE level 1 with adaptive filtering** initially. The [first run](phase_2_2/outputs.jsonl) compared Fast with Balanced. Fast expanded the 641 × 479 high-entropy image to 1,258,073 bytes for 921,117 raw RGB bytes. This justified one [three-way PNG-only run](phase_2_2/compression.jsonl) with rotating order. The table shows nearest-rank medians in milliseconds and encoded bytes in that run. Each repeated size was constant within its mode.

| Fixture | n per mode | Fast ms / bytes | Level 1 ms / bytes | Balanced ms / bytes |
| --- | ---: | ---: | ---: | ---: |
| 1920 × 1080 indexed | 5 | 11.47 / 35,432 | 15.59 / 34,470 | 38.55 / 8,738 |
| 3840 × 1080 indexed | 5 | 22.72 / 66,978 | 26.25 / 63,516 | 66.60 / 15,042 |
| 641 × 479 entropy | 3 | 9.00 / 1,258,073 | 17.84 / 922,698 | 59.21 / 921,996 |
| 319 × 211 gradient | 1 | 2.17 / 59,210 | 2.40 / 1,915 | 3.41 / 711 |

Fast consistently saved time in the repeated groups. Level 1 avoided 335,375 bytes on the entropy case and added a paired median 3.22 ms on the dual fixture versus Fast. Balanced produced smaller files at greater cost. Level 1 also lost to Fast on both metrics in the single solid case. Revisit with broader content if storage size becomes decisive.

## Timing, memory and uncertainty

On this Windows 11 x64 build 26300 host, the project drive was local NTFS. Reused the [Phase 2.1 hardware inventory](PHASE_2_1_REPORT.md#10-native-configuration-coverage). Rust/Cargo 1.100.1 MSVC release binaries, repeated calls, OS caches uncontrolled. No capture, launch or independent decode time in the per-call totals. The observer checked common compiler names before each batch. First preflight CPU was 39.16%. Clipboard preparation ran at 39.86% and first PNG at 52.14% host CPU. Second preflight sampled 79.56–91.94% and the second PNG process ran at 81.53%. Treat this as loaded. Compare modes within a run. Spot checks cannot rule out every competing workload.

| Level 1 median, ms | BGR to RGB | Encoder residual | File operations | Cleanup | Whole call |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1920 × 1080 | 3.13 | 11.29 | 0.98 | 0.17 | 15.59 |
| 3840 × 1080 | 5.89 | 18.56 | 1.39 | 0.27 | 26.25 |

File operations cover validation, creation, buffered writes, flush and rename. Cleanup includes closing and releasing staging resources. Residual time includes encoder and loop overhead. Row clocks and external sampling perturb these observations. Do not add independent medians. The [summary](phase_2_2/summary.json) retains counts, minima, medians, p95, descriptive p99 and maxima, including the first run's 81.22 ms dual Fast outlier. Samples are insufficient for tail guarantees.

Clipboard preparation including allocation, conversion and HWND creation took 4.31 / 7.26 ms median for 1080p / dual. Unpublished cleanup took 0.93 / 1.91 ms. Whole calls took 5.25 / 9.03 ms. Publication is absent and recorded as null. No image bytes transferred to the OS in this study.

For dual width, input plus DIB plus marker totals 29,030,441 logical bytes. PNG input plus four RGB rows totals 16,634,880 bytes, plus a 2 MiB working allowance. The [256 MiB admission policy](../ARCHITECTURE.md#live-bytes) is per operation. The estimates exclude allocator overhead, retained sources and independent work. The codec uses internal infallible allocations. There is no hard process cap.

| Harness | Samples | Highest sampled private WS | Highest sampled private commit | Observed peak WS | Process CPU ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Preparation | 4 | 22,278,144 | 32,174,080 | 37,695,488 | 171.875 |
| First PNG | 25 | 17,797,120 | 18,726,912 | 23,236,608 | 875 |
| Three-mode PNG | 29 | 17,797,120 | 18,731,008 | 23,285,760 | 1,203.125 |

Memory values are bytes. Process counters include setup and oracle work and can miss short peaks. No progressive growth appeared at operation boundaries. Handle counts rose once from 62 to 88 on preparation and from 62 to 64 in each PNG process. GDI and USER counts stayed at zero and two. Attribution of the initial handle changes is open.

## Build and evidence audit

BuildMgr Balanced managed compilation one stage at a time. Seconds include child work in the managed column. Cargo elapsed is nested. Ordinary prebuilt runs executed directly after builds.

| Stage | queueSeconds | admissionSeconds | Managed seconds | Cargo elapsed |
| --- | ---: | ---: | ---: | ---: |
| Initial release tests | 0.008 | 0.769 | 62.14 | 55.04 |
| Initial Clippy | 0.010 | 1.600 | 8.17 | 7.85 |
| Three-mode release tests | 296.802 | 252.291 | 64.35 | 60 |
| Default release library | 0.005 | 2.346 | 11.02 | 10.21 |
| Final Clippy | 0.010 | 2.359 | 5.26 | 4.99 |

[Independent review](phase_2_2/REVIEW.md) confirmed 300 distributions and 90/90 decode verdicts. The [offline replay](../../tests/replay_outputs.py) reproduced the saved summary and rejected altered sequence, pixel verdict and completion records. Replay cannot recover deleted pixels. Build inputs are locked. Reproducible binary identity across clean builds was not tested.

## Decisions and follow-up

The lead selected 24-bit DIB with a privacy marker, four open attempts with three 5 ms sleeps, the 256 MiB output admission checks, local .png paths under trusted directories, by-handle publication, level 1 and the small synthetic comparison. These choices do not establish universal compatibility or change the performance objectives. The conversion and streaming encoder logic is independent of native Windows handles. Wayland offers and X11 selections need separate handoff and lifetime verification.

Before relying on clipboard persistence, run the private consumer checks in an authorized isolated environment. **Proposed Phase 3** after owner authorization would connect the approved DIB overlay and worker lifecycle to the capture library, dispatch each chosen output after confirmation, expose partial success and remeasure activation, cancellation and cleanup. No Phase 3 implementation started.

## Local commits

- `0788a2a3da7336451a9748753b7f19df0ecd020a` — library and local file tests
- `c0b6bea393649950ac896336c3e1e917aa1bf472` — fixtures, output series, analysis and independent review

Resolve this report's commit with `git log -1 --format=%H -- docs/research/PHASE_2_2_REPORT.md`.
