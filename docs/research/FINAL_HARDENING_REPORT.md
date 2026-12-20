# Phase 12 · Final functional hardening

## Outcome

Version 0.1.2 is a private, unsigned evaluation build. The starting revision was `f8eb9323c7571fd58b40da64f50cee3619e00fee`. The [bounded backlog and verification matrix](phase_12/MATRIX.md) updates the earlier inventories. Previous Windows and Linux distributions were checked against their references and left in place.

| Decision | Basis |
| --- | --- |
| Windows private functional build | Usable on the tested host with recording limits. Prefer the portable ZIP. An Auto encoder stall and dual-display pointer exclusion refusal remain visible in the evidence. |
| Windows public readiness | Blocked. Installer transactions, representative performance, broader recording reliability, licensing and authenticity remain open. |
| Linux implementation | Experimental x86-64. Includes real desktop adapters with new preferences, global controls and failure handling. |
| Linux native qualification | Deferred by the owner. WSL2, an isolated virtual X server and synthetic streams do not establish native desktop compatibility. |
| Owner decisions | Choose the eventual native desktop and permitted hardware fixtures, approve any publisher identity and release channel, and obtain distribution clearance before public release. No routine owner QA is required. |

## Windows results

The [independent source assessment](phase_12/WINDOWS_REVIEW.md) and [evidence review](phase_12/EVIDENCE.md) distinguish the production engine from its guarded entry point. Production screenshot, listener and recorder algorithms remain unchanged. Version metadata and fixture coverage changed. No process preloading, service, forced memory trimming, relaxed capture validation or permission change was introduced.

### Audio and video

The lead exercised DXGI with an indexed moving pattern on the covered dual-SDR fixture and played a controlled signal to a non-default playback endpoint. The timing harness used the actual endpoint-wide WASAPI loopback, queue, Media Foundation writer and file publication. Session checks and pixel and waveform guards were active. The fixtures used no microphone and retained no recordings. The [raw observations](phase_12/windows/media.jsonl) include the unsuccessful attempts.

| Requested case | Result |
| --- | --- |
| 640 × 360 at 30, Auto, 4 s | Failed. NVIDIA negotiation logged before the generic stall timeout. No successful audio start established. Keep the error visible. The exact stall site and cause are unknown. |
| Same geometry, software requested, 4 s | 120 decoded frames, 119 ID changes, zero drops. Non-hardware attribute, transform identity unmatched. 402 packets. Peak absolute pulse offset 42.125 ms. Finalization 60 ms. |
| Same geometry, Auto, 12 s | NVIDIA H.264 Encoder MFT identified by negotiated URL and hardware attribute. 360 decoded frames, 358 ID changes, one repeated acquisition and zero dropped slots. 1,202 packets. Peak absolute offset 55.396 ms. Finalization 170 ms. |
| 3840 × 1080 with cursor excluded | Refused when separate pointer metadata remained unproven after 1,994 ms. One display's metadata cannot guarantee exclusion on another. No unsafe fallback. |
| 320 × 180 GIF | All 30 independently decoded frames matched the exact synthetic sequence and 100 ms delay. |

Both completed MP4 tests acknowledged pause at 500 ms with a frozen clock. They closed acquisition at pause and end in under 2 ms each on this fixture. The separate reader checked decoded stereo 48 kHz PCM and spectral dominance at 1 kHz on both channels. Offsets compare pulse onsets to the first decoded video PTS of each media second, including after resume. They measure timeline alignment. Physical synchronization, sustained throughput and all-device reliability remain unknown. The short trials do not reconstruct the earlier silent recording. The missing packet test withheld output. Physical microphone and concurrent source tests require an authorized controlled source.

The [release recorder panel](phase_12/windows/panel/indicator.json) exercised countdown, pause, resume, stop and exit with audio disabled. Its active client readback was uniform. The strip's active appearance and independent decoding of that specific panel output remain unverified. Separate interruption and collision checks preserved the destination. A failed stage may contain sensitive content.

### Windows gate

The [frozen gate](phase_12/windows/build.txt) covered formatting, strict Clippy for default and timing features, release binaries and **123 passing tests**. Of 16 default ignores, 13 entries ran separately. The table in the evidence review includes the failures. The three isolated clipboard station tests remain blocked. No interactive clipboard publication was attempted. Contention and payload construction ran. The historical owner paste acceptance stands.

The packaged [portable run](phase_12/windows/portable.jsonl) covered all four executables under a limited token on Windows build 26300 in a separate Unicode path. The clipboard, OS settings and startup were untouched. Layered checks included both monitors, negative X, seam crops, 48 comparisons and three fault rounds. Independent checks covered 54 PNG cases, five editor saves, both OCR languages, transparency, additional codecs and redaction. MSI inspection compared seven cabinet payloads and four shortcuts. A disposable authorized Windows environment is still needed for installation, upgrade, repair, rollback and removal. A limited token on this account does not qualify a separate standard-user installation.

