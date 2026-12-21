# Verification strategy

## v0.1.1 release checks

The [publication record](research/release_0_1_1/VERIFICATION.md) supersedes previous asset selections. Run Python 3.11+ and OpenSSL 3 with the native Rust gate. The portable replacement test calls python on Windows or python3 on Linux to generate a synthetic v0.2.0 without using production credentials. Run python -B packaging/test_manifest132.py and the existing privacy, update and integrity suites. Never substitute a live profile for the disposable installation or clipboard gate.

Use the [reproduction procedure](research/phase_13/REPRODUCE.md) and [coverage matrix](research/phase_13/MATRIX.md). Prefer a disposable Windows 11 guest. A temporary per-user host test requires specific consent and isolation from existing data. Never use a personal clipboard. Authenticated synthetic fixtures cannot authorize production updates.

Run the [focused Windows gate](research/phase_8_1/REPRODUCE.md) with the verified [Phase 8 control](research/PHASE_8_REPORT.md). Preserve earlier controls. Use only disposable portable preferences, synthetic windows and a vacant foreground. Use only generated audio and approved synthetic pixels for media checks. Never open a live microphone, sample private audio or publish the personal clipboard. Inspect decoded timing and media content. Use only isolated, non-default playback for real loopback. [Performance](PERFORMANCE.md) defines event letters, measurement conditions, sampling, distributions and shortfall handling. Follow the [security model](SECURITY.md) for all fixtures and traces.

## Production application

Run from the root with x64 Rust MSVC and cached locked dependencies. The main agent alone runs checks. Before rebuilding, preserve the [hash-matched 3.2 pair](research/phase_3_2/resources.jsonl) in `target/control32/`. Read the [resource rules](../AGENTS.md). Run each step separately and stop on failure.

```powershell
$mgr = "$env:LOCALAPPDATA/BuildMgr/buildmgr.exe"
cargo fmt --check
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo clippy --frozen --release --all-targets --features timing -- -D warnings
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo test --frozen --release --features timing --all-targets -- --test-threads=1
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo build --frozen --release --features timing --bin kirizen
New-Item -ItemType Directory -Force target/timing45
Copy-Item target/release/kirizen.exe target/timing45/
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo build --frozen --release --bins
```

Check release PE subsystem and imports with MSVC dumpbin. The [desktop driver](../tests/product.py) uses the [3.1 harness](../tests/app.py), prebuilt region control, x64 Python and NumPy. Require the exact dual SDR geometry below, no other Kirizen instance, free Ctrl+Alt+F7/F8/F9 and an unattended non-sensitive desktop. It covers both displays, injects inputs and uses only disposable portable preferences. Never click the startup control or publish to the interactive clipboard. The routing test holds the clipboard open without reading or clearing it. Failure to acquire that lock must prevent those probes.

```powershell
$out = "target/check-$(New-Guid)"
New-Item -ItemType Directory $out
foreach ($case in 'settings','hints','routing','smoke','lifecycle','recovery','repeat') {
    python -B tests/product.py $case "$out/$case.jsonl"
    if ($LASTEXITCODE) { throw $case }
}
python -B tests/replay_app.py "$out/smoke.jsonl" "$out/lifecycle.jsonl" "$out/recovery.jsonl"
foreach ($case in 'workflow','modes','editor') {
    python -B "tests/${case}45.py" "$out/$case.jsonl"
    if ($LASTEXITCODE) { throw $case }
}
python -B tests/modes45.py --panel "$out/panel.jsonl"
foreach ($case in 'direct','resident','resources','timing') {
    python -B tests/performance45.py $case "$out/$case.jsonl"
    if ($LASTEXITCODE) { throw $case }
}
python -B tests/performance45.py replay "$out/direct.jsonl" "$out/resident.jsonl" "$out/resources.jsonl" "$out/timing.jsonl"
python -B tests/editor45.py "$out/editor.jsonl" --replay
```

Use the functional suites to check behavior only. The settings probe reads the active listener state, holds a conflicting shortcut, checks rollback, applies a replacement and injects a taskbar restart message. Monitor exact PNG output, hint-line stability and rapid follow-up capture. Physical display timing, real Explorer restart, successful Ctrl+C paste, effective sign-in registration, high contrast and assistive technologies need separate evidence. Do not persist personal pixels, paths or clipboard contents.

