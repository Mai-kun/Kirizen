# Phase 8.1 · Windows candidate 0.1.1

**Windows release candidate blocked.** Keep the [unsigned packages](phase_8_1/manifest.json) private. The qualified system path now includes a controlled playback endpoint and an independently decoded MP4 across pause. Recording from a physical microphone or both sources remains unverified. Do not close the owner's missing-audio incident. The installer still requires real transaction tests. Cursor exclusion on the full desktop was refused on this host. Distribution approval remains outstanding. No public release, push or Linux work.

This report extends the [Phase 8 inventory](phase_8/MATRIX.md). The [0.1.1 matrix](phase_8_1/MATRIX.md) identifies current, inherited and missing coverage. See the [independent review](phase_8_1/REVIEW.md) and [lead-only reproduction procedure](phase_8_1/REPRODUCE.md).

## Recording diagnosis

The owner heard no sound from a recording with reported playback and microphone problems. No original MP4, contemporary device state or packet trace is available. The file might have had no track, unusable samples or a later playback problem. The evidence cannot distinguish those outcomes or establish operator error. The fixes address specific failure paths in the code.

**A usable environment became available.** The [metadata probe](phase_8_1/isolation.jsonl) now showed only the test session during controlled startup and no competing session on one non-default output. Another route returned 0x8889000A. Enumerating four playback and three capture endpoints does not qualify seven devices. The fixture rejects defaults and other active sessions, checks identity and waveform, and reopens the pinned route on resume. This is ordinary [endpoint loopback](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording). Process-only capture would skip the production endpoint mix. No defaults, permissions or drivers changed.

The [pre-change harness](phase_8_1/baseline-audio.jsonl) already passed a 3 s endpoint test under these new conditions. Both decoded peaks were 520 and maximum offset was 43.0833 ms. This result rules out a universal failure on that route. It does not show which change, if any, would have corrected the owner's recording.

### Real endpoint to decoded sound

The new [test runs](phase_8_1/media-audio.jsonl) used generated 640 × 360 flashes with 30 requested frames/s and short faded 1 kHz playback pulses at roughly −36 dBFS peak. No PCM injection in these two trials. The timing test entry point supplies the synthetic video and controlled routing. It uses production WASAPI capture, clock, mixer, AAC, H.264, Media Foundation writer and publication. A separate [Source Reader](../../tests/video7.rs) checked native tracks, timings and decoded signals. It shares the operating system media stack. These runs do not exercise manual device choice, a moving DXGI desktop and audio simultaneously.

| Active media | Accepted packets | Decoded video | Decoded audio buffers | Decoded stereo peaks | Pulses per channel | First / last audio lag | Capture teardown at pause / stop |
| --- | ---: | ---: | ---: | --- | ---: | --- | --- |
| 4 s | 402 | 120/120 | 188 | 526 / 526 | 4 | 42.5208 / 42.1041 ms | 2.024 / 2.678 ms |
| 30 s | 2,999 | 895/900 | 1,407 | 521 / 521 | 30 | 42.4791 / 42.3749 ms | 1.737 / 4.061 ms |

Both audio tracks were stereo AAC at 48 kHz, decoded as stereo PCM16. On each channel 1 kHz dominated 750 and 1250 Hz. Audio ended at 4.0107 and 30.016 s. Video ended within one 100 ns tick of requested time. Each pause was acknowledged at 500 ms active time and the counter stayed frozen for 500 ms. The long trial's first-to-last offset changed by −0.1042 ms across the restart. This includes client restart alignment. The result cannot predict hour-long drift or prove that pausing during an active syllable preserves its tail. The [later session snapshot](phase_8_1/post-audio.jsonl) showed zero active sessions on each of two non-default outputs. Drop durations exclude playback teardown and encoder finalization. See [independent audio findings](phase_8_1/AUDIO.md).

### What changes in 0.1.1

