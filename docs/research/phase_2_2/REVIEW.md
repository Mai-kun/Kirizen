# Independent review · Windows output

I wrote the first [synthetic workload](../../../tests/outputs.rs) and reviewed the production output code separately from its authors. The lead extended the encoder comparison to three modes and owned builds, process launch, native execution, independent pixel decoding and primary reporting.

## Code and ownership

- [Clipboard](../../../src/clipboard.rs) borrows checked top-down rows and emits an opaque bottom-up 24-bit CF_DIB. Each row copies exactly three bytes per pixel. The zeroed movable block supplies deterministic DWORD padding. The maximum source length bounds signed header dimensions. The checked request includes the source stride, DIB header and payload, and a one-byte marker. Neither allocator rounding nor synthesized OS formats count as application pixel payload.
- The synchronous session owns its message-only window, both global allocations and any successful clipboard open. The mutable image slice ends before unlock. The final zero-return unlock is distinguished from failure by last error. Each successful [SetClipboardData](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setclipboarddata) independently disarms the corresponding allocation. A failed image offer can leave only the exclusion marker. A cleanup error after image transfer must not trigger a retry. The four-open limit bounds deliberate waiting only. A persistent native cleanup failure remains possible.
- [PNG](../../../src/export.rs) zips one RGB row against the corresponding source row. Extra BGRX padding and reserved X never enter the encoded row. The conversion row and the codec's previous, current and filtered rows cost twelve bytes per column. The separate compressor and I/O allowance is an estimate. The codec uses internal infallible allocations. I inspected the pinned [encoder source](https://docs.rs/png/0.18.1/src/png/encoder.rs.html) for finalization behavior. Its chunk destructor ignores a flush error. Kirizen records sink failures independently and exercises a transient IDAT failure, short writes and incomplete input.
- Windows staging uses exclusive creation, no sharing, a live handle with delete access and directory handles held during the operation. The aligned, initialized [rename packet](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_rename_info) fits the bounded UTF-16 destination. Its replace field is zero. Failure cleanup targets the same handle. The directory must be trusted. Neither inherited permissions nor a successful rename promise privacy in a shared or synchronized directory, crash durability or recovery of an orphan after process death.

## Dependencies and measurement design

I compared the local normal dependency tree with the lockfile, cached archive checksums and manifest license declarations. Adding png 0.18.1 brings ten normal releases counting png itself and both miniz_oxide versions. Each offers MIT terms. The optional zlib-rs entry is absent from the active tree. This check covers declared licenses and package identity. It does not audit all upstream source or replace a release notice review.

Fast and Balanced both use adaptive prediction in this version. Fast uses fdeflate, Balanced uses flate2. The workload reverses the order within successive pairs and times the output call without fixture generation or the final source check. Timed file operations include buffered writes and publication. OS cache writeback can continue afterward. I used fresh synthetic pixels with varying X and nonzero source padding. The seam case crops a 3840 × 1080 fixture and drops its original before output. Whole-process peak memory can still include fixture setup. No real desktop pixels are necessary.

## Independent replay of the first series

I parsed the [observations](outputs.jsonl) with separate Python calculations. I checked the SHA-256 values against both local test executables before the next build, sequential process lifetimes, exit codes, sample creation identities, fixture order, strides, offsets, payload sizes, paired modes and timing bounds. I reproduced all 151 resource and trial distributions, including the empty publication timing groups. All three processes exited normally. No mismatched identity, missing trial or forced termination appeared. Both GDI and USER counts stayed at zero and two respectively at trial boundaries. Process handles rose once from 62 to 88 during the first preparation and from 62 to 64 during the first PNG operation in the other process. They then stayed flat at the remaining 17 and 35 trial boundaries. These observations exclude progressive growth at the sampled boundaries only. They do not identify the handles.

The [controller](../../../tests/check_outputs.py) checked PNG chunk structure, CRCs, RGB8 and independently decoded each file using Windows GDI+. My replay matched 36 successful output rows to 36 exact, metadata-free decode verdicts. The final row records directory cleanup. Replay can check those verdicts and the oracle implementation. It cannot decode deleted files again.

