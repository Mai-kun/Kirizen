# Phase 3.1 · Windows region capture application

## Result and scope

The production worker now freezes the visible SDR desktop, offers a region selection, and copies or saves only the confirmed crop. The optional temporary listener starts that same worker. **Local PNG integration verified on this host. Clipboard handoff remains unverified. Both activation targets remain missed.** See the [scoped architecture](../adr/0003-visible-sdr.md), [output decisions](../adr/0004-image-outputs.md) and [independent review](phase_3_1/REVIEW.md).

Started on clean `main` at `2bd39d8`. Four specialists executed assignments with three concurrent slots. A (overlay31) promoted the DIB popup and interaction code. B (output31) integrated ownership, topology revalidation, output decisions and native destination selection. C (lifecycle31) wrote both entry points, hotkeys and shared localized feedback. D (qa31) took the slot released by B to review fixture design, implementation safety and measurements and write the independent replay. The lead owned integration, build admission, timestamp collection, native fixture controller, desktop execution, clipboard failure injection, evidence reconciliation and documentation.

## Run locally

Both release binaries are Windows GUI subsystem executables. No installation, Python, diagnostic flags or permanent shortcuts are required. Launch only when it is safe to freeze **all** visible displays.

| Mode | Executable | Use |
| --- | --- | --- |
| B | `.\target\release\kirizen.exe` | Run directly for one session |
| A | `.\target\release\kirizen-listener.exe` | Keep beside the worker in a trusted directory. Ctrl+Alt+F8 starts capture. Ctrl+Alt+F9 unregisters and quits. |

Left-drag in either direction or click for one pixel. Drag again to replace the region. Use arrows to move it. **Enter or Ctrl+C** requests copy, **Ctrl+S** opens Save, **Escape** cancels. No output on release alone. Keep a pending save dialog in mind when quitting the listener. It can finish separately.

## Owner checklist

- [ ] Only if you consent to replacing the clipboard, prepare a harmless, recognizable test pattern. Launch the direct worker, select a region and press Enter. Wait for `kirizen.exe` to exit. Open a blank document in Paint, paste with Ctrl+V and check dimensions, orientation, colors and the absence of dimming, hints and border. Repeat with Ctrl+C. Report the Windows version, application and outcome without sending private pixels.
- [ ] Save a reverse selection across the two screens under a new Unicode filename. Open the PNG independently. Try that name again and cancel after the collision warning. The first file should remain unchanged.
- [ ] Try a one-pixel click, arrow movement, Escape, fast repeated activation and listener shutdown. Check responsiveness, flashes and both monitors against your earlier experience.

Manual paste demonstrates consumer behavior. Exact RGB and privacy marker checks still require an independent reader in an authorized environment. Do not change clipboard history or sync settings to test them.

## Implementation and safety

One root package with no new dependency versions. The [entry point](../../src/main.rs) serializes worker requests within the session. [Selection](../../src/overlay.rs) borrows the frozen, detached top-down BGRX DIB. The event-driven popup prepares a dimmed image before showing. It restores only the previous region, updates the current one and presents the full buffer. Each output gets dimensions and bilingual action hints according to Windows UI language. The [session](../../src/session.rs) checks topology again and copies just the selected half-open rectangle. It releases the overlay buffer before crop allocation and closes the frozen bitmap before every output dialog or transfer. The 256 MiB admission checks cover overlapping image payloads. They do not cap process or driver memory.

The [listener](../../src/bin/kirizen-listener.rs) uses [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey) with repeat suppression and a [blocking wait](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-msgwaitformultipleobjectsex) for input or child completion. Repeated activations while busy are discarded. F9 targets the verified worker overlay with WM_CLOSE after a bounded startup wait. It never force-kills a user save. A late worker or dialog may outlive listener exit. Temporary bindings only. No shell, registry, autostart, network, update, history or editor integration.