- Accept an active endpoint only in the requested direction. Windows shared mode converts to 48 kHz stereo PCM16. The microphone uses a capture endpoint without the loopback flag. It was never opened during automated verification. Synthetic gain, cancellation, saturation, split reads, loss of one source and timestamps are covered. No physical input, acoustic signal, withdrawal of permission, hot unplug or combined-device synchronization claim.
- Keep packet continuity for missing, zero, erroneous or stuck timestamps. A fresh clock corrects unplayed estimates without replaying consumed frames or overwriting confirmed samples. Tests exercise discontinuities, jitter and re-anchoring. Wholly stale runs beyond half a second and excessive lead fail explicitly. Late frames already past the playback cursor can still be trimmed. Pause and stop can lose the tail of the 30 ms delivery buffer. This cannot guarantee zero sample loss for arbitrary drivers.
- Require packets separately from each selected source in every nonempty active segment. Two consecutive seconds of missing progress veto publication even after a transient. A genuinely idle playback endpoint may stop delivering packets. This conservative policy can withhold an intentional recording. Device, clock and encoding errors remain terminal. Preserve potentially recoverable incomplete files. Never silently substitute video alone.
- Valid silent packets count. A requested source or saturated mix below 32 PCM units peak causes a warning after saving. Only the last applicable warning is displayed. Very quiet material or opposite signals can trigger it. A brief peak can clear the quiet warning without proving continuous sound. The status shows recent packet and nonzero-sample state over half a second and hides stale levels on pause. The [injected no-packet test](phase_8_1/veto.txt) withheld the name. The separate quiet test simulated packet progress, required a warning and independently decoded zero peaks. These tests do not establish native acquisition.
- [Recorder preferences](../../src/record/prefs.rs) use a bounded, versioned 16 KiB file beside the screenshot settings. Preserve independent MP4/GIF choices, endpoint IDs, gain, cursor, countdown and keys. Invalid or concurrently edited settings are protected. Duplicate names receive ordinal hints. Restore system playback only by exact ID. A preferred mic is a label, never consent. Select it anew for each request. Even cancellation can save changed preferences. A failed preference save can leave an older selection on disk. Keep the profile private.
- [Nine native preference scenarios](phase_8_1/preferences.jsonl) and [four control journeys](phase_8_1/controls/controls.jsonl) verified defaults, restoration, both languages and themes, unavailable inputs, failure protection, GIF disablement and cancellation. [English](phase_8_1/controls/recorder-english-light-mp4.png) and [Russian](phase_8_1/controls/recorder-russian-dark-mp4.png) show actual native controls at 96 DPI. The [ordinary recording console](phase_8_1/panel/indicator.json) recorded a synthetic region with audio off. It paused, resumed and saved. Its file was discarded without decoding. The timing harness media checks below cover file content separately.

## Publication safety

The initial [managed run](phase_8_1/gate.txt) reproduced an unexpected successful rename while a Media Foundation stream remained open. The correction reserves a fresh file with a deletion-sharing restriction before opening Media Foundation and holds that pin through finalization. A second handle keeps the original object alive across writer close. Reopen without following the last reparse point, require the same volume and 128-bit file identity, check a single link, attributes and size and rename using that exclusive handle with replacement disabled. Reject unavailable identity. GIF keeps the original handle throughout.

Both later gates passed the same-length ordinary replacement case and the matching-file control. Tests cover hard links, empty and oversized files, destination collision and GIF exclusivity. The [native symlink case](phase_8_1/symlink.txt) rejected even a redirect back to the original. [Injected interruption and destination race](phase_8_1/interruption.jsonl) preserved the requested names and left private stages of 0 and 258,834 bytes. Exit 101 is an expected negative harness assertion in the latter test. No guarantee of recovery, crash durability or protection from in-place edits by a hostile writer. Use trusted same-volume local folders.

## Packaging and trust

The four ordinary release images, guide, license and notices match the [reviewed inputs](phase_8_1/inputs.json). The portable ZIP adds an empty marker. The original 0.1.0 artifacts and manifest still match. Creation writes only into a fresh output directory. Verification consumes a separate retained manifest, checks exact membership and payloads and never updates that reference. [38 probes](phase_8_1/tamper.jsonl) included two intact controls and 36 rejections, including substituted MSI plus new adjacent metadata, changed guide, missing notice and self-reference. Every probe preserved its input snapshot. SHA-256 integrity relative to that reference does not authenticate a publisher.

