# Phase 7 · Windows recording and native UI

## Executive summary

Four runnable Windows x64 binaries implement on-demand recording, themed OCR, more discoverable local history and antialiased native controls. The release gate passed for the Rust suite and selected native workflows. Qualification is partial. In particular, both all-desktop tests without a cursor were refused, full-rate recording was workload dependent, and physical audio synchronization was not tested. See [attempt notes](phase_7/attempts.jsonl) for setup interruptions. No owner media was used. The existing screenshot latency targets remain missed and the listener exceeds its memory goal after tray menu use. Phase 8 has not begun.

## Scope and owner baseline

The owner accepted Phase 6 qualitatively. Updated Settings and Editor were generally satisfactory. Live sizing and automatic Fit were corrected, activation felt fast, editing felt perfectly smooth, and advanced tools and OCR worked. The owner could not find History. History, scrolling capture, color sampling and additional image formats were not manually verified. Pixelated icons, switches, jagged controls, rectangular focus outlines, the bright OCR dialog in dark mode and poor History discovery were reported defects. This feedback belongs to the previous build.

## Architecture and implementation

[ADR 0008](../adr/0008-recorder.md) defines the visible SDR source, driver limits, clocks, bounded pipeline, output ownership and failure model. The fourth executable isolates media work and remains closed for ordinary screenshots. Settings and tray commands resolve the sibling through the current executable directory. Recording does not use a hidden clipboard, intermediate screenshots or the listener's worker slot. No isolated windows, streaming, remote services, video editor or Linux backend.

The recorder targets a dragged region, one physical monitor or the current supported visible desktop. The picker previews a signed rectangle across the seam. Output can be scaled down and even-aligned without sampling outside the source. MP4 requests H.264 Main with optional AAC. WASAPI enumerates active endpoints and starts only selected sources at recording time. Automatic hardware negotiation and software preference are distinct settings. The UI lists registered candidates without implying successful negotiation. GIF uses adaptive palettes with two speed choices. Media controls are per console. Stop before countdown ends cancels. Closing during recording requests finalization.

Screen capture uses sequential DXGI Desktop Duplication crops. Native staging, a packed cache and bounded CPU conversion favor a common GIF/software path. Nominal frame times use an absolute clock with pause intervals removed. A queue of three complete frames applies backpressure. Skipped slots extend an existing packet while retaining its audio. Acquisition and encoding live on separate MTA workers. UI closure during work leaves a visible finishing state. The console requests compositor exclusion before launching acquisition. Avoid exposing other apps or private data in the rectangle.

### Native interface

Source review found binary edge coverage in RoundRect, Ellipse and MoveToEx/LineTo paths, including integer-scaled icon vertices. The old OCR prompt built its own legacy dialog independently of the editor palette. See [DESIGN](../DESIGN.md) for the selected vector coverage and compositing technique. Native text and input remain in place. Focus uses a smooth stroke. Oversized surfaces use bounded tiles. A contrasting black or white foreground follows relative luminance on primary controls. Dialog fallbacks, native lists, system menus and the resource-minimal listener retain some OS styling. The capture overlay stays on its existing GDI path.

The OCR result uses a resizable themed dialog and a read-only Unicode edit, with language buttons and separate selected-text and full-text commands. Recognition remains local and on demand. A close request during recognition keeps pumping messages until WinRT returns. History previously appeared under Files. Now use **History and files** in Settings or **History** on the tray. History is still off by default. Local originals can survive a canceled save or a later redaction. Disabling storage stops additions. Deletion remains separate.

## Engineering ownership

Eighteen specialist assignments ran in dependency waves. The lead owned shared contracts, Cargo files, session integration, capture clock, queue, GIF, staging, console, synthetic runner, final fixes, qualification, documentation and delivery. Three specialist slots were available alongside the lead. Peak concurrency was three delegates, four agents including the lead. Exclusive assignments used one checkout, no extra worktrees.

