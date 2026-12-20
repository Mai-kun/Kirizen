# Phase 8 · Windows candidate

**Release candidate blocked.** Local unsigned artifacts are available for private engineering inspection. The owner-reported P0 remains unresolved. Silent-output detection is stronger, and the synthetic signal survives muxing and decoding, but neither a real isolated loopback signal nor microphone audio was verified through the final file. Other open gates include sustained throughput, repeatable stable idle, installation lifecycle, redistribution and trust. No public release.

## Owner evidence from Phase 7

Antialiasing and control quality were satisfactory. Activation felt fast, the recording interface was convenient and MP4 video appeared smooth. The owner reported system and microphone audio problems and no audible sound in the video. This is a P0 blocker. No owner recording was inspected. OCR appearance, history, pause and resume, GIF and multi-monitor recording were not evaluated by the owner.

## Scope and QA ownership

Work started from clean 430f6b20e87cac18529b9e4a77ad148917a38c75. [AGENTS.md](../../AGENTS.md) and [SKILL.md](../../SKILL.md) assign routine functional verification to engineering. The [capability inventory](phase_8/MATRIX.md) distinguishes implementation, historical results, automated logic, native integration, independent output checks and remaining gaps. No public release, owner installation, network updater, new trust identity or Linux backend was authorized.

## P0 investigation

There is no original MP4, endpoint trace or contemporaneous settings record for the owner incident. Stream absence, muted input, conversion, timing, codec behavior and unselected sources cannot be distinguished for that recording. The owner was not blamed or asked to repeat it. The [independent review](phase_8/AUDIO_REVIEW.md) identifies concrete ways the old path could report success without meaningful sound.

The console lists active render and capture endpoints, starts both choices at Off and retains the selected index only while open. A new session takes the selected ID and independent gain. GIF never arms audio. Production rejects an empty ID, inactive endpoint or mismatched direction. Shared WASAPI requests conversion to 48 kHz stereo PCM16 with loopback only on the chosen render endpoint. An HRESULT failure is terminal. Device-in-use and invalidation now have specific messages. The recorder never chooses an alternative production endpoint automatically.

Each nonempty packet is released after synchronous consumption. Silent buffers are handled without reading their pointer. The old queue could repeatedly map zero timestamps to the distant past and discard every sample. Missing, zero and stuck positions now use packet continuity or bounded anchoring. Fresh late packets keep their true positions, avoiding permanent drift from one late packet. The 30 ms delivery delay can lose a tail at pause or stop. Resuming rebuilds the clients. The worker scales each source, adds with saturation and timestamps the interleaved audio against the same active-media interval as the video. Backpressure coalesces timeline slots and retains pending audio up to the one-second limit. A full input queue, native failure or excessive lag can abort the request.

The writer configures AAC when either input is enabled. Previously, padding through the mix could produce a valid but silent track. The new check uses per-source packet counts, post-gain peaks and a mixed peak. If any requested stream never passes the 32-unit threshold or the mix cancels, the encoder can finalize the incomplete stage but must not rename it to the destination. A transient can pass and quiet legitimate content can be withheld. The panel resets its latched detection indicators after pause. The publication decision uses session totals. Signal loss after one good interval, downstream codec failure and perceived loudness need separate evidence.