## Linux changes

[ADR 0011](../adr/0011-recorder-lifetime.md) and the [boundary review](phase_12/REVIEW.md) cover the extension of ADR 0010. Shared Rust continues to own image and document state, history replay, geometry, masks, name validation, exports and descriptor publication. The C adapter owns GTK callbacks, local device grants, key files, native timing and codecs. No new Rust dependency or framework. Cross-language ownership checks cover lengths, masks, dimensions, nulls and layout. GTK callbacks cannot retain borrowed pixels through a mutation. Clipboard offers own independent payloads. Runtime pointer provenance and single-thread mutation remain caller obligations.

* Version 1 recorder.ini validates MP4 and GIF rates, duration, output height and cursor separately. MP4 supports a 500–50,000 kb/s target. Gain, devices, countdown and shortcuts persist. Conflicting writes, invalid versions and unsafe preference paths fail. A remembered microphone cannot authorize input. Reconfirm each attempt. Unavailable saved devices do not select a replacement.
* X11 passive grabs and separately authorized Wayland shortcut sessions are scoped to the recording panel. Denial offers a focused fallback. Stop cancels countdown. The visible panel reports source states and skipped slots. There is no universal panel exclusion. Position it outside a region. Whole-screen recording can include it.
* A five-second quiet PipeWire stream gets a refresh request with one second of grace. Identical refreshed data is valid. Revocation or unresolved freshness withholds publication. A legitimate damage-only stream may fail conservatively. Source health is checked around pause and finalization. A bounded latest-frame slot and active clock distinguish reuse and skipped slots.
* Pulse validates role, name, index, negotiated stereo layout, startup and live source state. The independent reviewer found a Stop race. The worker now checks cancellation during setup and immediately before each uncork and tears down partial startup. A second review identified that Stop during a failed resume could publish only the pre-pause segment. Startup errors now veto publication even when Stop is set. The duplicate declaration was removed. An already dispatched device call can still finish. Real Pulse and microphone behavior is unqualified.
* GTK now reports clipboard registration errors and OCR prerequisites, exposes canvas keyboard guidance and cancels abandoned gestures. History rechecks opt-in and store identity. PNG opens and generated images use anchored directories. The recorder opens its stage via the same Rust no-follow directory walk. It publishes only a synchronized open inode. Separate identity checking and cleanup still require cooperating writers. Use a private local directory.
* The first integrated Xvfb check found a [leftover-stage assertion](phase_12/linux/initial-failure.txt). Countdown alone passed. The assertion alone did not identify the file. The earlier stale-source path could open an encoder and leave a header before any frame. Encoding now starts after source validation. The worker fixture explicitly checks early Stop, symlink rejection and stale topology. A separate assertion checks the folder before any panel test. Nonempty failed recordings can still remain for recovery.

### Linux gate

The [final Linux log](phase_12/linux/gate.txt) records formatting, release Clippy with warnings denied, locked static library and native links with warnings treated as errors, 44 regular tests and all four separately executed profiles. Injected PipeWire checks covered static refresh, stale timeout, revoke, pause and failure. The synthetic mixer exercised gain, silence, invalidation, discontinuity, overflow and cancellation. The media fixture decoded 29 and 59 H.264 frames at requested 30 and 60 rates and nine GIF frames at 10, each deliberately skipping one slot. The stereo AAC fixture decoded 48,128 samples with the two expected tones. These are codec and timing fixtures only.

[Xvfb](phase_12/linux/resume.txt) checked settings, editor transforms, exact 261 × 161 capture, transparent lasso, clipboard readback by an independent GTK client, history retention and mid-session disable, Russian settings, listener recall, conflict, countdown, global pause/resume and clean stop. The worker checked 24 decoded H.264 frames and rechecked the file after a collision. The panel test inspects MP4 structure and absence of an audio track. OCR correctly reported the missing /usr/bin/tesseract. No real portal, Pulse source or microphone was available to these fixtures.

Wayland multi-stream composition, cross-grant recall, Wayland automated scrolling, DMA-BUF, Linux hardware encoding, HDR and isolated-window capture remain implementation gaps. Native single-stream portal grants, real device changes, simultaneous inputs, fractional DPI, clipboard persistence, desktop integration, actual FUSE mounts and distribution compatibility remain qualification gaps.

## Security and distribution decisions