| Work | Delegates and ownership |
| --- | --- |
| Independent media paths | mf7 Media Foundation writer, dx7 output duplication and pointer composition, audio7 WASAPI and mixing |
| UI foundations and clients | vector7 coverage primitives and toolbar, settings7 Settings, ocr7 recognition dialog, region7 live picker |
| Integration and secondary surfaces | tray7 listener and menu, browser7 History, notice7 modal prompts, color7 sampler |
| Verification code | decode7 reader, visual7 UI and OCR probes, historyqa7 disposable history journey, controlsqa7 recorder UI probes |
| Independent static review | review7 recording, uireview7 native controls, evidence7 integrated source and evidence |

The lead executed all formatting, builds, tests, native probes, benchmarks and packaging. No delegated execution violation observed. All handoffs were execution-unverified. The first recorder build exposed a missing Win32 constant and an encoder error type mismatch. An intermediate all-target build saw inconsistent publication interfaces because the lead edited them while compilation was in progress. A missing RECT import and five lints were also corrected. Final Rust sources were held stable during the integrated gate.

Review identified pause acknowledgement, premature shutdown with a full queue, possible publication after timeout, DPI failure while recording, contrast, oversized focus cues and busy OCR dismissal. Corrections include acknowledging pause after resource release, a bounded queue drain, a publication interlock, cleanup before indicator destruction and retaining a responsive closing dialog. Native driver calls can still block. Stage files require trusted private folders because the encoder closes the stream before handle-based publication.

## Security and dependencies

