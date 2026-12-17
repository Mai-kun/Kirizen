# Phase 3.2 · Configurable Windows capture

## Executive summary

Windows visible SDR capture now has bilingual settings, optional resident and tray operation, configurable shortcuts and workflows, appearance and feedback. The application remains offline. Native checks reproduced successful output and rapid reuse. Composited hints held steady at the sampled positions. The minimal listener met 1 MiB in this short screen, with a higher footprint than Phase 3.1. Both activation objectives remain missed. This release is ready for owner review within the limits below.

## Owner acceptance of Phase 3.1

The owner confirmed Enter copied the selection and Paint pasted it after worker exit. Ctrl+C was not manually tested. The image was absent from Windows clipboard history, consistent with the exclusion request. This closes the user handoff gate in [ADR 0004](../adr/0004-image-outputs.md). Independent exact RGB, universal consumer compatibility and cloud-sync exclusion remain unverified.

Ctrl+S saved correctly. The overlay felt fast, about equal to the experimental prototype. Selection was perfectly smooth with no activation flash. Dual monitors, resident activation and repeated requests worked. The shortcut hints flickered during selection. This is qualitative evidence only.

## Dependency graph and ownership

The main agent owns coordination, shared contracts, settings application, catalog integration, build admission, all execution, release evidence and documentation. No duplicate checkout or target directory. Every handoff starts execution-unverified.

| Dependency | Independent work | Join |
| --- | --- | --- |
| Inspection, acceptance and permanent policy | Typed schema and storage, settings window, listener endpoint | Language, theme, actions, modifier/key pair, versioned storage, explicit logon changes |
| Contracts | Native tray, composited hints, output decisions, notifications, logon registration | Settings saves guarded preferences. Listener receives a reload or stop command. Workers snapshot settings per request. |
| Source handoffs | Translation catalog, pending diagnostics, fixture design and static review | Main agent integrates, compiles, tests and runs synthetic sessions sequentially |
| Integrated binaries | Measured comparisons and evidence review | Correct defects, repeat affected checks, document limitations, commit and archive |

## Implementation and coordination

Started on clean main at `24e4fb7`. The available runtime admitted three specialists alongside the lead. One additional simultaneous spawn was refused for the thread limit. The actual work ran in overlapping waves with 12 distinct specialists. No worktrees, shared writes or temporary branches were needed.

| Specialist | Exclusive handoff |
| --- | --- |
| config32 | [Versioned settings](../../src/config.rs) and pure and storage tests |
| settings32 | [Native controls, layout and motion](../../src/bin/kirizen-settings.rs) |
| listener32 | [Hotkeys, lifecycle and reload endpoint](../../src/bin/kirizen-listener.rs) |
| overlay32 | [Rendering, geometry and action routing](../../src/overlay.rs) |
| tray32 | [Tray icon, shell event handling and menu](../../src/tray.rs) |
| workflow32 | [Action picker, output sequencing and local destinations](../../src/session.rs) |
| startup32 | [Sign-in registration](../../src/startup.rs) and pure command validation |
| feedback32 | [Success notice and sound](../../src/feedback.rs) |
| perf32 | [Independent measurement replay](../../tests/replay_product.py) and observer review |
| privacy32 | [Privacy and ownership review](phase_3_2/PRIVACY.md) |
| qa32 | [Independent source and functional evidence review](phase_3_2/REVIEW.md) |
| language32 | English and Russian wording in the [shared catalog](../../src/locale.rs) after lead extraction |

The lead owned the manifest, module wiring, worker, appearance resolution, settings application, catalog extraction, controller, all compilation, formatting, desktop work, evidence replay and final integration. Changes to specialists’ files were made after handoff. No centralized execution violation was observed or reported. Specialists supplied execution-unverified work. No agent ran independent build, verification or packaging commands.

## Operation