The guarded harness emits a −36 dBFS peak 1 kHz burst with fades on a non-default playback endpoint, with generated video flashes. It excludes other active sessions, checks the captured waveform before encoding and pins the same device on resume. The first [functional attempts](phase_8/functional.jsonl) encountered another session and an endpoint-in-use error. Process ID alone was replaced by [WASAPI session instance IDs](https://learn.microsoft.com/en-us/windows/win32/api/audiopolicy/nf-audiopolicy-iaudiosessioncontrol2-getsessioninstanceidentifier). The harness now checks other eligible test outputs before declaring isolation unavailable. It never uses the microphone. The independent Source Reader checks native H.264 and AAC, PCM layout, per-channel spectra and peaks, monotone sample times and both channels’ flash-to-pulse offsets. A 100 ms fixture tolerance allows startup and AAC framing. It does not qualify sustained real-world drift.

## Other fixes and boundaries

- Cursor exclusion formerly failed immediately if the first desktop frame arrived before the relevant separate pointer indication. The first frame now stays private while the remaining startup deadline allows a pointer update on that output. Evidence on a different monitor is insufficient. Windows can still embed the pointer. The [Desktop Duplication contract](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api) prevents a universal guarantee. Preserve the refusal instead of silently recording a cursor the user excluded.
- Recheck topology before color sampling. Reveal the editor keyboard target after panning and preserve the pending stroke endpoint. Keep the approved high-quality native controls. See [accessibility review](phase_8/ACCESSIBILITY.md).
- Harden the recorder save dialog against following links and probe-file creation. Reject an existing destination before recording and keep the final no-replace handle rename. Reject empty, oversized, offline, reparse or multiply linked stages. Restrict sharing during GIF writing. The parent folder must be trusted. Failures can leave sensitive incomplete files. No forensic erasure or universal recovery claim.
- The [compatibility assessment](phase_8/COMPATIBILITY.md) keeps the historical WGC crashes and unreliable closure handling visible. The current visible-window rectangle includes occluders. No isolated-window, HDR, rotated, gapped or cloned configuration was newly qualified. Mixed DPI and additional adapters remain outside demonstrated coverage.

## First paired activation block · loaded

Preserved the four Phase 7 binaries before rebuilding. Compared SHA-256 and length against the historical inventory. The same QPC observer, indexed dual-screen fixture and injected pointer response were used for [direct](phase_8/vs7-direct.jsonl) and [resident](phase_8/vs7-resident.jsonl) requests. Raw labels 32 and 45 mean controls 7 and 8. Times are milliseconds. Nearest rank uses sorted sample ceil(p × n), one-based. With six attempts p95 is the maximum. All 24 requests completed. Post-trial compilation checks were negative. Host CPU medians were 100% in every group. GPU spot readings were 36% and 33%, disk queues 0 and 3. This block cannot establish a quiet regression or improvement.

| Build and mode | n | Visible p50 | Interactive p50 | Interactive p95 | ≤50 / ≤16.7 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 7 direct | 6 | 193.40 | 220.31 | 401.50 | 0 / 0 |
| 8 direct | 6 | 194.06 | 212.32 | 1044.51 | 0 / 0 |
| 7 resident | 6 | 269.54 | 297.01 | 585.97 | 0 / 0 |
| 8 resident | 6 | 289.91 | 322.37 | 1158.83 | 0 / 0 |

The previous Phase 7 report measured 161.69 direct and 240.21 resident. Those historical values were not a matched experiment. Desktop-visible correct markers and a subsequent white selection edge bound the observed response. Polling, input, process scheduling and composition are included. No overhead was subtracted. Physical scanout was not observed.

The first candidate direct launch bracket consumed 823.6 ms and the next five took 7.1–8.0 ms. In a separate [timing build](phase_8/vs7-timing.jsonl), the first process launch took 1316.7 ms and main began after 1340.1 ms. A later trial overlapped a newly visible compiler. In [three resident diagnostics](phase_8/dispatch.jsonl), hotkey receipt took 1.52–2.43 ms, dispatch followed within 0.01 ms and the spawn call occupied 644.33, 6.23 and 6.07 ms. The latter two reached worker main at 27.99 and 34.39 ms. Settings parsing was under 1 ms. BitBlt and flush occupied about 49–50 ms, then the interval from window creation through hint setup and ShowWindow took 42.54 and 42.23 ms. Submission itself returned in under 4 ms. This localizes several costs. It cannot attribute the first-use stalls to scanning, storage or the scheduler. No cache purge, reboot or security change was made. SSD parity and cold-cache attribution remain open.

Both activation objectives remain missed. Dispatch overhead does not explain the resident tail. Under this load even removing the full repeated launch interval would leave substantial acquisition and presentation work. No accelerated mode or permanent resource trade was justified. Preserve eligibility and visible correctness. The next decision is whether representative lower-load profiling warrants an isolated first-paint optimization.

## Listener and tray investigation

The [functional settings run](phase_8/settings.jsonl) measured 812 KiB private working set initially and 844 KiB with the icon. Three open-menu samples measured 1224, 1416 and 1416 KiB. After each dismissal the listener returned to 1368 KiB, 140 handles and six threads, compared with 92 handles and four threads at minimal start. Six seconds after disabling the tray it held 1388 KiB. The popup thread exits, leaving the listener message loop responsive while the menu is open. It does not recover the memory target. The menu snapshot added modules including TextShaping, CoreMessaging, CoreUIComponents and textinputframework. They cannot be attributed exact page counts from a module list. There was no progressive growth over three dismissals. The earlier post-menu observation was 1364 KiB. Keep optional tray cost explicit. Neither a helper that conceals the peak nor a forced restart risking lost hotkeys was adopted. The [first resource schedule](phase_8/deferred-resources.jsonl) was interrupted by unrelated compilation after the bounded wait.

## Central execution and automation

The lead owned shared contracts, integration, the recorder worker and diagnostics, all execution, the candidate driver and final decisions. Peak concurrency was three specialists plus the lead. Eighteen real assignments used disjoint files or sequential ownership of a shared file.

| Workstream | Specialist assignments |
| --- | --- |
| Recording | audio8 WASAPI and conversion, cursor8 duplication, loop8 guarded tone, encoder8 active transform, moving8 synthetic desktop, signal8 independent audio review |
| Application | tray8 menu lifetime, dispatch8 listener timestamps after tray handoff, focus8 editor and accessibility |
| Verification | matrix8 capability inventory, security8 native audit, compat8 OS and WGC, observer8 idle observer review, review8 independent integrated review |
| Distribution | msi8 packaging scripts, packqa8 portable launch automation, upgrade8 installer review, distribution8 documentation |

No delegated execution violation observed. All handoffs were unverified until the lead's checks. No extra worktrees. No global setting, installation or security changes. The [reproduction guide](phase_8/REPRODUCE.md) identifies the test harnesses. The native suite combines fresh temporary roots, targeted control messages, foreground input, QPC, process creation identities, native pixels and independent decoders. Control messages cannot establish physical keyboard or pointer behavior. The personal clipboard remained intact.

### Managed execution

Six Balanced requests, one outstanding at a time. Seconds from the launcher. [Sanitized gate excerpts](phase_8/gate.txt).

| Request | Queue | Admission | Managed runtime | Outcome |
| --- | ---: | ---: | ---: | --- |
| Initial recorder | 1430.653 | 0.808 | 75.05 | 24 passed, 2 ignored |
| gate8 | 502.107 | 0.790 | 56.55 | Clippy rejected video chunk handling |
| gate8b | 120.257 | 0.884 | 83.95 | Rust tests passed, two test lint diagnostics remained |
| gate8c | 0.024 | 0.859 | 138.10 | Rust checks passed. MSI property inspection failed. Corrected property and stream handling |
| gate8d | 712.967 | 0.798 | — | Launcher exit 125 for WindowsApps alias. Selected installed interpreter directly |
| gate8e | 2430.043 | 2.330 | 164.23 | Formatting, both strict lints, frozen release tests and builds, portable and MSI creation succeeded. Wrapper exit 1 during read-only MSI verification |

Final integrated Rust gate on 3a7425b yielded **109 passed, 0 failed, 15 ignored**. No later changes to Rust, manifests or lock. Last failure was Get-FileHash unavailable in the managed PowerShell host. Replaced that inspector call with the .NET hashing API and reran [read-only MSI inspection](phase_8/msi.txt), notice check and candidate verification successfully on the same bytes. No claim that the entire wrapper returned success. The separate [fixture profiles](phase_8/profiles.txt) exercised five application tests, [independent image decoding](phase_8/decode.txt), [clipboard contention](phase_8/contention.txt), [payload preparation](phase_8/prepare.txt) and [silent-track veto](phase_8/veto.txt). The veto used synthetic zero counters. The isolated-station clipboard failure, once and series profiles were skipped to protect personal data. Earlier owner paste-after-exit evidence stands. Clipboard cloud exclusion is not independently established.

## Compatibility and distribution

Tested Windows 11 Pro x64 build 26300.10251, 96 DPI, adjacent 1920 × 1080 SDR displays, negative secondary origin. The [portable archive run](phase_8/portable.jsonl) checked hashes and extracted into a fresh path with spaces and Cyrillic. All four programs started with a limited non-elevated token. Verified listener registration and release, overlay RGB apart from hints, cancellation, English settings with resident and tray off, 130,560 PNG editor pixels, idle recorder with audio off and directory cleanup. A true standard-account test and earlier Windows builds remain open. No version floor beyond the documented prerequisites is claimed.

The [usage guide](../../packaging/USAGE.md) and [distribution contract](../DISTRIBUTION.md) cover portable settings, per-user upgrade and uninstall, opt-in shortcuts and retention. The unsigned MSI passed database and expanded-payload checks only. An isolated Windows installation account or disposable machine was unavailable. Owner installation, upgrade, rollback and removal were not authorized. The optional update channel remains disabled. There is no configured publisher, signed feed, embedded key or network check. Unsigned [digests](phase_8/SHA256SUMS.txt) identify local artifacts and cannot authenticate a publisher.

The [security audit](phase_8/SECURITY_REVIEW.md) documents remaining races and privacy boundaries. Kirizen retains MIT copyright 2026 Mai-kun. [Notices](../../THIRD_PARTY_NOTICES.txt) cover 42 locked packages. [RustSec snapshot](phase_8/advisories.json) matched names for five advisories. Reviewed fixed-version ranges cover the locked versions. This limited screen cannot exclude unknown defects. Media Foundation and installed Windows components supply H.264 and AAC. No encoder binary, driver or redistributable runtime was added. Review [Microsoft multimedia terms](https://www.microsoft.com/licensing/terms/en-US/product/Notices/OVSES), actual distribution rights, runtime availability and signing before distribution. No patent clearance assumed.

## Recording results

**P0 remains open.** Five endpoint trials failed. The final harness saw a foreign session at the first fill on both eligible non-default outputs. No microphone or mixed inputs were acquired. A [metadata probe](phase_8/paired.jsonl) opened shared loopback without requesting the sample service. On both outputs only the test appeared for loopback alone. After also initializing a render client an additional interactive session appeared on both endpoints by loopback start. The probe never read or wrote samples. These observations explain the privacy refusal. They cannot establish who supplied sound or why the owner's file was silent. A dedicated playback environment with no unrelated active sessions is required for verification through [WASAPI](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording). Physical and combined microphone verification requires a controlled, consented source. Do not waive these gates.

[Raw media records](phase_8/media.jsonl) and [independent replay](phase_8/recording-summary.jsonl) describe functional runs under severe contention, including unrelated compilation. The six initial successful recordings saw 95.64–100% busy. A later stationary-pointer run saw 75.49%. These are diagnostic observations only. Each row is a single short recording. Intervals are the producer's observed microseconds converted to milliseconds, nearest rank p50 and p95. Output rate uses decoded samples over media time. CPU core seconds and private bytes are sampled for the recorder harness. The fixture and reader are separate. Missing GPU samples do not imply zero GPU use.

| Input | Samples / requested | Reuses | Distinct images/s | Interval p50 / p95 ms | Peak sampled private WS MiB | Finalize ms | Output kb/s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Generated 640 × 360 Auto, pause requested | 87/90 | 0 | — | 33.31 / 35.40 | 39.1 | 230 | 691 |
| Generated GIF 320 × 180 | 30/30 | 0 | — | 100.04 / 100.52 | 2.7 | 43 | 48 |
| Generated 1080p Software preference | 118/120 | 0 | — | 33.35 / 49.75 | 359.9 | 195 | 442 |
| Dual SDR static, pointer moving | 120/120 | 119 | — | 33.32 / 41.67 | 133.6 | 389 | 7200 |
| Indexed 1080p 30 request | 120/120 | 2 | 29.50 | 33.49 / 37.40 | 67.7 | 132 | 7832 |
| Indexed 1080p 60 request | 240/240 | 47 | 48.25 | 16.64 / 21.88 | 66.3 | 105 | 7729 |

Each indexed run lasted four seconds. The decoder counted 118 and 193 distinct markers with no reversals. These count delivered images. The fixture's GDI update count is a submission proxy over the process lifetime. The harness verifies covered pixels before encoding, which adds work. No sustained 60 FPS or quiet throughput claim. The dual case decoded 3840 × 1080 after pointer movement with exclusion requested. Two separate stationary-pointer attempts ended before startup on desktop activity and are retained as null scenarios. A subsequent stationary-pointer dual attempt decoded all 120 images at 3840 × 1080 with 119 reuses and 218 ms finalization. This exercises the configuration that had failed earlier. The evidence cannot establish exclusion on drivers that embed the cursor.

Auto MP4 reported the NVIDIA H.264 Encoder MFT identified on the negotiated transform by registered URL. Software preference reported a false hardware attribute and an unmatched identity. AMD and Intel paths untested. For moving 30 and 60, CPU was 4.50 and 7.13 core seconds, peak WS 111.3 and 110.7 MiB, maximum sampled private commit 146.2 and 142.7 MiB. Three attributed VideoEncode engine samples each had medians of 4.72 and 9.76%. Both reported queue estimates of one against a capacity of three. See the [independent review](phase_8/REVIEW.md) for sampling limits. Container rates include overhead. Physical disk throughput is not isolated.

The generated pulse MP4 (original retained offline) and [GIF](phase_8/preview.gif) contain only synthetic material. The MP4 uses generated stereo PCM. Independent Media Foundation reading found both channels' maximum flash-to-pulse offsets of 10.33 ms on Auto and 33.33 ms on Software preference. The pause request in the first test has no acknowledgement trace. The [live recorder panel](phase_8/panel/indicator.json) separately confirmed a countdown, region, paused state, resumed progress, stop and exit with both sources off. The indicator client returned a blank captured range during recording, so only the countdown image was retained. No pixel-level proof of cursor inclusion or panel exclusion. ImageMagick read 30 GIF images totaling three seconds.

[Interruption and collision injection](phase_8/interruption.jsonl) left the destination unchanged in both cases. The terminated test process exited and the competing-name publication failed as expected. Actual disk exhaustion, driver loss, endpoint removal, display hot unplug, every storage failure, sustained overload and recovery of an interrupted recording are unqualified.

An additional 25-second generated synchronization case under 70.88% load delivered 750 of 750 frames, interval p50/p95 33.342/34.011 ms, 246 ms finalization and a maximum 10.3333 ms absolute offset for 25 flash and pulse pairs on each channel. No generated PCM run establishes loopback, microphone or combined-source acquisition. Sustained moving-desktop performance remains unqualified.

## Native checks and gate limits

- [Independent PNG checks](phase_8/png-functional.jsonl) confirmed exact RGB and restricted chunks for all 54 synthetic outputs. [Three injected failure rounds](phase_8/faults.jsonl) exercised GDI allocation, selection, blit, cleanup and topology invalidation. Handle counts were 64 before and after each round, GDI counts zero. Eleven of 15 ignored profiles were exercised separately with bounded fixtures. In addition to three clipboard skips, the 48-trial native SDR comparison was held back during competing builds. The [17 selection scenarios](phase_8/modes.jsonl) and packaged overlay RGB checks provide different capture evidence.
- [Settings and editor](phase_8/clients/visual.jsonl), [OCR](phase_8/ocr-dark.png), [history](phase_8/history/history.jsonl) and [recorder](phase_8/controls/controls.jsonl) include actual native captures on synthetic data. English and Russian OCR matched three fixtures each. Recorder keyboard format switching and source defaults passed in four language/theme combinations. [Live resize](phase_8/resize2.jsonl) retained fit, manual zoom and actual size following a deferred attempt due to held input. The focus regression is unit-tested. The exhaustive editor benchmark, Narrator and alternative DPI, high contrast and reduced motion were not newly qualified. See the [audit matrix](phase_8/MATRIX.md) for precise limits.
- [Activation replay](phase_8/activation-summary.jsonl) reconciled QPC and dispatch observations. It exited nonzero on the missing stable series. A [bounded preflight](phase_8/idle.jsonl) deferred four times and then refused a competing compiler. Further bounded observation did not find a sufficiently vacant, compilation-free period. No new 602-sample pass, no idle CPU or wakeup verdict, no demonstrated post-tray recovery. The shorter lifecycle checks cannot prove long-term leak freedom.
- The [independent source and evidence review](phase_8/REVIEW.md) covers the specified snapshot. Later stationary-pointer, resize and sustained generated results supplement it. Window and media automation included actual binaries and test-only engine harnesses. Generated input, fault injection, a terminal publication veto and an independently decoded output have different meanings. Performance readings from functional tests during external builds are unsuitable for comparative acceptance. No registration, network update or owner clipboard test was forced.

## Private use and decisions

Local x64 executables are in `.\target\release`. For a private preview extract `../kirizen-phase-8-candidate\kirizen-0.1.0-windows-x64-portable.zip` into a fresh writable folder and keep the marker beside the programs. Launch `kirizen.exe`, drag and use Ctrl+S or Escape. Settings and optional history are in `kirizen-settings.exe`. The optional `kirizen-listener.exe` uses Ctrl+Alt+F8 and Ctrl+Alt+F9. `kirizen-recorder.exe` starts with both audio choices off. Do not rely on it for important audio. The sibling MSI is for isolated lab testing only. [Manifest](phase_8/manifest.json) and SHA256SUMS.txt accompany both artifacts.

Optional usability review can focus on the clarity of sound indicators, focus return and installer wording. Engineering owns remaining functional QA. A controlled isolated render endpoint, explicit microphone consent with a controlled source, and a disposable installation environment are the external needs. No personal recording is requested. Public trust identity and redistribution approval remain separate owner decisions.

Engineering chose conservative signal thresholds, a temporary tray-menu thread, an unsigned per-user MSI, a local-only versioned portable set and a disabled update path. These choices do not weaken latency or memory targets. Retain the current architecture until matched evidence justifies a resource trade. Future Linux planning should start with portal-authorized Wayland/PipeWire acquisition, distinct X11 visibility and clipboard lifetime, desktop audio routing, reuse of checked images and timeline logic, and independent codec licensing. No Linux work began.

## Revision map

- 430f6b2 accepted starting point
- 655f44f autonomous QA and owner record
- 6a87b40 recorder fixes, diagnostics and regression fixtures
- bbb3c95 editor keyboard focus and tray changes
- 3a7425b packaging and final production source
- 960f688 standalone MSI, audio isolation and output verification

- 65cf4ea evidence, native images and engineering documents

Final checks found no remaining Kirizen processes. All 29 synthetic UI PNGs have valid signatures, and all 24 referenced UI image digests match. Local links, Python parsing, tracked evidence, formatting and staged whitespace passed. The candidate artifact copies match the recorded digests. The executable sources, Rust tests, manifest and lock are unchanged from the managed gate.

The report commit follows this map. The delivery HEAD is recorded as the full Git ID in the ZIP comment of `../kirizen-phase-8-review.zip` and in the delivery message. A document cannot contain the ID of its own commit. Verify every archived blob against that revision. No push or publication.