For measurements use the final release binaries, no project build and external compiler checks. Record any overlap or interrupted batches. Direct trials alternate versions, resident trials use three-request blocks in reversed order. Isolate post-work idle observations by tray setting. This small screen is separate from the [full listener qualification](research/PHASE_3_1_REPORT.md#resource-and-lifecycle-checks), which used 30-second settles and five minutes at 1 Hz on each side of 100 captures. Retain the timing feature for optional diagnostics. Do not use the historical controller on live preferences. The editor driver independently decodes saved PNGs with GDI+, checks keyboard commit, actual-size pixels, transformed output and discard refusal. Use [the current report](research/PHASE_4_5_REPORT.md) for precise limitations.

## Image outputs

Run at repository root on x64 Windows with Rust MSVC and the cached lockfile. Use BuildMgr Balanced for compilation, one stage at a time. The noncompiling controller uses x64 CPython, NumPy, Windows GDI+ and two prebuilt test binaries. It needs no personal image, real desktop capture or installed clipboard client.

```powershell
$mgr = "$env:LOCALAPPDATA/BuildMgr/buildmgr.exe"
cargo fmt --check
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo build --frozen --release --lib
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo clippy --frozen --release --all-targets --features timing -- -D warnings
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo test --frozen --release --features timing --lib --test outputs --test export -- --test-threads=1
```

Use the **exact** unit and outputs paths printed by Cargo. The following example matches the recorded Cargo 1.100.1 layout. Substitute the current hash components when they differ. Run after compilation, on a reasonably quiet machine.

```powershell
$unit = 'target/release/build/kirizen/1d751a3af9440383/out/kirizen-1d751a3af9440383.exe'
$outputs = 'target/release/build/kirizen/098af865b938def2/out/outputs-098af865b938def2.exe'
$log = "target/output-$(New-Guid).jsonl"
python -B tests/check_outputs.py $unit $outputs $log
if ($LASTEXITCODE) { throw 'Keep incomplete evidence separate' }
python -B tests/replay_outputs.py $log
```

The [controller](../tests/check_outputs.py) opens and closes the clipboard for a contention check without inspecting or replacing data. It measures nonpublishing preparation separately. Only a new [private window station](../tests/output_station.py) may run the destructive cases. A second process checks the marker, DIB and synthesized bitmap after the publisher exits. A station creation denial records deferred coverage. Never substitute a second desktop on the interactive station, clear a personal clipboard or run the destructive cases directly. Skip clipboard work with `--png-only`.

The [synthetic workload](../tests/outputs.rs) covers opaque crops, padding, a seam, solid, gradient, entropy and indexed inputs. Validate every channel after independent GDI+ decoding. Require RGB8 and only IHDR, IDAT and IEND with valid checksums. The controller removes its own temporary directory. Reject partial logs, overlapping process identities, missing decodes and implausible timings. Historical first-pass rows use the two original modes. Current builds rotate three modes. Run `python -B tests/replay_outputs.py docs/research/phase_2_2/outputs.jsonl docs/research/phase_2_2/compression.jsonl` for the [recorded study](research/PHASE_2_2_REPORT.md).

## Capture core

Use the repository root in PowerShell, x64 Windows MSVC Rust and the cached lockfile. Submit one finite job at a time under the [build policy](../AGENTS.md). If dependencies are absent, fetch the locked inputs separately. The default tests do not acquire desktop pixels. The timing feature includes four QPC markers for the native comparison.

```powershell
$mgr = "$env:LOCALAPPDATA/BuildMgr/buildmgr.exe"
cargo fmt --check
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo build --frozen --release --lib
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo clippy --frozen --release --all-targets --features timing -- -D warnings
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo test --frozen --release --all-targets --features timing
```

**Native desktop checks cover both screens.** Use an unattended interactive desktop without sensitive content or competing compilation. The rig requires unrotated 1920 × 1080 SDR outputs at (0,0) and (−1920,0), x64 Python and NumPy. Keep the two ignored tests behind the [fixture controller](../tests/observe.py). It sets the test opt-in only for its child processes. It verifies a synthetic scene with an opaque layered window before each launch. No input injection, clipboard operation or capture storage. Unexpected content invalidates the run.

Use the two executable paths printed by the successful test invocation, including their exact hashes. When multiple builds are present, assign those specific paths instead of relying on the single-match checks below.

```powershell
$unit = @(Get-ChildItem target/release/build/kirizen/*/out/kirizen-*.exe)
$native = @(Get-ChildItem target/release/build/kirizen/*/out/native_sdr-*.exe)
if ($unit.Count -ne 1 -or $native.Count -ne 1) { throw 'Select the current pair explicitly' }
$python = python -B -c "import sys; print(sys.executable)"
$raw = "target/run-$(New-Guid).jsonl"
& $python -B tests/observe.py $unit[0].FullName $native[0].FullName $raw
if ($LASTEXITCODE) { throw 'Preserve the incomplete run and inspect the failure' }
python -B tests/replay.py $raw
```

Three failure rounds substitute selected API return values, simulate a changed output and exercise early cleanup. Compare resource counts after each round. The [native test](../tests/native_sdr.rs) alternates 24 pairs against the unchanged region acquisition module in one test process. Compare discovery through frozen pixels, GDI setup, blit, finish, crop and source release separately. Check every RGB pixel, crop extent, PID, QPC order and handle trend. Preserve failed or interrupted files separately. The [offline replay](../tests/replay.py) rejects incomplete evidence. Never score library acquisition as overlay readiness.

Replay the recorded run with `python -B tests/replay.py docs/research/phase_2_1/native.jsonl`. See [results](research/PHASE_2_1_REPORT.md) and [independent review](research/phase_2_1/REVIEW.md).

## Phase 1 prototype matrix

Use one external observer and small disposable experiments. First establish A. B, C and D can then share its timing conventions. Build E from surviving paths only. Use F to compare real lifetimes. Serialize builds and benchmark runs. Complexity estimates are relative and exclude obtaining hardware.

**Common prerequisites.** Record the release toolchain and environment. Use the local Windows 11 x64 system, standard account, offline synthetic desktop, known numbered frames with pixel rulers and color patches, and a quiet interval. Start with one 1080p output, then the dual-display negative-origin setup. Compare the [proposed Windows 11 floor](research/WINDOWS_11_REVISION.md) with 26H2. Add mixed DPI, rotation, HDR and multi-adapter systems as available. Mark missing fixtures as coverage gaps.

**Common output and gate.** Supply runnable instructions, binary identity, raw events, resource series, distributions, errors and a recommendation with uncertainty per candidate. Reject incorrect or unsafe paths for the affected use. A documented miss can complete an experiment without qualifying the candidate. Keep a decision open when evidence is inconclusive.

**Eliminate in stages.** Check API availability, privacy, licensing and obvious deployment blockers first. Run a small correctness and resource trial next. Escalate only viable candidates to the full protocol. Do not run a Cartesian product of capture, UI and topology options.

**Historical Windows experiment review.** For each survivor record assumptions about process and dependency isolation (A/B), authorized sources and pixel ownership (C), placement, scaling and accessibility (D), cancellation, presentation and clipboard lifetime (E/F). Check the [Linux capability matrix](research/LINUX_PLATFORM.md) and both package formats. Document what can be reused and what needs platform work. No Linux experiment is required. If a consequential choice becomes impossible to resolve from contracts and Windows results, state the single disputed assumption and seek separate authorization before testing it on Linux.

### P1-A · Minimal process startup · low complexity

- **Hypothesis and scope.** Launch and loader work may consume much of the cold budget before useful Rust work. Measure a minimal Windows-subsystem Rust `std` executable with no UI. No prototype dependencies.
- **Setup and method.** Use an already running launch harness, QPC and an ETW process trace where available. Otherwise identify processes by handle, PID and creation FILETIME and report clock correlation limits. Mark A, P, I, ready signal and Z. Inspect imports, actual module loads, faults, file reads and memory. Separate fresh/warm, first boot and evidenced cold samples. Add a matched MSVC control only if needed to attribute costs.
- **Output and acceptance.** Produce an interval breakdown with startup distributions, observed combined OS/runtime cost and remaining time to each objective. Require matched process starts and exits, ordered events within uncertainty and measured observer overhead. Bound any unresolved runtime share.
- **Decision.** Choose the measurement baseline and whether startup needs deeper attribution before UI work.

### P1-B · Resident listener · low to medium complexity

- **Hypothesis and scope.** A blocking Rust `std` thread can deliver shortcuts within the listener budget. Requires A, an unused test chord and a controlled collision. Use RegisterHotKey and GetMessage with no graphics. Add a window only for demonstrated integration needs.
- **Method.** Measure registration cost, message delivery, rebind, held keys, cancellation and quit. Exercise a no-op activation in process and, if useful, as a fresh role of the same image. For worker tests split launch from dispatch and acknowledgment. Only compare bounded local IPC with direct dispatch if an existing peer needs requests. Test timeouts and invalid peers. Profile loaded modules, private pages, CPU and scheduler events in the idle protocol. Compare a separate listener binary only for import coupling. Test reduced runtime only if attribution identifies material removable cost.
- **Output and acceptance.** Report before/after idle series and hotkey outcomes. Require one dispatch per intended trigger, visible conflicts, safe unregister and no idle polling, capture or unnecessary wakeups. Flag every budget exceedance. Recheck with actual session work in F.
- **Decision.** Determine whether the listener is feasible, which topology merits testing and whether runtime work is justified.

For Phase 1.1 record the launch API bracket, OS creation and exit FILETIMEs, earliest main QPC, child signal marker and separate observer receipt. When a privileged ETW trace is unavailable, keep the clock domains explicit and leave loader attribution open. Exercise the listener with temporary bindings and distinguish injected events from posted control messages. Measure registered idle after a 30 s settle for five minutes at 1 Hz, then repeat after 100 no-op busy/cancel cycles. These checks do not establish post-capture cleanup or an interactive frame.

### P1-C · Capture backends · high complexity

- **Hypothesis and scope.** Setup cost and source fidelity may favor different APIs. Requires A, the indexed scene and a controlled test window. Compare GDI BitBlt to a DIB, DXGI Desktop Duplication and Windows Graphics Capture (WGC) on the same visible SDR output. Test direct WGC window capture separately, including owned popups. Keep GDI as a visible SDR control only. Never substitute it for denied access or assume equivalent window isolation.
- **Method.** Hold cursor semantics, scene, pixel bounds and final destination constant. Time G, F, any readback or upload, conversion and Z separately. Record native-resource readiness as well as comparable CPU pixels. Compare static and moving scenes, then test occlusion, target close, output seams, device loss, denial and available extended fixtures. Record skew, format, peak RAM and GPU costs.
- **Output and acceptance.** Produce a per-source capability table with pixel diffs and failure traces. Require exact indexed geometry and deterministic SDR reference pixels on lossless paths. Declare conversion tolerances before color trials. Reject stale, clipped, contaminated or unauthorized frames. Require bounded waits and cleanup.
- **Decision.** Shortlist capture paths by source, including whether a fallback provides unique coverage and what transfers E must measure.

### P1-D · Rendering and overlay · medium to high complexity

- **Hypothesis and scope.** A CPU frozen-image overlay may reach usable input sooner, while a GPU path may improve drag pacing. Requires A and a synthetic frozen buffer independent of C. Compare an opaque borderless Win32 DIB window with D3D11/DXGI flip presentation and Direct2D/DirectWrite where needed.
- **Method.** Match pixels, selection, text, controls and DPI. Observe W, G, S, V and R. Probe the first drag and Escape, then script the same drag and measure displayed frame intervals, misses, CPU/GPU, memory and static presents. Test one and two outputs. Introduce composition only for a demonstrated layering need. Test one small toolkit panel only if controls, accessibility or maintenance justify it. Check real dependency versions, license terms, text shaping and the [Linux integration implications](research/CROSS_PLATFORM_UI.md) before expanding the trial.
- **Output and acceptance.** Produce visibility evidence, input timing brackets, pacing distributions, bilingual text and keyboard/accessibility checks. Require accurate selection across seams, no flash of stale content, usable input, cancellation and no continuous redraw when still.
- **Decision.** Select the smallest credible overlay candidates for E. Keep the editor toolkit open.

### P1-E · End-to-end activation · high complexity

- **Hypothesis and scope.** Copy transitions and first presentation may dominate isolated API gains. Requires A, C and D, plus B for listener trials. Join one correct capture/overlay pair first. Add one challenger only if it tests a specific bottleneck.
- **Method.** Launch against a changing indexed desktop. Freeze prior to showing chrome, verify visible source IDs and exercise immediate drag, confirm and cancel in separate runs. Record H or A through R, C and Z, including all outputs and transfers. Compare static scenes, activation during a display change and repeated cleanup.
- **Output and acceptance.** Supply the critical path, visible frame proof, input bounds, peak resources and rate meeting both latency objectives per condition. Require valid frames, successful probes and clean cancellation. Report cold feasibility as unresolved without cold evidence.
- **Decision.** Identify the viable combinations and the first optimization worth testing. Avoid inferring end-to-end performance by adding independent medians.

### P1-F · Operating modes · medium complexity

- **Hypothesis and scope.** A minimal listener may improve activation enough without retaining graphics. Requires B and E. Compare direct and shell-triggered Mode B with Mode A using the same slice. Compare in-process dispatch and one justified worker choice if residual state or startup warrants it.
- **Method.** Alternate runs in matched cache groups. Time actual activation including process launch, any IPC, input readiness and last exit. Repeat success, cancel, busy, failure and worker crash. Inspect aggregate idle, peaks, GPU and handle trends. Validate no hidden descendants or scheduled relaunch.
- **Output and acceptance.** Supply a mode cost table. Require zero surviving processes for B and restored listener-only idle for A. Evaluate all applicable targets separately. If repeatable setup dominates, estimate the upper bound saved by pre-initialization, retained resources, wakeups and recovery costs from E. Request review before any Mode C implementation.
- **Decision.** Recommend process and executable topology, whether IPC is necessary and whether there is evidence for a separate Mode C study. Both required modes remain in scope.

### Phase 1.3 reference observation alongside P1-E and P1-F

Use [Windows Snipping Tool](https://support.microsoft.com/en-us/windows/apps/use-snipping-tool-to-capture-screenshots) as a lightweight external reference where observable. No instrumentation inside the reference app and no modification of its registration or OS settings.

1. Record Windows build, Snipping Tool package, capture mode, monitor layout, refresh, defaults, focus, prior activation and visible background state. Use the same offline numbered scene and rectangular region. Compare hotkey-to-selection against hotkey-to-selection, never an editor launch against a capture overlay. Record the different shortcuts and any unobservable cache or residency state.
2. Alternate a pilot of ten paired runs, using Win+Shift+S for the reference and an available equivalent Kirizen binding. Use synchronized external video or an equivalent external observer for trigger H and correct visible scene V. Vary probe timing across trials. Bracket R with the last missed and first successful drag or cancel. If only a successful probe is available, report an upper bound. End before saving where possible. If a required start or response cannot be observed, mark the comparison inconclusive. Keep any unmatched direct-launch scenarios separate.
3. Report paired observations, misses, median and range, camera interval, trigger synchronization, probe spacing and uncertainty. This small pilot is descriptive. Expand only if it can resolve a decision. No tail or cold-cache claims from the pilot.
4. Compare only the externally observed H-to-R intervals for both products. Show Kirizen's internal QPC/ETW events in a separate diagnostic series. Never infer reference initialization or first-frame timestamps from visible output. The reference cannot replace a target or erase a Kirizen failure.

## Phase 1.4 focused checks

- Verify both release hashes against the final P1-E/F observations. Retain the same fixture, worker and mode schedule for 24 pairs. Record load before and during each study. A clear build slot alone does not establish a quiet desktop. Keep early foreground and visibility-first probes distinct. Do not equate either desktop sample with optical scanout.
- Use six alternating direct-launch pairs to compare internal boundaries under normal and deferred desktop observation. Never score a deliberately delayed probe against the interaction objectives. Retain every timeout and log the original interaction failure before secondary cleanup waits.
- Inspect listener handle types at registration, during selection and after successive completions. Repeat full idle qualification only for changed lifecycle code or evidence that invalidates the prior qualification.
- Start the held-button check exclusively on the covered fixture. Require no selection from an orphan release, safe Escape and successful subsequent selection. Stop on unknown input ownership. Check reverse seam, one pixel, focus loss, duplicate activation and no-argument invocation.
- Repeat the external pilot with one fixed drag schedule across ten alternating pairs. Keep the exact restored-source criterion. A near match within two RGB levels is diagnostic only. Report unmatched attempts separately.

## Ongoing test layers

| Layer | Checks and evidence |
| --- | --- |
| Pure logic | Table and property tests for negative coordinates, clipping, one-pixel seams, rotations, checked stride/size, alpha, undo and localized messages. Keep minimal synthetic regressions. |
| Native integration | Inject lost devices, session changes, stale callbacks, unsupported APIs, clipboard contention, permission errors, full disks, corrupted files/settings and repeated teardown. Track handles and late writes. |
| Desktop workflows | Use UI Automation where available and independent pixel references. Test keyboard-only, Narrator, visible focus, contrast, text scaling, both locales and layouts, motion/sound toggles, mixed refresh and DPI, remote sessions and physical displays. Verify paste after exit and reopen exports. |
| Adversarial | Fuzz bounded parsers and IPC if used. Test denied captures, history off, redaction twins, blocked egress and attempted network calls. Use isolated synthetic fixtures for update integrity and rollback. |
| Release | Test clean portable and installed paths, ordinary-user operation, offline resources, upgrade, interrupted install and removal. Repeat performance baselines on equivalent hardware. Document missing cases. |

At native Linux qualification time, repeat the applicable layers on native Wayland and X11 with AppImage and native executable. Record missing portals, changed grants, absent tray or clipboard manager, stream loss, post-exit paste, fractional scaling and screen reader access. Track compositor and service costs separately. Xwayland alone cannot establish coverage of either native session.

For defects first preserve a failing reproduction where feasible. Record expected and observed behavior, versions and a minimal safe fixture. Verify the fix against the original failure and neighboring cases. Keep raw traces private and provide a sanitized summary.

## Autonomous candidate verification

The lead runs the [Windows gate](research/phase_8_1/REPRODUCE.md) and records each material outcome in the [matrix](research/phase_8_1/MATRIX.md). Cover release and diagnostic builds, independent decoding, moving desktop IDs, endpoint loopback when isolated, publication vetoes, staged package inspection and execution under disposable settings. Test startup, installation, upgrade and removal in disposable systems only. No routine functional checks are assigned to the owner. Never execute all ignored tests together. Permission to capture generated media does not authorize the personal clipboard, microphone or other applications' audio.

## Experimental Linux gate

Run from the root as an ordinary user with the [native prerequisites](../linux/DEPENDENCIES.md). On the managed Windows host use the sole BuildMgr slot for each WSL build or package, separately from Windows. The host-specific linux/env.sh selects a private SDK and output tree. Other hosts can set CARGO_TARGET_DIR and use their own Rust 2024 toolchain.

1. Run `bash linux/build.sh gate`. This checks Rust formatting, strict release library Clippy, locked tests, static linking, C warnings as errors, mixer and codec fixtures. Windows binaries are separate Cargo targets. The Linux build uses the library only.
2. With KIRIZEN_CODEC_FIXTURE pointing to a fresh, absent child under a private temporary directory, run `cargo test --locked --release --lib -- --ignored --test-threads=1` through the manager. Remove only the synthetic fixtures. Inspect both ELF files with file, readelf and ldd.
3. Run `bash linux/smoke.sh /absolute/path/to/release` on these prebuilt files. This needs Xvfb, xauth, xdotool, dbus-run-session, Python 3 and Xlib. Use the wrapper to isolate the display, clipboard, home, session bus and audio. Never aim smoke.py at a personal desktop.
4. Use squashfs-tools and the [pinned APPIMAGE_RUNTIME](APPIMAGE.md) with its adjacent license file. Set KIRIZEN_STILLS=1 throughout for public packages. Run `bash linux/package.sh /absolute/path/to/release /fresh/output` through the manager, then `bash linux/check-package.sh /absolute/path/to/release /fresh/output` for the locally built packages. Check against a separately retained manifest. The test extracts and runs unprivileged. FUSE and desktop integration remain unqualified.

[Gate evidence](research/PHASE_9_11_REPORT.md) records Windows frozen builds and applicable profiles. Desktop testing deferred in the current authorization includes the native Wayland and X11 checks described above.

## Final hardening

Use the [Phase 12 procedure](research/phase_12/REPRODUCE.md) and [evidence](research/FINAL_HARDENING_REPORT.md). Keep a failed attempt even if a later attempt succeeds. Distinguish the Windows production engine harness from interactive configuration, injected stream state from a real Wayland grant and isolated Xvfb from a native desktop. Keep real microphones out of these fixtures. Verify the copied artifacts against separately trusted references without regenerating the references.

## Publication history

Follow the [history audit](research/PHASE_13_1_HISTORY.md). Run `python -B packaging/audit_history.py` and reconcile all unexpected references, media, archive or secret indicators. The count-only inventory never authorizes publication. Run `python -B packaging/test_privacy.py` for synthetic build path checks. Verify executable bytes before compression, compare installed bytes in a disposable guest and preserve the original artifact pins.