Keep updates disabled. The [distribution review](phase_12/DISTRIBUTION.md) separates checksum integrity, publisher authenticity and multimedia licensing. No new signing identity, external service, downloader or network requirement. Preserve the MIT copyright and included third-party notices. The 42-package notice check does not establish current advisory status. Review actual linked libraries, FFmpeg and x264 terms, H.264 and AAC obligations, AppImage runtime provenance, required sources and signatures before redistribution. No clearance is implied. Core functionality remains local. The OS, portals and clipboard managers can retain separate data. History remains off by default. Local deletion provides no forensic guarantee.

Engineering chose version 0.1.2, a separate recorder profile, the refresh grace period, focus-only fallback by confirmation, retained GTK bindings, a pipe lease for AppImage descendants and conservative refusal of ambiguous cursor exclusion. None changes the performance target or authorizes distribution.

## Coordination

The lead owned architecture, the job and descriptor contracts, manifests, integration, policy, diagnostics, evidence and all execution. The dependency order was baseline preservation, parallel reviews and implementation, integration, synthetic fixtures, reviewer corrections, final gate, private packaging and reconciliation. The four available slots allowed a peak of three concurrent specialists plus the lead. Sixteen specialist assignments used exclusive ownership. No subagent verification or other execution-policy violation was observed.

| Specialist | Handoff |
| --- | --- |
| preferences12 | Recorder schema, persistence and preference fixtures |
| shortcuts12 | X11 grabs, listener sharing and portal bindings |
| controls12 | GTK recorder, countdown and confirmation |
| boundary12 | Rust ABI, borrowed views and bridge tests |
| stream12 | PipeWire lifecycle and injected failures |
| pulse12 | Pulse routing, stereo validation and mixer tests |
| ui12 | Clipboard, editor and OCR interaction |
| output12 | Publication and history checks |
| gui12 | Xvfb interaction scripts |
| runtime12 | AppRun, host diagnostics and package checks |
| winreview12 | Windows capture, cursor and timing assessment |
| distribution12 | Dependency, runtime and trust assessment |
| risk12 | Native ownership and failure review |
| matrix12 | Finite backlog and acceptance checks |
| evidence12 | Windows output and release evidence review |
| linuxfinal12 | Linux evidence, ownership and resume review |

Handoffs were static until the lead ran the corresponding checks. [Reproduction](phase_12/REPRODUCE.md) describes the profiles and restrictions. The two independent reviews [for Windows](phase_12/EVIDENCE.md) and [for Linux](phase_12/LINUX_EVIDENCE.md) record evidence as it stood at review. Lead follow-ups below supersede intermediate findings.

## Final gate and operating limits

The reviewer’s audio resume finding was corrected in 4f13bbb. The final [worker fixture](phase_12/linux/resume.txt) linked a test-only source, paused after valid silent audio, then injected an error setting up that source while setting Stop. It verified that no final filename appeared. This cannot verify physical removal or timing inside a live device call. Stopping after an encoder writes a header can still leave a sensitive incomplete file.

The lead used one managed project slot across Windows and WSL. Balanced BuildMgr handled every compilation and package batch. The Linux driver sets two Cargo workers. Opaque wrappers have job containment and no independently verified child worker limit. The launcher reported partial disk coverage at times. No admission safeguard was bypassed. Native runs used prebuilt artifacts serially. Other projects were active on this workstation.

| Batch | Queue / admission / managed seconds | Result |
| --- | --- | --- |
| Windows frozen gate and private staging | 0.009 / 1.530 / 204.55 | Passed |
| Linux first gate | 27.481 / 1.548 / 105.97 | Passed. Subsequent Xvfb assertion exposed the stage issue. |
| Linux after stage changes | 117.748 / 8.464 / 119.48 | Passed including subsequent Xvfb. A later reviewer identified the resume race. |
| Package driver via WindowsApps alias | 332.614 / 1.528 / unavailable | Launch denied after admission. No artifact generated by this attempt. |
| Explicit interpreter, tampering, final Linux gate and packaging | 396.426 / 1.548 / 121.16 | Passed. No compiler ran concurrently within the project. |

The Windows binaries were compiled from the Windows source represented by 05689dc. Later production changes were Linux-only, including the target-gated PNG open. All four executable bytes and shipped documents were rechecked against the saved manifest after integration. The Windows [integrity exercise](phase_12/windows/integrity.jsonl) accepted two intact inputs and rejected 36 negative cases without rewriting their references.

### Performance

The verified previous portable pair was staged for one bounded comparison. [Direct preflight](phase_12/windows/vs81-direct.jsonl) deferred after 60 seconds with a competing compiler. A final preflight also found external compilation. Zero scored pairs, no fresh direct or resident p50 or p95 and no claim of improvement. The older loaded medians of 146.28 ms direct and 160.65 ms resident both missed 50 and 16.7 ms. The prior 602 minimal listener samples below 1 MiB and approximately 920 KiB after tray dismissal remain evidence for that earlier build only. A compilation-free workstation is needed for matched performance data.