MSVC dumpbin confirmed Windows GUI subsystem for both images. The 236,032-byte listener imports User32 hotkeys, kernel and runtime functions. No direct GDI, DWM, clipboard transfer or file-dialog imports. Windows mapped GDI32 and gdi32full into the listener alongside User32. No Kirizen rendering dependency or PNG path is invoked there. A supplementary binary string check found fdeflate, miniz_oxide, IDAT and the file-dialog entry name only in the 345,088-byte worker. The worker imports BitBlt and SetDIBitsToDevice. It resolves the Save dialog from System32 on demand. See the [registration and module observations](phase_3_1/lifecycle.jsonl).

## Output and interaction evidence

**Clipboard conditional.** No authorized isolated station was available. Windows denied creation in [Phase 2.2](PHASE_2_2_REPORT.md). We did not repeat that operation or replace the interactive clipboard. A native open-only contention check passed. A unit test transferred real movable blocks to a simulated receiver and injected a cleanup failure. The publisher reported AfterTransfer and did not reclaim those blocks. This tests error classification only. Real EmptyClipboard, marker and image transfer, actual cleanup after transfer, publication latency, history/sync suppression, exact reader RGB and paste after exit are outstanding. Before transfer failure, the crop remains available for an explicit PNG alternative. After transfer, the worker warns without retrying. No delayed rendering or Kirizen helper.

**PNG and selection.** The [completed instrumented checks](phase_3_1/complete.jsonl) passed 11/11. Windows GDI+ independently decoded all four outputs exactly, including a one-pixel crop at x = −1, reverse seam drag plus one-pixel arrow movement, a collision followed by another name, and a standard seam selection. The fixture changed behind the reverse selection. The original image survived. Save cancellation produced no file. The driver verified an existing file remained intact and checked RGB8, chunk set and CRCs. Repaint, loss of foreground, injected WM_DISPLAYCHANGE and WM_CANCELMODE, held-button release and empty Ctrl+S followed by Escape passed. Injected cancellation does not reproduce physical display removal or every pointer-capture race.