Each cell below gives the nearest-rank median total duration in milliseconds and the output byte count. Each size was constant within its group. Paired differences were computed before ranking. No timing component was subtracted from the wall duration.

| Fixture | Pairs | Fast | Balanced | Fast minus Balanced, ms | Faster Fast calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| Indexed 1920 × 1080 | 5 | 11.3245 / 35,432 | 40.0913 / 8,738 | −29.6619 | 5 |
| Indexed 3840 × 1080 | 5 | 20.7993 / 66,978 | 59.4900 / 15,042 | −36.6364 | 4 |
| Entropy 641 × 479 | 3 | 30.0457 / 1,258,073 | 52.6282 / 921,996 | −22.5825 | 3 |

PNG host CPU was 52.14%. The slowest Fast dual trial took 81.2165 ms including 60.6465 ms in the file operations bucket. Fast reduced typical elapsed time on the repeated workloads, but produced larger files. The single 319 × 211 gradient yielded 59,210 versus 711 bytes. These synthetic cases do not establish likely size ratios for a user's screenshots or support any tail guarantees.

Clipboard preparation ran 18 times at 39.86% host CPU. At 1920 × 1080 and 3840 × 1080 the median calls including cleanup took 5.2460 and 9.0289 ms over five observations each. The corresponding requested DIB sizes were 6,220,840 and 12,441,640 bytes, plus one marker byte each. These blocks were freed locally. No clipboard transfer occurred in these timings. Observed peak process working set counters reached 37,695,488 bytes across four preparation samples and 23,236,608 bytes across 25 PNG samples. Short operations can escape external sampling.

The contention subject exercised competing opens without reading, clearing or replacing the interactive clipboard. Windows rejected creation of the isolated [window station](https://learn.microsoft.com/en-us/windows/win32/winstation/window-stations) with error 5. The private publisher and reader did not run. Real publication time, persistence after exit, history exclusion and application interoperability remain unverified. The preparation and injected rejection checks cannot establish those properties.

## Independent replay of the three-mode comparison

The [PNG-only run](compression.jsonl) added DEFLATE level 1 with the same adaptive filter and rotated the encoder order. The new executable matched its SHA-256. I independently checked process identity, sample intervals, order, dimensions and bytes, all 54 exact decode verdicts, termination and cleanup. All 149 distributions matched my independent calculations, bringing total coverage to 300 distributions and 90 decode verdicts across both series. The second PNG process showed 62 handles before the first operation and 64 at all subsequent trial boundaries with unchanged GDI and USER counts. Its 29 external samples observed a peak working set counter of 23,285,760 bytes.

| Fixture | Repetitions per mode | Fast ms / bytes | Level 1 ms / bytes | Balanced ms / bytes |
| --- | ---: | ---: | ---: | ---: |
| Indexed 1920 × 1080 | 5 | 11.4722 / 35,432 | 15.5917 / 34,470 | 38.5478 / 8,738 |
| Indexed 3840 × 1080 | 5 | 22.7220 / 66,978 | 26.2491 / 63,516 | 66.6048 / 15,042 |
| Entropy 641 × 479 | 3 | 8.9977 / 1,258,073 | 17.8434 / 922,698 | 59.2098 / 921,996 |

This was a loaded run at 81.53% host CPU. Compare medians within the run only. Fast finished earliest and Balanced finished last in all 13 repeated comparisons above. Level 1 added a paired median 4.7090 ms, 3.2186 ms and 8.0875 ms respectively over Fast. It saved 335,375 bytes on the entropy fixture and produced 1,915 bytes on the gradient where Fast produced 59,210. On the solid fixture Fast was both smaller and quicker than level 1. I support level 1 as the initial compromise to avoid the largest expansion with modest extra latency on the large indexed images. Balanced remains attractive when size dominates. The sample cannot settle preferences for all content or filesystems.