Use the [controls and opt-ins](../../README.md#settings-and-shortcuts). Keep these release executables together in a trusted directory. No benchmark or installation is required.

| Executable | Purpose |
| --- | --- |
| `.\target\release\kirizen.exe` | One SDR selection. Enter confirms, Ctrl+C copies, Ctrl+S saves, Escape cancels. |
| `.\target\release\kirizen-listener.exe` | Optional background shortcuts. Ctrl+Alt+F8 captures by default. Ctrl+Alt+F9 quits. |
| `.\target\release\kirizen-settings.exe` | Apply language, theme, accent, effects, capture action, folder, hints, hotkey, tray and integration choices. Close when finished. |

[ADR 0005](../adr/0005-settings-integration.md) covers the schema, recovery, reload and opt-in contracts. Three executables keep the native settings control tree independent from activation and idle. No new dependency or lockfile change. The existing MIT-compatible Windows bindings add only API features. The capture, image, PNG and clipboard libraries and experimental controls are unchanged. Direct PE inspection found no Shell, GDI, clipboard or encoder entry points in the listener. It imports Kernel32, User32, NTDLL and the C runtime. Windows may map graphics libraries on its behalf. The settings binary imports registry APIs. The listener resolves the Shell API on demand.

The shared catalog has 110 entries. The settings process follows system changes and previews colors. Ctrl+Tab changes section, Tab and Space operate native controls. The short optional navigation transition respects Windows reduced motion. Sound is an independent asynchronous [system chime](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-messagebeep). Success notifications are off by default. When enabled the worker drops its crop and releases its session guard before a one-second nonactivating notice. It suppresses the notice if Windows cannot apply capture exclusion.

## Hint correction

The old display upload overwrote the panel before drawing its text directly onto the popup DC. Sizing and placement also changed with the selection. These are credible sources of the reported flicker. No optical trace established the exact perceived cause. A small, flushed DIB now contains both lines before the single visible upload. At 96 DPI the 600 × 46 strip costs 110,400 bytes once for both screens. The existing image admission check includes it. Only a clear alternate edge can trigger a move. With hints off the compact dimensions still appear on selection.

## Integrated correctness

Functional runs used temporary portable preferences and indexed synthetic content, with unrelated compilation observed during some checks. Treat these runs as correctness evidence only. [Settings](phase_3_2/ui.jsonl) exercised migration, language switching, reopen, Ctrl+Tab, theme preview, accent, registration conflict rollback, rebind, tray activation, synthetic TaskbarCreated and stop. A separate PrintWindow inspection of the synthetic Russian General and Appearance pages at 96 DPI showed legible text and visible focus. No screen pixels were stored. The first settings preflight was [deferred](phase_3_2/settings-first.jsonl) without launching a subject.

[Shortcut sampling](phase_3_2/hints.jsonl) matched both action lines across 24 drag updates and independently decoded the automatic PNG. [Routing](phase_3_2/routing.jsonl) checked Ask cancellation and held the clipboard open without reading or clearing it to force real contention on Enter, Ctrl+C overriding Save and Copy and save. Both still saved exact RGB. That action copies first, so canceling a later picker cannot undo a transfer. See the [privacy review](phase_3_2/PRIVACY.md). No interactive publication or cloud sync test.

[Direct](phase_3_2/smoke.jsonl), [resident](phase_3_2/lifecycle.jsonl) and [failure recovery](phase_3_2/recovery.jsonl) passed 11, four and two scenarios respectively. Checks covered a single pixel at negative x, reverse seam selection, exact frozen RGB after live content changed, nudge, held input, repaint, focus loss, empty confirmation, injected loss and display change, cancellation, collision preservation, missing worker, conflicting listener, busy requests and active shutdown. A controlled worker termination was followed by a successful new request. Eight PNG decodes across these and the two earlier output probes matched independently. No real hotplug or hardware fault is implied.

First observed launches of fresh copies were sometimes slow. The Ask launch call took 8.90 s and the first lifecycle listener took 8.92 s to observer readiness including controller overhead. No loader, storage, security or application attribution is available. Preserve these outliers separately from repeated activation.

[Rapid reuse](phase_3_2/repeat.jsonl) exercised tray activation by injected callback, hints off, automatic PNG, another hotkey during the success notice and cancellation. Applying stale preferences after F9 left the listener stopped. The [second lifecycle check](phase_3_2/lifecycle-isolated.jsonl) also isolated the missing-worker directory with the portable marker. These two runs added three matching decodes. The resource cycles below added four more.

## Activation and regression analysis

Windows 11 build 26300, six-core x64 CPU with 12 logical CPUs, about 16 GiB RAM, discrete NVIDIA GPU. Both 1920 × 1080 SDR displays used 96 DPI, with x = −1920 at 74.973 Hz and x = 0 at 144.001 Hz. Release x64 MSVC, Rust 1.100.1, no timing feature. The [driver](../../tests/product.py) compared the saved SHA-256-matched 3.1 binaries with the final 3.2 release on identical synthetic cross-screen drags. Each request used a fresh worker. Cache state unknown.

QPC at 10 MHz bracketed direct process launch or injected hotkey through two sampled dim markers and a subsequent injected drag to a sampled white selection edge. These are observer upper bounds. The last read alone took a median 6.47 ms direct and 6.29 ms resident on 3.2. No adjustment for overhead. This cannot identify first usable input, scanout or physical key latency.

| Mode and version | Completed / attempted | Dim p50 ms | Response min / p50 / p95 / max ms | At most 50 / 16.7 ms |
| --- | ---: | ---: | --- | ---: |
| [Direct](phase_3_2/direct.jsonl) 3.1 | 20/20 | 100.99 | 93.98 / 114.27 / 129.25 / 167.01 | 0 / 0 |
| Direct 3.2 | 20/20 | 96.21 | 94.23 / 109.47 / 135.67 / 169.39 | 0 / 0 |
| [Resident](phase_3_2/resident.jsonl) 3.1 | 10/10 | 112.62 | 107.61 / 125.66 / 150.73 / 150.73 | 0 / 0 |
| Resident 3.2 | 10/10 | 98.96 | 101.11 / 111.83 / 189.39 / 189.39 | 0 / 0 |

No failures or timeouts in the table. Descriptive p99 equals max throughout. Median Escape to exit was 18.59 and 19.04 ms on 3.2. Historical [3.1](PHASE_3_1_REPORT.md) response medians of 130.19 and 142.60 ms came from distinct loaded observations. The new direct and resident batches averaged 61.62% and 74.32% host CPU including waits. GPU and disk queue spot checks cannot establish per-frame load.

No Kirizen compilation ran during desktop work. A separate [partial batch](phase_3_2/interrupted.jsonl) stopped after 11 successful requests on competing compilation. The scored batches deferred starts until no compiler was detected. After seven direct requests a compiler was visible, affecting six pairs. Their medians were 107.67 and 107.35 ms. In the 14 other alternating pairs 3.2 was earlier seven times, with median paired difference −1.46 ms and range −57.53 to +61.39 ms. The first 3.2 direct call spent 58.81 ms launching. Resident blocks reversed order after five trials each. There 3.2 was earlier five times in ten, median difference −4.23 ms, range −35.11 to +65.06 ms, with unequal median trial loads of 85.61% and 38.84%. Endpoint checks cannot exclude intermittent overlap.

The [replay summary](phase_3_2/summary.json) and [independent review](phase_3_2/PERFORMANCE.md) support neither a reliable speedup nor a systematic slowdown. The spread, balanced direction counts and remaining distance to both objectives do not justify more repetitions for this decision.

## Process costs

[Fresh listener samples](phase_3_2/resources.jsonl) follow 30-second settles on each side of five requests per process, including two verified PNG saves. Ten approximately 1 Hz observations span about nine seconds per interval. Counters refer to process identity including creation time. Memory columns are distinct, in KiB.

| Listener | Private WS before → after | Total WS after | Private commit after | Threads before → after | Handles before → after |
| --- | ---: | ---: | ---: | ---: | ---: |
| Minimal | 756 → 812 | 7,620 | 1,164 | 1 → 2 | 88 → 93 |
| Tray | 992 → 1,012 | 9,412 | 1,416 | 1 → 1 | 130 → 132 |

All 20 resting samples per mode met 1 MiB. The optional tray added 200 KiB after work and mapped Shell32, Shcore, Shlwapi and Windows.Storage. Initial tray registration reached 1,040 KiB. Enabling the tray in a running listener reached 1,072 KiB in the UI check and disabling it left 1,380 KiB shortly afterward. Start a fresh listener for minimal footprint. The new minimal result exceeds the historical post-work 404–588 KiB range. Configuration and a hidden message window now remain available even without a tray. The precise split is unknown. The earlier 602 idle samples and 100 cycles apply only to 3.1.

Recorded idle CPU delta was zero across each interval. Active listener handle counts held at 95 and 134 across five requests each. No progressive growth observed. The code blocks on events without periodic polling or static repaint. Coarse CPU counters and short spans cannot establish zero wakeups or long-run stability. Settings reached 1,480 KiB private WS, four threads and 164 handles at the final sample with no recorded CPU increase over two seconds.

Median active 3.2 worker private WS was 34,516,992 bytes in both modes, up 116 KiB direct versus the control, similar to the new strip size without proving attribution. Peak total WS through sampling reached 58,392,576 bytes direct and 58,318,848 resident. Median lifetime worker CPU was 78.125 ms in each. The largest sequential listener plus worker private WS sum was 35,479,552 bytes during latency trials and 35,557,376 during resource cycles. These samples can miss transients. The worker, listener and settings images were 390,656, 279,552 and 328,192 bytes respectively.

## Central gate and scope

The lead ran two compilation batches, initial integration diagnostics and the corrected final release gate. Six serialized Balanced BuildMgr requests comprised three strict Clippy invocations, two binary build attempts and one test invocation. Early diagnostics identified a missing WaitForInputIdle import, unused import, owned comparison and invalid move out of a Drop type. All were corrected. The final build waited 41.349 s in queue and 0.766 s for admission, then took 7.480 s managed. No admission timeout. See the [reproduction sequence](../TESTING.md#production-application).

- Format check, strict Clippy, frozen release build and 35 tests passed. Eight fixture-only tests were ignored. Coverage includes validation, migration, corruption and stale writes, action routing, localized pairs, startup command checks and output ownership.
- Central native verification comprised eight completed functional suites including the repeat of lifecycle, two complete comparisons and one resource series. Separate deferred and interrupted runs are preserved above. The lead replayed the logs, checked executable hashes, reviewed imports and loaded modules and found no surviving Kirizen process. The [QA review](phase_3_2/REVIEW.md) informed stale-state, stop-wait and error-handling corrections.
- Offline Cargo metadata confirmed unchanged dependency versions with permissive terms including MIT, Zlib and Unicode-3.0. No new application networking. No sign-in registration, Windows shortcut changes, forced trimming, clipboard replacement or persistent test configuration. The archive uses committed blobs only and excludes binaries, caches, personal pixels and profile files.

**Remaining checks.** No actual sign-in, Explorer restart, new clipboard publication, sync inspection, audible sound check, screen reader qualification, physical flicker measurement, mixed DPI, HDR or additional adapter testing. Owner review of hint stability remains useful. Settings changes to system preferences were simulated through app choices where possible. No supported capture scope expansion.

**Implementation choices pending review.** Separate settings executable, opt-in tray, local text preferences, six sections, provisional teal accent, UTC automatic names, one-second optional notices and a fixed emergency exit shortcut. The supplied language, action and theme values remain independent of native handles. Linux remains approved with Wayland and X11, native executable and AppImage. Future shortcut, tray, permission and clipboard ownership need desktop-specific evidence. ARM64 and Flatpak remain deferred.

**Next authorization.** Combine Phases 4–5 around a local editor consuming the owned crop, bounded undo, bilingual keyboard operation and exact export tests. Pin a Snipping Tool version, enumerate comparable offline workflows and document outstanding capability and privacy differences. Keep editor resources off the idle and activation paths. No editor or parity implementation began here.

## Commits

- `d01acd5` centralized execution and accepted owner handoff
- `42e3c57` production implementation
- `1e2009b` native tests, raw evidence, replay and reviews
- Locate the final report commit with `git log -1 --format=%h -- docs/research/PHASE_3_2_REPORT.md` at delivery.