The [portable ZIP check](phase_8_1/portable.jsonl) launched the extracted binaries from a fresh path with spaces and Cyrillic. Verified actual shortcut registration and release, overlay pixels, editor PNG pixels, Settings, idle recorder and exits. Windows 11 Pro x64 build 26300.10251, limited non-elevated token. This account is not a clean standard-user installation. No new Windows version, edition or hardware qualification.

[MSI inspection](phase_8_1/msi.txt) matched seven files and four shortcut definitions. [Syntax checks](phase_8_1/package.txt) passed on Windows PowerShell 5.1 and PowerShell 7.7. No authorized clean disposable Windows system or configured sandbox was available. No installer ran on the owner host. The [guarded guest harness](../../packaging/LIFECYCLE.md) requires an offline snapshot, a local standard account with a Unicode profile, both original packages and independently pinned manifests. It covers first install, shortcut choices, launch and payloads, injected rollback, upgrade, downgrade rejection, missing-file repair, running Settings, removal and user data. It requires an explicit lock diagnostic for an expected busy refusal. These are prepared tests. Power loss and real startup-registration changes remain outside them. Disable startup in Settings before moving or uninstalling, since a stale Run value can reactivate a reused path. Use only a fresh directory and free shortcut names.

[Privacy](phase_8_1/PRIVACY.md) and [distribution](phase_8_1/RELEASE.md) reviews found no new network feature. Five portable launch snapshots had zero owned IPv4/IPv6 TCP and UDP endpoints. Point observations cannot exclude transient attempts or operating system and codec activity. No controlled network-disconnected guest or firewall changes. No accounts, telemetry, upload or remote OCR added. History remains opt-in. Neither personal clipboard publication nor microphone acquisition was authorized. The device identifiers stay out of distributed packages and logs.

