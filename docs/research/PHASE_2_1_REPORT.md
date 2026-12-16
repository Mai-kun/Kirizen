# Phase 2.1 · Production visible SDR capture core

## 1. Executive summary

The root package implements one synchronous Windows visible SDR capture request and checked in-memory cropping. [ADR 0003](../adr/0003-visible-sdr.md) is Accepted for this initial path. The earlier [50 ms and 16.7 ms activation misses](PHASE_1_4_REPORT.md) stand. Library acquisition excludes launch, presentation and interaction.

The complete matched comparison passed 24/24 production requests and 24/24 controls, with exact source and crop RGB. At 93.36% host CPU the production median to frozen pixels was 49.83 ms and the control median was 50.12 ms. This loaded sample shows no consistent acquisition regression. It cannot establish a speedup or an idle-machine baseline.

## 2. Engineering assignments

The lead verified a clean checkout at `117d779cd082f668227a5f94155a7da487ba310a`, set the shared interface and delegated three concurrent assignments in the same checkout.

- A, geometry21, owned the image model and platform-independent tests.
- B, win21, owned Windows discovery, eligibility, DIB acquisition, lifetime and injected failure tests.
- C, qa21, owned the indexed pixel and performance comparison, independent safety review and evidence verification.
- The lead owned the manifest, public library entry, integration review, fixture controller, process accounting, primary analysis, builds, desktop runs and documentation.

## 3. Production structure

One [Cargo package](../../Cargo.toml) with [locked inputs](../../Cargo.lock), [library root](../../src/lib.rs), [image logic](../../src/image.rs) and [Windows integration](../../src/windows.rs). No new executable, workspace or changes to the earlier experiments. Default production code depends directly on windows-sys 0.61.2 on Windows. The separate [integration test](../../tests/native_sdr.rs) imports the original region acquisition module by path and uses its JSON dependency only for testing.

## 4. Public capture interface