The [cost review](phase_12/WINDOWS_REVIEW.md) found the earlier duplicate clear already removed, historical blit and flush around 44–50 ms, hint setup under 3 ms and composition to submission around 26–29 ms. Retain the proven path. No speculative first-paint change justified removing validation or weakening initial interaction. The release ZIP observer retained a 915 ms direct launch bracket on the loaded host. This bracket includes process launch and scheduling. It cannot identify the cause of first-use delays or substitute for overlay readiness. See [performance](../PERFORMANCE.md) for the short Linux sample and its limits.

### Distribution and evidence

All output is under **../kirizen-phase-12-private-0.1.2/**. Obtain the [Windows reference](phase_12/manifest.json), [Windows list](phase_12/SHA256SUMS.txt) and [Linux list](phase_12/SHA256SUMS) from the reviewed commit. All four package hashes and both exact file sets were compared after copying. Copying Linux files to the Windows drive could not preserve their timestamps. The bytes matched. Use chmod +x for the AppImage after transfer.

| File relative to the output directory | SHA-256 |
| --- | --- |
| windows/kirizen-0.1.2-windows-x64-portable.zip | 2e0f709a91332860c7e32fd7ebbd3423155f370be7a529965c6f04b6e24b1100 |
| windows/kirizen-0.1.2-windows-x64.msi | 747241dfcf7172c5810c45e98b87e6a752970f7cfbd9b14baa3030ced7f00832 |
| linux/kirizen-0.1.2-experimental-linux-x86_64.tar.xz | b2483be6199d032db3e7ca79a326f4a00a92eb65c2b94d4de0b1a203e5746af2 |
| linux/kirizen-0.1.2-experimental-linux-x86_64.AppImage | 77f967ca0a2b09703417a829de0dd36defa610d44a56901aace44657d2eb4d16 |

Both Linux formats require host libraries. Both ELF programs reference GLIBC_2.39. The recorder needs the FFmpeg 6 ABI, PipeWire and Pulse. Check [dependencies](../../linux/DEPENDENCIES.md) and [tool hashes](phase_12/linux/tools.txt). The [inspection](phase_12/linux/package.txt) compared the binaries, launcher assets, guides and notices, ran the loader checks and headless diagnostics, rejected an absent component and verified failure status propagation. The lifetime test used a simulated descendant. Actual FUSE retention and automatic startup remain unqualified. The [extracted tar application](phase_12/linux/archive.txt) passed the Xvfb workflow. An early screenshot helper reused stale X window dimensions. The final evidence uses current geometry on the private X server.

Windows synthetic views include [Settings](phase_12/windows/windows-ui/settings-light.png), [Editor](phase_12/windows/windows-ui/editor-dark.png), [History](phase_12/windows/windows-ui/history-dark.png) and [Countdown](phase_12/windows/panel/countdown.png). GTK views from the extracted archive include [Settings](phase_12/linux/ui/settings.png), [Editor](phase_12/linux/ui/editor.png), [Recording setup](phase_12/linux/ui/record-setup.png) and [Recording controls](phase_12/linux/ui/record-active.png).

### Optional usability review

On Windows open ./target/release/kirizen-settings.exe or extract the ZIP first to isolate preferences. Run kirizen.exe for direct selection, kirizen-recorder.exe for recording and kirizen-listener.exe only for optional resident activation. Escape cancels a screenshot. For Linux see the [private guide](../../linux/USAGE.md). Feedback on control clarity and recording status is welcome. No functional checklist is required.

## Revision record

- `13ef86a` chore(release): version the private 0.1.2 candidates and preserve upgrade controls
- `05689dc` test(windows): pair covered desktop acquisition with guarded WASAPI playback
- `d166f99` fix(linux): validate native spans and pin file and clipboard ownership
- `a2ea127` fix(recorder): bound stream freshness and prevent pre-frame publication
- `cc60ddc` feat(linux): persist recorder profiles and bind scoped session controls
- `95764d0` fix(packaging): diagnose Linux host libraries and retain AppImage child lifetimes
- `4f13bbb` fix(recorder): withhold publication on concurrent stop and failed audio resume
- `7c833e4` docs(qa): record platform gates and preserve private artifact references

The final documentation commit adds this report. Its own object ID is recorded in the archive comment and the delivery handoff because embedding that ID would change the commit. The review file is ../kirizen-final-hardening-review.zip. Compare the ZIP comment with git rev-parse HEAD, validate all CRCs, then compare the exact member set and every decompressed Git blob identity against git ls-tree -rz HEAD. The archive excludes the working tree's unrelated untracked ZIP, build outputs, distribution packages and private profiles.