All 42 locked external package records match the earlier same-day [RustSec inventory](phase_8/advisories.json). Reused that review without a fresh vulnerability scan. The extra Windows job-object API uses the existing bindings. Retain the MIT license and Copyright (c) 2026 Mai-kun, IJG acknowledgment and third-party notices. Windows Media Foundation, codecs, drivers and OCR resources are host prerequisites. The [Microsoft notices](https://www.microsoft.com/licensing/terms/en-US/product/Notices/OVSES) and application-specific H.264/AAC distribution rights require review for the intended uses and territories. No redistribution clearance, production credentials or approved release channel. No production trust identity was created. Automatic installation and network updates remain disabled.

## Functional gate and release process

The lead inspected the clean starting revision cc11cb99e4051caa1b2bf72047d35493211bd67f, verified the original package hashes and copied the matching ordinary binaries into a private control folder. One checkout and target tree. No push, public release, global configuration change, unrelated process termination, application install, or new signing identity. No desktop media or microphone samples in this evidence. All retained captures in the new evidence are synthetic fixture UI, with audio selectors closed and off. Raw loopback files were discarded after verification.

Thirteen actual specialist assignments ran in waves with up to three simultaneous specialists plus the lead. No reported or observed delegated execution violation. Specialists inspected and edited only their assigned files. Handoffs were execution-unverified. The lead owned shared files, integration, all execution including formatting, builds, native work, measurements, scripts, packaging and final checks.

| Dependency or wave | Exclusive specialist work |
| --- | --- |
| Source contracts | clock81 · queue and timestamp recovery. stage81 · stage, GIF and MP4 ownership. prefs81 · preferences and recorder console |
| Lifecycle and packaging | tray81 · listener and popup. integrity81 · read-only verification and tamper suite. msi81 · isolated installation harness and guide |
| Fixture and review | prefsqa81 · console verification. trayqa81 · presenter failure tests. privacy81 · offline and consent review |
| Independent checks | audioqa81 · endpoint evidence and audio review. releaseqa81 · distribution and installer review. perfqa81 · independent replay code. review81 · integrated source and evidence review |

The lead integrated the creation pin following a failing native race assertion, corrected default feature guards, handled duplicate audio labels, connected the audio decision and console, added the silent-output test and teardown timing, and made the overlay change. The tray fixture author received the native failure. The first targeted End key did not yield an observable Exit highlight. The revised fixture used the checked localized mnemonic. No change to product commands was needed.

### BuildMgr and tests

Balanced mode, one managed job at a time. [Sanitized log](phase_8_1/gate.txt). Four managed invocations including the separately managed integrity probes. No admission denial. The workstation hook rejected direct script invocations for the integrity test before execution. The managed launcher then ran it once. No patch to workstation policy. Times below are seconds.

| Invocation | Queue | Admission | Managed runtime | Outcome |
| --- | ---: | ---: | ---: | --- |
| Recorder tests | 0.008 | 0.788 | 79.05 | Rename expectation failed, reproduced and fixed |
| First integrated gate | 0.008 | 0.815 | 193.28 | Tests passed, default Clippy reported two unused bindings, no package |
| Final integrated gate | 122.264 | 0.772 | 128.18 | Formatting, two strict Clippy passes, all-target release tests, timing binaries, ordinary frozen release build, ZIP, MSI and inspection |
| Mutation probes | 274.977 | 0.767 | 25.72 | Passed |

123 tests passed and 16 were ignored by the normal run. The [matrix](phase_8_1/MATRIX.md) accounts for all fifteen earlier opt-in tests and the added symlink case. Thirteen opt-in entries ran separately with **scenario-specific outcomes**, including three recorder refusals. Three private-station clipboard entries stayed blocked. No aggregate all-green claim. The ordinary executable sources, lockfile and Rust tests stayed unchanged after the final managed build.

[11 direct cases](phase_8_1/smoke.jsonl) checked selection, cancellation, focus, pointer, repaint, collision and output. [Resident cases](phase_8_1/lifecycle.jsonl) checked busy activation, missing worker, hotkey collision, shutdown and subsequent use. [Three fault rounds and 48 layered RGB comparisons](phase_8_1/layered.jsonl) passed with exact source and crop pixels. [54 PNG outputs](phase_8_1/png.jsonl) passed independent decoding and metadata checks. [Format and redaction outputs](phase_8_1/decode.txt) and [OCR and stitch fixtures](phase_8_1/profiles.txt) ran. Three exact recognitions in each of English and Russian. [Five functional editor cases](phase_8_1/editor-functional.jsonl) passed with independent decode. The separate [editor timing series](phase_8_1/editor.jsonl) stopped on competing compilation after one completed case. [Live Fit, manual zoom and actual size](phase_8_1/resize.jsonl) passed. Keep the prior control's coverage limits for unmodified features.

### Tray and listener

The old tray thread let Shell and text resources remain in the listener. Restarting it would risk dropping shortcut registration. Instead the listener keeps its existing registration throughout and starts its own trusted executable in a presentation-only mode on demand. A job bounds this transient process and ties its lifetime to the listener. The presenter never receives media or dispatch authority. Its exit code selects a known menu action. [Five targeted cases](phase_8_1/tray2.jsonl) covered dismissal, Russian Exit, concurrent capture, controlled shutdown and abrupt parent loss. [Initial failed navigation probe](phase_8_1/tray.jsonl). No actual Explorer restart or physical mouse click on the notification area.

[Settings journey](phase_8_1/settings.jsonl) in KiB of private working set. Loaded observations on this host. Compare with [Phase 8](PHASE_8_REPORT.md) descriptively, without assuming matching background load.

| State | Phase 8 | 0.1.1 |
| --- | ---: | ---: |
| Initial listener | 812 | 812 |
| Icon enabled | 844 | 848 |
| After dismissal | 1,368 | 904, 920, 920 |
| Six seconds after disabling | 1,388 | 920 |

While visible the presenter consumed another 1,184–1,312 KiB. Listener plus presenter measured 2,088–2,232 KiB. Including Settings the sequential snapshots totaled 3,652–3,804 KiB. These are sampled costs, not peaks. Post-menu listener handles rose from 92 to 99 and the only added module in its later list was sechost.dll. No trimming. The transient cost is material and the listener remains below target in the observed states. The target still applies to the minimal listener.

### Loaded stability and timing

An unrelated compilation persisted through multiple bounded preflights. The [stability profile](phase_8_1/stability.jsonl) checked lifecycle and sampled listener resources without scoring requests. It used the real packaged hashes, 30 s settling periods, two five-minute windows of 301 samples each, and 100 sparse activations, including ten saves and 90 cancellations. Each worker exited with code zero, with distinct creation identity. The save path checked a synthetic image via the independent PNG reader. The retained sparse rows omit individual decode results. No periodic monitor was added to the application. External compiler checks were positive at all 11 pre-work observation points, after all 100 cycles, and at seven of 11 post-work points.

| Loaded observation | Before | After |
| --- | ---: | ---: |
| Window seconds | 300.013 | 300.011 |
| Host CPU | 81.32% | 64.81% |
| Private WS KiB min / p50 / max | 768 / 768 / 804 | 812 / 816 / 868 |
| At or below 1 MiB | 301/301 | 301/301 |
| Handles | 88 | 93 |
| Threads min–max | 1–3 | 1–4 |
| Recorded process CPU increase | 0 ms | 0 ms |

The handle count stayed flat within each idle period. The two levels differ by five. Zero recorded CPU is compatible with activity below accounting resolution. No claim of zero physical wakeups. A quiet-host replication remains open.

### First paint and resident dispatch

The [direct](phase_8_1/vs8-direct.jsonl) and [resident](phase_8_1/vs8-resident.jsonl) checks matched the previous and current release hashes, synthetic image, negative-origin geometry, input and external marker tests on the same host. Direct alternated order. Resident ran balanced blocks of three. No compiler was reported at these trial boundaries, but the workstation was loaded. Host busy fractions were 77.34% direct and 88.68% resident. GPU utilization at start/end was 38/30% and 39/30%, disk queue 0/7 and 1/0. Few observations and changing contention prevent a quiet comparison. Retain the prior near-100% CPU results of 212.32 ms direct and 322.37 ms resident as historical only.

Times in ms, nearest rank, six attempts per cell. p95 here is the maximum. All 24 completed. The response is the first externally observed selection change after a matching overlay and input probe. Observer scheduling, polling and the compositor are included. No correction for observer overhead or inference of physical scanout.

| Workload | Version | Correct overlay p50 / p95 | Response p50 / p95 |
| --- | --- | ---: | ---: |
| Direct | 0.1.0 | 137.76 / 1,433.14 | 157.75 / 1,446.13 |
| Direct | 0.1.1 | 132.87 / 2,038.83 | 146.28 / 2,052.09 |
| Resident | 0.1.0 | 148.61 / 297.98 | 165.27 / 310.19 |
| Resident | 0.1.1 | 141.58 / 246.55 | 160.65 / 259.71 |

**Missed** both 50 and 16.7 ms in every condition, 0/12 each for this candidate. Within-pair median response changes were −11.48 ms direct and −12.89 ms resident. Differences have both signs. The resident median remains above direct. Its longest candidate trial was the first resident trigger. Hotkey injection duration is not dispatch time. No evidence justifies changing registration, keeping a permanent worker, or weakening validation.

One targeted change fills the reserved display buffer directly with dimmed bytes, avoiding a redundant zero-fill of 16,588,800 bytes. [Prior](phase_8_1/before/vs7-timing.jsonl) and [current](phase_8_1/vs8-timing.jsonl) diagnostics each have three trials. Median valid-pixels-to-frame fell from 8.55 to 6.53 ms on these samples. Current BitBlt and flush took 43.56–50.16 ms, window-to-submit 26.39–31.49 ms, including 0.69–2.62 ms to the hint marker. The cost after composing remained 25.59–28.76 ms. Preserved hint setup, focus and safety checks. No reliable end-to-end attribution to the single change. No further speculative optimization.

First launches remain erratic. In the portable trial the process-start brackets took about 632 ms for Listener, 1,104 ms for Capture, 660 ms for Settings and 931 ms for Recorder. A later editor invocation of the same capture image took 6.5 ms. A separate Settings launch took 2,403 ms and its reopen 6.9 ms. In the matched control, the longest direct response included 1,288.50 ms to launch return. **The candidate's 2,052.09 ms direct outlier was different.** Launch returned after 7.77 ms and foreground was detected by 100.80 ms. A miss was still recorded around 2,017 ms. Correct markers appeared at 2,038.83 ms. The observer cannot disambiguate worker, compositor and observer delays in that interval. No attribution to antivirus, OS or storage. No cache changes.

## Recording coverage

[Raw scenarios](phase_8_1/media.jsonl) and [decoded replay](phase_8_1/recording-summary.jsonl) keep the failed cases. Short concurrent-load functional trials are unsuitable for performance acceptance. A test-mode engine verifies every changed desktop RGB frame against the fixture before encoding. The 12-bit moving marker is submitted at up to 120 Hz. Decoded distinct IDs measure delivered changes, not physical refresh rate. Each row represents one run.

- At 1080p for 4 s, the 30 FPS request delivered 120 encoded samples with 119 distinct decoded IDs. The 60 FPS request delivered 219 with 205 distinct IDs and 21 missed slots. Neither had marker reversals. These observations cannot establish sustained 30 or 60 distinct frames/s.
- Auto identified the active NVIDIA H.264 Encoder MFT by registered URL with a positive hardware attribute. Software preference decoded 120 synthetic frames over 4 s with a negative hardware attribute. The exact software transform remained unmatched. No vendor-wide conclusion.
- The short silent GIF decoded through ImageMagick into [5,184,000 matching RGB bytes](phase_8_1/gif.json), 30 frames at 320 × 180, 300 centiseconds in all. The ordinary MP4 panel case and interrupted-session evidence cover different boundaries.
- The unchanged dual-display backend previously recorded the full 3840 × 1080 fixture with cursor exclusion. On this run with the pointer moving on primary, stationary, then moving on the negative-coordinate secondary, separate DXGI pointer metadata was unavailable after 1,996, 1,994 and 1,999 ms. The third harness verified 35 cursor moves. All three requests failed closed. The test unwrap reports these as failures. Production surfaces the refusal and suggests enabling cursor capture. Do not rely on exclusion on this host. Do not infer the driver embedded a cursor from missing metadata alone. Neither actual inclusion nor universal separation is qualified.

### Longer moving-desktop checks

The [25-second output checks](phase_8_1/media-duration.jsonl) used the same synthetic marker and a separate reader. Loaded functional observations, one trial per request. Other compilation was visible on this workstation. Do not extrapolate to hardware capacity. Frame intervals are the producer's observed values in ms at nearest-rank p50/p95. GPU numbers are the harness process's sampled VideoEncode engine median. CPU core seconds and private working set are sampled, excluding the fixture and independent reader.

| FPS requested | Encoded / unique | Reused / skipped | Unique per s | Interval | Host CPU / recorder CPU | VideoEncode | Private WS max | kb/s | Finalization |
| --- | --- | --- | ---: | --- | --- | --- | --- | ---: | ---: |
| 30 | 750 / 743 | 7 / 0 | 29.72 | 33.31 / 35.92 | 70.41% / 17.17 s | 7.98% | 74.88 MiB | 7,899 | 121 ms |
| 60 | 1,499 / 1,178 | 321 / 1 | 47.12 | 16.65 / 20.25 | 91.50% / 37.33 s | 15.99% | 74.66 MiB | 7,702 | 325 ms |

Each recording had 25 s active duration, zero decoded marker reversals and one peak queued sample. Encoded rates of 30.00 and 59.96 do not certify corresponding changes in content. The display, producer of synthetic markers and recorder can each lose opportunities. Expose 30 and 60 as requests only.

## Final gate and decisions

**Incomplete**. [Replay](phase_8_1/activation-summary.jsonl) matched executable hashes and validated loaded stability, lifecycle and the matched activation records. The verifier exits 1 with missing dispatch and scored idle profiles. [Two](phase_8_1/dispatch.jsonl) [preflights](phase_8_1/dispatch2.jsonl) were unable to admit the diagnostic listener trace due to unrelated compilation. No requests were made in those attempts. Their files record the stderr reason. The compiler-free opening was sufficient for the matched activation series and the three direct diagnostic traces. The separate loaded stability run does not qualify as quiet. Preserve the earlier dispatch observations as historical. No claimed improvement over a quiet baseline.

The desktop and release-binary checks were serialized. All scripts and staged documentation used the reviewed versions. Where the workstation remained busy, limited correctness scenarios ran against prebuilt images with other work visible. No overlapping Kirizen builds. The earlier failed editor timing series and failed menu and dual-display attempts remain in the archive. This is a private engineering candidate. Do not use it as the sole recorder for important audio.

### What is needed next

1. An authorized controlled capture source and acoustic or virtual signal in a private environment, with permission for that source only. Verify a microphone alone and with distinct simultaneous loopback, including the actual UI selection and independent decoding. No personal microphone or ambient conversation is requested. The original symptom remains an open P0.
2. A clean disconnected disposable Windows 11 standard-user guest with the [specified prerequisites](../../packaging/LIFECYCLE.md) for MSI transactions, clean prerequisites, stale-startup handling and blocked-network observations. No host configuration changes.
3. Engineering needs a compiler-free interval for the remaining diagnostic profiles, and a driver and display configuration that exposes separable cursor metadata. Leave unqualified modes conditional. Keep 50 and 16.7 ms unchanged.
4. Before public distribution, obtain a rights decision for the intended distribution and a separate authorization for signing identity, update trust channel and release. No functional testing questionnaire. Engineering retains responsibility for test execution.

Engineering chose 0.1.1 to allow a versioned upgrade test, exact playback restoration with explicit per-attempt mic selection, two seconds of packet loss as a conservative failure policy, an advisory signal threshold, an identity witness and a transient menu process. These are scoped implementation decisions. No claim of support on untested Windows versions or devices.

### Private use and revision map

[Guide](../../packaging/USAGE.md) · [Release notes](../../packaging/RELEASE_NOTES.md) · [SHA-256 inventory](phase_8_1/SHA256SUMS.txt)

The new directory is **../kirizen-phase-8-1-candidate-0.1.1**. Extract kirizen-0.1.1-windows-x64-portable.zip into a fresh private writable directory. Keep the four programs, documentation and portable marker together. Open kirizen-settings.exe to review preferences. Launch kirizen.exe for direct capture or kirizen-listener.exe for Ctrl+Alt+F8. Ctrl+Alt+F9 exits the listener. Start kirizen-recorder.exe independently and check the selected inputs before recording. Keep the MSI for the lab. The same binaries are available directly under .\target\release, where preferences can use the regular profile.

| Revision | Scope |
| --- | --- |
| cc11cb9 | Phase 8 control |
| 3de4de7 | Authorization and private files |
| ec10a5a | Publication identity |
| 6da8634 | Audio, console and preference checks |
| 0eeba2d | Temporary menu lifetime and version |
| 550e861 | First frame and diagnostics |
| 5a43f77 | Packaging, verifier, MSI harness and portable checks |
| c7de1a6 | Loaded functional checks and evidence replay |
| 498d9e7 | Evidence, reviews and canonical documentation |

The report is the final commit. Its full Git ID is in the ZIP comment of the cumulative review archive at `../kirizen-phase-8-1-review.zip` and in the delivery message. A self-referential commit ID cannot be stored inside its own Git blob. Verify archive CRCs, file membership and each blob against that revision.