New locked packages are gif 0.14.2, weezl 0.1.12 and color_quant 1.1.0. Their MIT notices are included in [third-party notices](../../THIRD_PARTY_NOTICES.txt). [Inventory](phase_7/licenses.json) covers all 42 external root-lock packages. The existing Windows bindings gain the API features needed by the recorder. No FFmpeg, drivers or system components were installed. No claim of codec patent clearance. The [release review](../adr/0008-recorder.md#release-and-portability) stays open.

Engineering choices without specific owner direction include session-only media settings, Ctrl+Alt+F10/F11 defaults, two-hour active MP4 ceiling, up to 30 seconds for GIF, CPU resampling for image scaling, the 30 ms endpoint alignment delay, the storage reserve and limits in ADR 0008, the short queue, and retaining incomplete output on error. Keep these provisional until owner review.

## Verification boundaries

See [reproduction steps](phase_7/REPRODUCE.md), [build and test transcript extract](phase_7/gate.txt), [comparison matrix](phase_7/PARITY.md) and [binary inventory](phase_7/imports.jsonl). Formatting, locked release Clippy with warnings denied, the single-threaded integrated timing-feature release suite and the ordinary four-binary release build succeeded. The suite passed 97 tests with 15 ignored. The test job waited 220.786 s in the BuildMgr queue, 0.771 s for admission and ran for 231.47 s. These delays are unrelated to application startup.

The [five on-demand profiles](phase_7/profiles.txt) all passed, including three exact synthetic recognitions in each of English and Russian. [ImageMagick](phase_7/decode.txt) verified black replacement and minimal PNG chunks, exact PNG and WebP gradients including alpha, and bounded JPEG error (maximum 5 and 4 channel levels at quality 60 and 90). Its first wrapper timed out at 90 s. The same files completed on a separate decode. [Clipboard preparation](phase_7/clipboard-prepare.txt) passed without opening the clipboard. The contention test and three private-station tests were deliberately omitted. Prior owner paste-after-exit evidence stands. No new application interoperability, clipboard cloud exclusion or selected-text clipboard transfer claim.

The listener grew from 291,328 to 296,960 bytes on disk, Settings from 356,352 to 373,760 and capture from 1,070,080 to 1,167,360. Only the 601,600-byte recorder imports D3D11, DXGI, mfplat and mfreadwrite. Direct imports alone cannot establish resident memory or exclude dynamic loads. No launch benchmark includes compiling or signing the binaries.


## Local release and owner acceptance

Keep all four release files together. These commands start the ordinary Windows builds without test harnesses or installation.

```powershell
& '.\target\release\kirizen-recorder.exe'
& '.\target\release\kirizen-settings.exe'
& '.\target\release\kirizen.exe'
& '.\target\release\kirizen-listener.exe'
```

- Open Settings, navigate by Tab in both languages and inspect the focus ring, toggles, menus and editor icons. Check OCR in dark mode, resize it and try Copy selected and Copy all only if you intend to change the clipboard.
- In **History and files**, inspect the off state and storage location. With harmless content only, opt in, Apply, capture and reopen History from Settings and the tray. Check preview, edit, export and deletion. Disable and Apply. Check that subsequent captures add nothing.
- Start **Screen recording**, leave audio off and record a disposable region to a new MP4. Check the countdown, pointer preference, status and playback. Pause and resume with Ctrl+Alt+F10, stop with Ctrl+Alt+F11. Check that the panel is absent from playback. Try a short silent GIF. Check a monitor and the seam with harmless content only.
- Only if everyone consents, choose an intended audio endpoint and verify a synchronized visual and audible cue, then repeat with both inputs. Close the recorder explicitly. Exit the optional listener with Ctrl+Alt+F9. Confirm no unintended workers remain.

Phase 8 proposal only: resolve outstanding device, accessibility and performance gates, review third-party and codec distribution rights, qualify clean portable and installer layouts, signing, rollback and supported Windows versions. No release preparation or Linux implementation is authorized here.


## Native results and visual evidence

The [independent review](phase_7/REVIEW.md) covers the initial fixture and integrated source. Final GUI runs used temporary portable preferences and synthetic imagery at native 96 DPI, two 1920 × 1080 SDR displays, left origin −1920, nominal 144 and 75 Hz. These are functional observations during unrelated workstation load. They do not measure display scanout. The first UI request stopped at the input activity guard before launching anything. No tests changed startup behavior or wrote the owner's clipboard.

| Inspection | Before | Phase 7 native evidence |
| --- | --- | --- |
| Settings | [English](phase_6/final/ui/settings-light.png) | [Light](phase_7/ui-final/settings-light.png), [dark](phase_7/ui-final/settings-dark.png), [history navigation](phase_7/ui-final/history-dark.png) |
| Editor | [Russian](phase_6/final/ui/editor-dark.png) | [Dark](phase_7/ui-final/editor-dark.png), [light](phase_7/ui-final/editor-light.png), [tool detail](phase_7/ui-final/icons-dark.png) |
| Control edges | Original Settings above | [Switch](phase_7/ui-final/toggle-dark.png), [Tab focus](phase_7/ui-final/focus-light.png), [dropdown](phase_7/ui-final/dropdown-dark.png), [field](phase_7/ui-final/field-dark.png) |
| OCR and browser | Owner report of bright OCR and hard-to-find history | [Dark OCR](phase_7/ocr-dark.png), [light OCR](phase_7/ocr-light.png), history (original retained offline) |
| Recording | New | [MP4](phase_7/controls/recorder-english-dark-mp4.png), [GIF](phase_7/controls/recorder-russian-light-gif.png), [compact countdown](phase_7/panel/countdown.png) |

These are lossless client renders and native-size crops. Inspect enlarged for coverage. During recording the protected client read back as black. The image shows the actual compact controls before exclusion. The active state was verified by status and behavior. No capture restriction was bypassed. Native scrollbars and the history list's internal item focus still show Windows styling. Synthetic edge checks cover 100%, 125%, 150% and 200%. Only 100% was exercised on hardware. High contrast, screen readers and moving between mixed-DPI displays need manual qualification.

- [Four visual cases](phase_7/ui-final/visual.jsonl) passed, including Tab focus changes, both keyboard and pointer dropdown operation, Escape and unchanged preferences. One [earlier run](phase_7/clients/visual.jsonl) sampled a partially switched Settings page. The harness now waits for all three controls. [Live resize](phase_7/resize.jsonl) preserved Fit, actual size and manual zoom.
- [History](phase_7/history/history.jsonl) passed in English and Russian. Off by default, two-entry limit, enable, seed two synthetic PNGs, compare exact previews, keyboard navigation, disable and verify retained files unchanged. An [earlier test](phase_7/browser/history.jsonl) still expected the old preview size. It now matches the padded 438 × 228 content area. [The capture workflow](phase_7/flow.jsonl) also passed cancellation, scrolling, sampling and a real synthetic history write.
- [Light](phase_7/output.jsonl) and [dark](phase_7/dark.jsonl) OCR returned the exact phrase and responded to selection and collapse. No Copy command was pressed. The light test exported JPEG and WebP to Unicode filenames. WebP decoded exactly and mean JPEG channel errors stayed below 0.21 levels.
- [Recorder controls](phase_7/controls/controls.jsonl) passed four language and theme combinations, keyboard format changes, default audio off, GIF audio disablement, region Escape and drag followed by save cancellation. [Production capture](phase_7/panel/indicator.json) exercised a 320 × 180 region at negative coordinates, countdown, hotkey pause, button resume and hotkey stop. The saved status reported 2.00 s, zero skips, 60 repeated frames and 106 ms finalization. A single active snapshot showed 35.6 MiB private WS, 106.4 MiB WS, 108.4 MiB private commit and 45 threads. This disposable file was removed. It was separate from the decoded test files.

### Listener investigation

[Settings lifecycle](phase_7/settings.jsonl) covered migration, conflict rollback, rebinding, tray removal and shutdown. Listener Private WS was 788 KiB minimal, 832 KiB with tray before menu use and 1,364 KiB after each of three menu opens and after disabling. Handles stayed at 159 across those menu samples, up from 92 initially. Threads increased from three to four. Modules rose from 18 to 30, including CoreMessaging, CoreUIComponents, TextShaping and textinputframework, still present after removal. This is consistent with retained native menu infrastructure. It does not assign individual pages to particular modules or prove leak freedom. No recorder stack appeared. The retained configuration misses 1 MiB, as did Phase 6 at 1,344 KiB. Restarting the listener with tray off releases that process. Automatic replacement risks dropping the binding. No trimming, polling or unreported helper. These loaded spot observations cannot replace stable idle qualification.

### Decode and synchronization

[Functional tests](phase_7/functional.jsonl) exercised both new ignored harnesses. The synthetic MP4 (original retained offline) contains 640 × 360 video and generated tones. After a requested pause, separate Media Foundation playback decoded 90 samples over three media seconds and 141 decoded audio samples containing stereo PCM. Peak absolute flash to tone offset was 10.33 ms over three events. [GIF](phase_7/preview.gif) decoded in ImageMagick to 30 frames at 320 × 180, each 10 centiseconds. Both runs reported a peak queue of one and zero skipped slots. Treat these as correctness checks under possible competing load.

This machine enumerated NVIDIA H.264 Encoder MFT, four playback endpoints and three input endpoints. The writer reported a hardware attribute for Auto. There is no proof of a particular vendor transform executing. Intel and AMD paths remain unverified. No microphone, personal loopback, combined real-device recording, removal or live endpoint drift test was run. Synthetic mixing, clock alignment and container sync do not qualify physical sources. Cursor masks and seam clipping have unit coverage. Independent live pointer shape changes, protected sources, topology or device loss, disk exhaustion, interrupted recovery and two-hour behavior remain unverified.


## Loaded performance results

### Recording

See [initial screen](phase_7/media-initial.jsonl), [final trials](phase_7/media.jsonl) and [replay](phase_7/recording-summary.jsonl). Single trials per condition under substantial background activity. One process per timed capture plus the external observer and a separate subsequent decoder. Counts and media duration were independently checked. No audio devices were opened. Intervals are internal acquisition-loop spacing in milliseconds, nearest rank, before encoder backpressure. Samples include repeats. Skips extend duration and are not extra samples. Loop count and encoded count can differ. Memory columns are observed maxima in MiB, not a simultaneous sum. Kb/s includes container overhead.

| Workload | Busy % | Samples / slots | Repeats | Encoded FPS | Interval n, p50 / p95 | Init / finalize ms | Peak queue | Private WS / WS / commit | CPU core s | kb/s |
| --- | ---: | ---: | ---: | ---: | --- | --- | ---: | --- | ---: | ---: |
| Initial static 1080p30 | 97.05 | 67 / 90 | 66 | 22.33 | 66, 37.40 / 72.18 | 83 / 125 | 1 | 66.1 / 102.6 / 136.8 | 3.66 | 5541 |
| Final static 1080p30 | 99.57 | 117 / 120 | 116 | 29.25 | 116, 33.23 / 53.09 | 67 / 169 | 1 | 73.7 / 110.3 / 146.5 | 3.55 | 7631 |
| Moving strip 1080p60 | 98.41 | 240 / 240 | 207 | 60 | 239, 16.68 / 25.11 | 69 / 281 | 1 | 74.2 / 110.8 / 146.4 | 5.53 | 7604 |
| Generated 1080p30 Software | 99.84 | 150 / 150 | 0 | 30 | 149, 33.43 / 37.94 | 3 / 145 | 1 | 360.2 / 378.8 / 632.0 | 5.89 | 388 |
| Generated 1080p60 Auto | 98.74 | 280 / 300 | 0 | 56 | 285, 16.76 / 25.70 | 2 / 171 | 3 | 83.3 / 120.6 / 153.0 | 6.69 | 299 |
| Generated 360p30 Auto with pause | 82.22 | 900 / 900 | 0 | 30 | 899, 33.34 / 33.99 | 0 / 89 | 1 | 39.7 / 77.0 / 103.7 | 3.69 | 748 |

Initialization here ends at first frame preparation inside the loop, excluding process and sink startup. Overall request to test exit was 7.84 s for the four-second static test and 32.21 s for the 30-second test. Finalization alone excludes queue drain and UI dismissal. Peak WS and sample brackets are in the raw logs. CPU is cumulative through the last sample. Snapshot timing can miss peaks. Pre-run GPU load was 32–44% across the final six initial cases. Per-process GPU cost and complete stop latency were unavailable. Dividing container kb/s by eight gives average decimal kB/s, not a disk benchmark.

The static screen yielded one initial image and reused it. The strip advanced at the observer's cadence, roughly ten updates per second at most. Only 33 acquisitions were non-repeats over four seconds. The scanner validates indexed colors, not the exact moving edge position. The faster generated 60 FPS case reached queue capacity and lost 20 slots. No sustained 60 FPS claim. The five-second Software case used substantially more commit than Auto in these different workloads. It needs matched comparison before attribution. Generated software and Auto 1080p tests stayed within 33.34 and 10.34 ms respectively across five flash and tone pairs each. The 30-second pause run had 30 pairs, maximum 10.33 ms absolute offset, final offset zero. These timings include codec priming.

The first 3840 × 1080 request failed before publication. With cursor disabled and the cursor inside the desktop, the backend lacked evidence that the pointer was separate. Refusing avoids silently recording a cursor the user opted out of. This is a real compatibility limitation. The assertion panic in the test log is the harness converting the returned error to a failed test. The product reports an actionable error.

### Screenshot regression

The first comparison setup rejected the earlier Phase 6 trial hash. Both preserved controls match the later [Phase 6 release inventory](phase_6/imports.jsonl). The corrected runner pins those hashes and sizes. A [resource preflight](phase_7/vs6-resources.jsonl) deferred 60 seconds with no trial. No competing compiler was seen during the completed direct comparisons. Retain the [direct trials](phase_7/paired/vs6-direct.jsonl) and [analysis](phase_7/paired/summary.jsonl). The initial resident attempt was stopped before launch by foreground activity.

At 95.74% host busy time, all six direct pairs completed. Control to candidate p50 observed overlay was 146.83 to 146.11 ms and p50 observed selection response was 165.91 to 161.69 ms. Response p95 was 362.24 to 342.04 ms, the sample maxima. Launch brackets reached 208.34 and 185.20 ms. Paired response differences span −20.20 to +12.21 ms. Both builds met 50 and 16.7 ms on 0/6 attempts. This small, loaded comparison shows no consistent directional change. No physical scanout, rare-stall attribution or quiet-workstation inference. Prior 205.52 and 166.00 ms direct and resident medians remain historical.


The [resident run](phase_7/extra/vs6-resident.jsonl) and [analysis](phase_7/extra/summary.jsonl) have six successful pairs under 97.67% host load. Phase 6 then Phase 7 observed overlay medians were 177.17 and 221.08 ms. Response medians were 199.86 and 240.21 ms, p95 329.75 and 415.09 ms. Neither threshold was reached in any attempt. The paired median difference was +38.59 ms, with all six differences positive. This is a material loaded regression signal. The candidate took 339 ms to become foreground on its slowest attempt, with a 4 ms input bracket. Another input bracket alone reached 67 ms. The two middle blocks used Phase 7. These timings do not identify a cause. Capture entry and overlay code were unchanged. Listener changes add explicit tray actions and error handling. The PE and module inventories give no indication that a recorder initialized in the capture path.

The second 3840 × 1080 fixture added pointer motion and produced the same cursor exclusion error. Both failures are preserved. No successful full-desktop recording qualification or fallback to visible window isolation is claimed. [PNG-only verification](phase_7/png.jsonl) also passed 54 independent GDI+ decodes and cleanup. An [SDR run](phase_7/paired/sdr.jsonl) completed three injected failure rounds but its process sampler encountered an exiting child and marked forced cleanup with exit code zero. Without complete rows that run cannot qualify the pixel series.


### Final disposition

Of the 13 previously ignored fixtures, eight passed separately (five worker profiles, preparation, PNG series and native faults), one pixel series was inconclusive and four clipboard fixtures were skipped. The two additional media harnesses ran separately, with the successful and denied scenarios above. The original sensor and clipboard controls were preserved. No new permission, persistent integration or global resource change was needed. No independent proof of zero scheduler wakeups or a new five-minute idle qualification.

Competing workstation activity and recent foreground input prevented a clean additional resource run, a repeat pixel series and a reverse-order resident test within bounded preflights. No reverse-order attempt reached activation. Retain the regression signal. Do not extrapolate to an idle desktop. Prioritize a matched-load comparison with reversed blocks before a release decision. After the UI tests the lead rechecked screenshot digests against their manifests, the four release hashes and three preserved controls against the PE inventory, and relative documentation paths.

## Git and review package

Base `3a0788f`. Commits in order are `66835b3` scope, `a314309` native surfaces, `c1f529c` recorder, `3740c8a` entry points, `36174b9` test drivers, `95efeb2` contracts, `a597d3b` fixture corrections, `b7d2ffa` reverse-order option and `79e4705` evidence. The final report commit is the delivery HEAD. Its exact full hash is the ZIP comment and the result of `git log -1 --format=%H -- docs/research/PHASE_7_REPORT.md` at delivery. Embedding the report's own commit identifier in that commit would change it.

The source review location is `../kirizen-phase-7-review.zip`. Verify CRC, ordered member names and each uncompressed blob against the identified Git tree. The runnable binaries stay in the local release directory. Only generated sample media, synthetic UI captures and sanitized observations belong in the review. No push.