Use `kirizen::windows::discover()` for an eligibility inspection. A full-desktop request calls `kirizen::windows::capture()` and gets its own fresh source. Inspect `frozen.source()`, convert physical points with the source layout and origin, form an image-local rectangle and call `frozen.view().crop(rect)`. Keep the resulting `OwnedImage` and consume the source with `frozen.close()` to observe release errors. The API returns typed `CaptureError` and `ImageError` values. [Ownership and eligibility](../ARCHITECTURE.md#visible-sdr-library) define caller responsibilities.

## 5. Image and geometry invariants

The invariant format is top-down BGRX8. Ignore X when comparing RGB and replace or omit it before future export. Geometry validates complete rows including final padding. A borrowed slice carries its validated layout. Independent metadata must agree in width, height and stride even at equal byte counts. The native source never accepts replacement dimensions. Normalize reverse drag endpoints separately from validated half-open rectangles. A crop is packed, excludes padding and contains no native handle.

## 6. Native capture

Temporarily use the calling thread's [PMv2 context](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setthreaddpiawarenesscontext). Match [active display paths](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-querydisplayconfig) to physical monitor geometry. For each target request [advanced color information v2](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/ne-wingdi-displayconfig_device_info_type). Windows SDK 10.0.26100.0 `wingdi.h` defines request 15 and the 36-byte packet absent from these bindings. Require an explicit SDR mode and inactive advanced color. Reject HDR, WCG, ambiguous status and failed queries. The header alone does not establish support on every Windows 11 release.

The validated rectangle goes directly to a private, initialized [DIB](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-createdibsection) using SRCCOPY and CAPTUREBLT. Flush, detach, release DCs and compare the rediscovered topology before returning any pixels. A failure ends this path without another capture API. Respect OS masking. Black pixels cannot establish a denial.

## 7. Resource ownership and unsafe code

Only the platform module in production contains unsafe operations. It checks display counts, indices and union tags, uses local sized buffers and holds DCs and bitmap on the calling thread. Acquisition guards release DCs before the bitmap on early exits. No Rust pixel slice exists during GDI writes. The immutable view cannot outlive its owner. Explicit close reports failure and Drop attempts cleanup on abandonment. [Independent review](phase_2_1/REVIEW.md) covers these boundaries and test instrumentation.

## 8. Correctness and failure paths

Rust and Cargo 1.100.1, x86_64-pc-windows-msvc, frozen release profile. Formatting passed. Clippy initially flagged a fixed-size chunk loop in the pixel oracle. Changed it to `as_chunks::<4>()` and passed all targets with warnings denied. Seven library tests and both imported region tests passed. These cover one-pixel and reverse seam crops, padded rows, reserved X, storage and shape mismatch, invalid rectangles, overflows, combined byte budget, color states, exact rectangular coverage and adapter identity. The two desktop tests require the [covered fixture](../TESTING.md#capture-core) and run separately.

BuildMgr Balanced used one stage at a time. Times below are seconds. Managed time includes children. Cargo elapsed is nested within it. The initial default library artifact was present but its final timing line was unavailable. The test queue estimate uses the observed start time and elapsed job status. No missing timing was counted as zero.

| Stage | queueSeconds | admissionSeconds | Managed | Cargo elapsed |
| --- | ---: | ---: | ---: | ---: |
| Initial default library | ~1,150 | unknown | unknown | unknown |
| Initial Clippy, failed lint | 11.538 | 0.786 | 12.54 | unknown |
| Locked release tests | ~175 | unknown | 75.20 | 67 |
| Final Clippy | 196.258 | 0.782 | 3.14 | 2.15 |
| Cached default release confirmation | 3544.454 | 0.842 | 3.46 | 0.92 |
| First desktop controller, incomplete | 20.461 | 0.773 | 11.72 | n/a |

Both desktop runs used the same prebuilt harnesses. In the [first run](phase_2_1/managed-incomplete.jsonl) both subjects passed and exited. After the final scene check, the inherited observer failed its BuildMgr ownership check while collecting the last load sample. The controller returned 1 and the file lacks the end marker. Retain the 48 successful rows and three fault rounds separately. Their request medians were 36.8957 ms control and 37.3091 ms production at 47.92% host CPU. They do not enter the complete comparison.

Under the updated workstation policy, ran the ordinary prebuilt desktop tests directly. The controller now checks compiler visibility and global load without assuming exclusive ownership of a build slot. The [complete run](phase_2_1/native.jsonl) exited successfully. No compiler was visible at the two launch checks or final check. These spot checks cannot rule out every competing process.

The verified synthetic 3840 × 1080 desktop included a fully opaque layered window on the left monitor. Every trial checked all 4,147,200 source pixels and all 1,044,000 pixels in a packed 1800 × 580 crop spanning the seam, including the layered area. The crop remained exact after the native source was released. No failed requests, timeouts, forced stops or RGB mismatches occurred in the complete series.

Three rounds exercised seven injected failures each. These substituted screen DC, compatible DC, bitmap, selection and BitBlt failure, an interrupted explicit cleanup followed by Drop, and a changed target ID. DPI context and GDI counts were restored. Successful cycles also exercised explicit close, discard and invalid crop. Each round ended with zero GDI objects and 64 handles. In the timing harness each request went from zero GDI objects to one and back to zero, with 64 process handles at each observation. Both test processes exited with matching creation identities. No persistent integration, file or clipboard output of captured data, input injection, forced trimming or networking was added. Real hardware failures and allocator exhaustion were not induced.

Independent replay matched all 32 summary distributions and both local binary hashes. The lead also replayed the saved file and verified rejection of the incomplete run and in-memory changes to PID, mismatch count, timestamp order and GDI object balance. No saved pixels were available for a second visual inspection.

## 9. Memory and performance regression

The [replay summary](phase_2_1/summary.json) uses the project nearest-rank convention. The 24 alternating pairs ran in one release test process, with AMD64 Windows MSVC binaries, repeated calls, filesystem cache uncontrolled and no launch interval. Each path includes its own discovery and recheck. An untimed eligibility guard before each trial can warm OS state. The first valid frozen boundary F was credited only after exact verification outside the intervals. No timestamps were adjusted. See [test commands](../TESTING.md#capture-core).

| Interval, ms | Region p50 | Library p50 | Region p95 | Library p95 |
| --- | ---: | ---: | ---: | ---: |
| Request through F | 50.1219 | 49.8335 | 66.9367 | 65.2550 |
| Initial discovery | 0.0164 | 0.0302 | 0.0531 | 0.1344 |
| DC, DIB and initialization | 8.3953 | 7.4050 | 13.1205 | 18.9237 |
| BitBlt | 41.9759 | 41.6321 | 53.6120 | 47.4043 |
| Blit return through F | 0.1151 | 0.1910 | 0.2369 | 0.4906 |
| Owned crop | 3.1959 | 2.2138 | 3.8564 | 2.8370 |
| Release native source | 2.0633 | 2.0586 | 3.0521 | 2.7583 |

Production finished first in 15/24 pairs. Paired request differences ranged from −20.4992 to +15.9973 ms with median −1.7394 ms. Absolute ranges were 38.9134–67.2175 ms for the control and 43.5716–68.3551 ms for production. Descriptive p99 equals the maximum for each path. The tails are poorly resolved. BitBlt dominated both paths. Setup p95 was higher in production but setup was faster in 12/24 pairs with a −0.0051 ms paired median. The library's stricter validation adds work at both ends. Its median flush and detachment interval was 0.0823 ms and revalidation through return took 0.1058 ms. No evidence warranted removing safety checks or adding an alternative path.

Both paths initialize one 16,588,800-byte DIB, blit directly, perform zero additional full-image transfers and copy 4,176,000 selected bytes once. Simultaneous pixel payload was 20,764,800 bytes. Production crop took less time in 24/24 pairs with a median paired saving of 0.9791 ms. The control rereads the crop internally. Both results were independently verified outside the crop timer. The comparison includes that difference in work.

Three preflight windows saw 75–92% CPU. GPU spot readings immediately before and after the timing harness were 18% and 20%, disk queue zero. These counters represent the host. A Python QPC pair took 1.7 µs median over 30 samples. This does not isolate native timestamp overhead. The 10 MHz clock, scheduling, external observation and the control's internal event log limit precision. The process used 2,093.75 ms CPU including the pixel oracle. Fifteen external samples saw five threads, maximum sampled private working set 21,438,464 bytes, total working set 46,493,696 and private commit 21,942,272. Observed peak counters reached 55,812,096 bytes working set and 21,966,848 bytes commit. These are shared harness observations across both paths. Sampling can miss peaks. No per-path GPU allocation or idle-listener claim follows.

## 10. Native configuration coverage

Windows 11 x64, locally reported 26H2 build 26300.10251, six-core x64 CPU, 12 logical processors, 16 GiB RAM and discrete NVIDIA GPU. Both 1920 × 1080 SDR displays are at 96 DPI, unrotated. Primary at x=0 runs at 144.001 Hz, left at x=−1920 at 74.973 Hz. The tested host does not settle the Windows release floor.

## 11. Linux implications

Checked row access, image-local rectangles, reserved-channel handling and crop ownership have no Windows API dependency. A signed desktop origin is an input to a transformation only when the source provides it. Wayland grants and stream geometry need their own validation. X11 visibility, capture restrictions and color semantics also remain separate. No portability framework or Linux implementation was introduced.

## 12. Remaining limitations

The synchronous native call has no deadline or interruption guarantee. Cancel before starting or discard the returned source. A persistent native release failure can defeat best-effort cleanup. Two matching snapshots cannot exclude a transient topology change or prove atomic exposure across outputs. Restrict use to explicitly authorized whole-desktop requests. Gaps, overlaps, rotation and multiple adapters are rejected here. Real HDR, WCG, mixed DPI, hotplug, hardware faults, secure desktop, translucent composition and protected-content behavior remain unverified. No isolated windows, color conversion, output or UI.

## 13. Engineering decisions within scope

Retain the experimental 256 MiB cap as a stricter per-operation limit on source plus one crop. Preserve the 32-output and signed 16-bit positive extent limits. Bound display metadata at 96 modes. Choose a fixed-format layout, scoped thread DPI, conservative rejection of unverifiable state, optional timing markers and a single-process paired test. Caller-retained images and concurrent requests require separate budgeting. No change to a product performance objective.

## 14. Proposed Phase 2.2

After separate authorization, start with the owned crop alone. Normalize reserved X, choose and justify one lossless local format and an interoperable Windows clipboard representation, verify independent decode and paste after exit, and test path collisions, permission failure, full disk, clipboard contention, cancellation and partial success. Measure conversion, peak bytes, handoff and publication separately. Keep destinations explicit, offline and independent of history. No Phase 2.2 or Phase 3 work is authorized here.

## 15. Local commits

- `533c60461d05578b7403c802869c292d07200bf2` — accepted scope and authorization
- `d0a8afdbf837cf2102d801ae7a5a9dd793706c9d` — capture library and unit tests
- `7f4548e48a6f35106cf7aa4f74400e58569404b4` — native fixture, comparison, replay and independent review

Resolve the report commit locally with `git log -1 --format=%H -- docs/research/PHASE_2_1_REPORT.md`.