The [default listener checks](phase_3_1/lifecycle.jsonl) also passed. Two more saved crops matched exactly. A second listener reported a binding conflict, a worker already in selection rejected overlap, a listener without its sibling displayed an error and accepted quit, and F9 during selection ended the active worker and listener. No automated publication shortcut was sent. The [library](../ARCHITECTURE.md#image-outputs) covers independent write and publication errors.

**Incomplete runs.** Preserve the [first filename lookup](phase_3_1/pilot.jsonl) and [three](phase_3_1/dialogs.jsonl) [warning](phase_3_1/timed.jsonl) [timeouts](phase_3_1/buttons.jsonl). The controller initially assumed a direct filename edit and a particular MessageBox button ID. It now finds the single visible nested edit and closes only a verified warning by HWND and PID. After a [synthetic cancel](phase_3_1/checks.jsonl), the next case stopped before launch with injected left input still down. The driver now waits for worker exit over the fixture before releasing and checks release. A [resident fixture guard](phase_3_1/resident.jsonl) rejected incomplete coverage before a second launch. The driver allows bounded fixture setup retries only before activation. Incomplete runs and preflight deferrals are excluded from completed-batch statistics. No prior measurements were replaced.

## Activation and save costs

Windows 11 Pro x64 build 26300, six-core x64 CPU (12 logical CPUs), 16 GiB RAM, discrete NVIDIA GPU. Rust and Cargo 1.100.1, x64 MSVC release, 10 MHz QPC. The dual 1920 × 1080 unrotated SDR displays shared one adapter at 96 DPI, x = −1920 and 0, 74.973 and 144.001 Hz. Fresh workers on the project drive, hashed binaries and unknown cache residency. No verified cold launch. Builds and desktop work were serialized. Compiler spot checks and short bounded preflights cannot exclude background work during trials. All latencies below are milliseconds. Nearest-rank small-sample p99 equals the maximum for 20 observations.

[Twenty alternating pairs](phase_3_1/paired.jsonl) used the same indexed full-desktop fixture, both dim markers, injected drag, observed white edge and Escape. Use these **loaded** comparisons together. Host CPU busy was 99.24%, with GPU spots at 10–16% and disk queue zero. The same [Phase 1.4](PHASE_1_4_REPORT.md) binary previously showed 104.93 ms direct median at 39.22% CPU. Those conditions and probe schedules differ.

| Direct path | To frozen p50 | To submission p50 | To observed dim p50 | To observed edge min / p50 / p95 / max | ≤50 / ≤16.7 |
| --- | ---: | ---: | ---: | --- | --- |
| Phase 1.4 control | 76.73 | 117.53 | 132.94 | 123.70 / 146.71 / 233.57 / 1417.82 | 0/20 · 0/20 |
| Phase 3.1 timing build | 74.75 | 127.56 | 139.38 | 135.99 / 153.92 / 181.56 / 587.66 | 0/20 · 0/20 |

Production responded earlier in 9/20 pairs. Paired median difference +2.62 ms, range −1252.81 to +423.91 ms. Production capture through validated return took 53.48 ms median. Frozen to first submission took 47.14 ms versus 41.63 for the control. No single change can be blamed under this load. Production sequence 5 spent 470.64 ms inside acquisition. The first paired control took 1032.35 ms to return from launch, 1299.87 ms to main. The initial diagnostic launch in the separate pilot spent 740.55 ms inside launch. Attribution remains open.

The observed dim and edge are external upper bounds from desktop samples. No claim of physical scanout, perceived flash absence, earliest possible input or real keyboard latency. The production median edge read alone spanned 7.20 ms. No correction was subtracted. The instrumented worker records capture return, not a full-image source oracle per timed attempt. Full scene checks outside the 56-row hint strip and exact saved crops are separate correctness evidence.

In the 90.94% busy interaction run, five crops including cancellation took 0.173 ms median. The four successful final encode-and-publish intervals took 1.70 ms median with adaptive DEFLATE level 1. The native picker became observable after 667.45 ms median from Ctrl+S, including teardown, crop and scheduling. These small crops and timings exclude any real user's destination choice. Output never gates selection readiness.

**Default executable comparison.** The instrumented run was nearly saturated, so a lower-load preflight (32.29% CPU on the final check) justified [one more set of 20 alternating pairs](phase_3_1/release.jsonl) without production instrumentation. The batch itself reached **90.28% CPU**, so it also counts as loaded. The control had the earlier observed response in ten pairs and the production worker in ten. The paired median difference was −0.17 ms, range −24.07 to +33.75 ms. No consistent direction across the two studies. These runs cannot establish a quiet baseline, precise instrumentation cost or equivalence on other hardware.

| Uninstrumented production vs instrumented control | Observed dim p50 | Observed edge min / p50 / p95 / max | ≤50 / ≤16.7 |
| --- | ---: | --- | --- |
| Release worker | 117.19 | 106.72 / 130.19 / 143.14 / 150.17 | 0/20 · 0/20 |
| Phase 1.4 control | 116.87 | 109.85 / 129.49 / 135.14 / 137.76 | 0/20 · 0/20 |

## Resource and lifecycle checks

The [production listener study](phase_3_1/idle.jsonl) used one process across 100 requests, 90 cancellations and ten Ctrl+S saves. All 100 selections responded and all workers exited normally. GDI+ independently confirmed all ten 366 × 211 PNGs after worker exit. No file came from cancellation. Preflight busy was 70.51–82.42% before the cycle series. Host CPU busy across active cycles was 98.22%, GPU spots 11–23% and disk queue spots zero. Treat these as loaded observations.

The median from Ctrl+Alt+F8 injection to sampled dim markers was 129.54 ms. The observed selection edge ranged 127.02–176.98 ms with p50 142.60, p95 164.28 and descriptive p99 170.34. Both objectives scored 0/100. Median dialog opening took 720.47 ms and automated final submission to file appearance took 273.75 ms across ten saves. This includes Windows dialog and observation latency. The default executable contains no worker timing output.

| During selection, 100 PID and creation-time matched snapshots | Worker | Listener |
| --- | ---: | ---: |
| Median private working set | 34,390,016 B | 614,400 B |
| Median total working set | 45,084,672 B | 5,558,272 B |
| Median private commit | 34,959,360 B | 966,656 B |
| Maximum peak working set through sample | 57,876,480 B | 5,558,272 B |
| Maximum peak commit through sample | 34,992,128 B | 966,656 B |
| Handles | 146 | 60 |

Samples were sequential with at most 13.36 ms from first start to second finish. Maximum approximate combined private working set was 35,016,704 B and private commit 35,958,784 B. Samples can miss transient peaks, especially during the later shell dialog and output. No per-worker GPU attribution. Median lifetime worker CPU across both actions was 93.75 ms. The only extra module at the listener endpoint was sechost.dll.

**Listener objective verified on this host.** External PSAPI snapshots once per second after separate 30 s settles, covering two five-minute windows. All **602/602** private working set samples met the 1 MiB objective. No forced trimming.

| Settled interval | Samples | Private WS range / p50, KiB | Median private commit, KiB | Handles | Recorded CPU delta |
| --- | ---: | --- | ---: | ---: | ---: |
| Before | 301 | 504–520 / 504 | 808 | 53 | 0 ms |
| After | 301 | 404–588 / 572 | 888 | 58 | 0 ms |

The resting increase of five handles mirrors the earlier control. No progressive increase appeared in the 100 active snapshots or either idle series. Exact attribution remains unresolved. Idle CPU counters have finite resolution. Cycle counts increased by 372,660 before and 917,738 after work. The thread count reached two near process ages 300 and 600 seconds. A [bounded thread-origin check](phase_3_1/thread-check.json) using the existing observer on the same PID and creation time mapped the second start address to ntdll.dll. This does not identify a cause or prove zero wakeups. Source review found no periodic timer, idle blit or continuous repaint. No scheduler trace or physical scanout measurement was collected.

[Controlled termination](phase_3_1/recovery.jsonl) ended only the fixture worker during selection with code 43. The listener accepted the next request, which selected and canceled normally. The two production modes left no surviving test process after shutdown. The production worker did not launch a helper.

## Verification and limitations

- [Build and test commands](../TESTING.md#production-application) used the locked release configuration, BuildMgr Balanced and one compilation owner. Formatting and strict Clippy passed. Twenty-four enabled tests passed. Eight ignored workload tests remain separate, with the non-destructive native contention check run explicitly. No repeat of the denied station operation.
- [Replay distributions](phase_3_1/summary.json) cover every nonempty JSONL file. Six completed studies had 197 successful trial rows including controls and deliberate termination. Six incomplete studies retain 21 rows. Two additional preflight deferrals produced no attempts. Per-trial failures and uncertainty are preserved. No personal screenshot, clipboard payload, unsanitized trace or exported PNG is in the evidence.
- The capture core retains its SDR checks. Real hotplug, mixed DPI, rotation, HDR, protected desktop transitions, other adapters, Russian layout on the desktop, UI Automation and physical click routing remain outside verified coverage. Stock hints can clip on small displays. The experimental owner's qualitative acceptance does not establish production usability.
- Windows-first implementation keeps portable image coordinates, checked storage and streaming RGB separate from native window, dialog and clipboard ownership. Wayland placement, permission and input rules and X11 clipboard lifetime require independent decisions. No Linux code or speculative framework.
- Integration choices within scope include one session mutex, system-language English/Russian strings, stock font hints, replacing a region on a fresh drag, normal cancellation on lost focus, bounded listener shutdown and the common Save dialog. No requirement was weakened. No new runtime or preload, platform setting, permanent registration or application networking.

## Proposed Phase 3.2

Pending approval, close the clipboard gate in a suitable environment, test both languages and scaling, improve keyboard-only region creation and accessible feedback, and provide configurable shortcuts with conflict handling. Revisit busy-session feedback, native dialog latency and capture-to-first-presentation costs under representative load. Keep persistent registration opt-in and separately authorized.

## Local commits

- 63872b1936a406d8f146317ee0e0e502f996a94c · feat(app): integrate visible SDR selection, explicit output and temporary hotkeys
- 442948467371d4d0e12b3ddb0e46ef9ded3d0ce6 · test(app): check dual-display output, activation and listener recovery

The documentation commit containing this report can be identified with `git log -1 -- docs/research/PHASE_3_1_REPORT.md`. No push.
