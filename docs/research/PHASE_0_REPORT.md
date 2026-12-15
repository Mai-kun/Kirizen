# Kirizen · Phase 0 review

16 December 2026 · Local Windows workstation · Foundation only

> **Historical snapshot.** The [Phase 0.1 report](PHASE_0_1_REPORT.md) supersedes the platform scope, fixture recommendations, pending copyright question and earlier verification counts for the current tree. The following records Phase 0 as delivered. Its archive and commit references refer to that earlier review.

## 1. Executive summary

The repository is ready for owner review. The highest-value next question is how much of a 50 ms cold activation budget remains when the first correct image is actually usable. Measure startup, capture and presentation separately, then together. The second question is whether a minimal listener stays within 1 MiB after a real session. Neither result is known. No production technology was selected.

## 2. Specialist execution

Four Codex specialists independently researched and wrote one file each. The session allowed four active agents including the lead. A, B and D started together. C began after B finished. They shared the checkout with exclusive file ownership. No extra worktrees were necessary.

| Agent | Result integrated into the plan |
| --- | --- |
| A · [Windows](WINDOWS_PLATFORM.md) | Build proposal, shortcut constraints, per-source capture comparison, color, topology, failure and Linux considerations |
| B · [Performance](PERFORMANCE_RESEARCH.md) | Runtime baseline, process and image alternatives, memory accounting and presentation evidence |
| C · [UI](UI_RENDERING.md) | Two comparable overlay paths and a conditional toolkit study with distribution and accessibility checks |
| D · [Product](PRODUCT_AND_QUALITY.md) | Versioned parity, offline workflow exclusions, privacy, local engines and release tests |

The lead reviewed all four files, spot-checked key API and licensing claims, aligned experiment dependencies and reconciled parity with the later multimedia phases. The research files link primary evidence and distinguish proposals from observations.

## 3. Repository state

The supplied Kirizen directory was empty and outside Git. A local repository was initialized on `main`. No prior history or user files required migration. There is no remote or push. No Rust workspace, crates, application code, prototype, build artifacts or downloaded dependencies were added.

## 4. File inventory

All 21 project files are new. No pre-existing files were modified.

- Root — [agent policy](../../AGENTS.md), [overview](../../README.md), [MIT license](../../LICENSE), [ignore rules](../../.gitignore) and [editor settings](../../.editorconfig).
- Engineering — [requirements](../REQUIREMENTS.md), [architecture](../ARCHITECTURE.md), [design](../DESIGN.md), [performance](../PERFORMANCE.md), [roadmap](../ROADMAP.md), [testing](../TESTING.md), [security](../SECURITY.md) and [contributing](../CONTRIBUTING.md).
- Decisions — [index and unresolved backlog](../adr/README.md), [template](../adr/TEMPLATE.md) and [accepted owner boundaries](../adr/0001-product-boundaries.md).
- Research — the four specialist documents in section 2 and this report.

## 5. Development environment

Read-only observations on this workstation. Versions come from local commands, CIM, registry reads, Windows display queries and installed tool locations. These are inventory data only.

| Item | Observed |
| --- | --- |
| OS | Windows 11 Pro x64, DisplayVersion 26H2, build 10.0.26300.9974. Local version strings do not establish release channel or other-build support. |
| CPU and memory | six-core x64 CPU, 6 cores, 12 logical processors. 16 GiB installed RAM. 4,096-byte system pages. |
| Storage | Project volume maps to a SATA HDD. Specify executable and asset storage for cold tests. |
| GPU | discrete NVIDIA GPU. One video controller reported. |
| Primary | 1920 × 1080 at (0, 0), 144.001 Hz, 96 effective DPI (100%), landscape, SDR, HDR inactive |
| Left display | 1920 × 1080 at (−1920, 0), 74.973 Hz, 96 effective DPI (100%), landscape, SDR, HDR inactive |
| Rust | rustc 1.100.1 (20ddd0171), LLVM 23.1.5, Cargo 1.100.1 (3acc79c0c). Active default `1.100.1-x86_64-pc-windows-msvc` targets `x86_64-pc-windows-msvc`. Also installed `stable-x86_64-pc-windows-msvc` reports the same rustc version with that target plus `x86_64-linux-android`. |
| Native tools | Visual Studio Build Tools 2022, MSVC folder 14.44.35207, x64 cl 19.44.35230.0, link and dumpbin present. Windows SDK 10.0.26100.0 headers, libraries and SignTool found. No compile or link test. |
| Repository and build tools | Git 2.56.1.windows.2. BuildMgr responded in Balanced mode with no active managed build and empty queue at inspection. |
| Reference app | Microsoft.ScreenSketch package 11.2609.15.0 installed. No workflow run. |
| Profiling | WPR 10.0.26100.9818, PerfMon, typeperf, logman and tracerpt found. WPA, xperf, PresentMon, PIX and VMMap availability unconfirmed. |
| Debugging | Visual Studio remote debugger components x64/x86 and Rust debugger launchers found. No local Visual Studio IDE, WinDbg, CDB, GDB or LLDB backend identified in checked locations. Debug sessions untested. |

Display data used EnumDisplayMonitors, effective DPI in a per-monitor-aware inventory process, active QueryDisplayConfig paths and DisplayConfigGetDeviceInfo advanced color mode as defined in the installed SDK. Refresh values are configured rates. No measured scanout or color fidelity is implied. Tool discovery used PATH, registered packages and standard install locations. A missing result cannot rule out a custom installation.

**Preparation for a later authorized phase.** Confirm WPR trace privileges and an analysis path. If unavailable, select Windows Performance Toolkit in the [Windows ADK](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/) for WPA. Obtain [WinDbg](https://learn.microsoft.com/en-us/windows-hardware/drivers/debugger/) for native debugging if needed. Consider a pinned [PresentMon](https://github.com/GameTechDev/PresentMon) for display correlation and [VMMap](https://learn.microsoft.com/en-us/sysinternals/downloads/vmmap) for private-page attribution. Arrange a Windows 10 fixture and additional display configurations. No installations, registry writes or persistent settings changes were performed.

## 6. Confirmed requirements

[The baseline](../REQUIREMENTS.md) governs. Kirizen is a free MIT native desktop project for Windows 10 and 11 x86-64 first. Both a portable executable and installer must support ordinary unprivileged use. Capture, editing, local output, configurable actions, optional history, accessible English/Russian interactions and both operating modes are required. OCR and recording remain local future work. Linux and ARM64 are deferred.

Core operation must survive complete network denial. Optional updates are the only application network exception. Checks must be independently disableable, with authenticity and integrity verification and explicit confirmation before installation. No upload, cloud processing, account, telemetry or remote configuration path is approved.

## 7. Findings that affect scope

- [Registration rules](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey) reserve Windows-key shortcuts. A foreground Print Screen override does not promise global delivery. Investigate shell launch for non-resident use. Do not promise Win+Shift+S replacement.
- [Windows research](WINDOWS_PLATFORM.md) proposes testing Windows 10 22H2 build 19045 first. It covers direct WGC targeting and cursor control. Earlier builds and servicing exceptions require explicit review. No minimum has been adopted.
- [Product research](PRODUCT_AND_QUALITY.md) identifies Windows OCR package identity as a portable distribution constraint. Clipboard history controls cannot protect against other readers. A redacted artifact must exclude source data in every representation.
- [UI research](UI_RENDERING.md) identifies toolkit licensing and optional network inspection as review items. Require local assets, accessible custom controls and an audited feature graph.
- Use Phase 5 for a versioned offline still-image comparison. Carry gaps forward through OCR and recording before declaring full agreed parity. Exclude online features irrespective of competitor support.

## 8. Architecture candidates

| Choice | Potential gain | What could defeat it |
| --- | --- | --- |
| Lazy sessions in one process | Avoid worker startup and dispatch | Driver or heap retention after cleanup |
| Fresh worker from one image or dedicated listener image | Bounded session lifetime or smaller import graph | Launch latency, overlapping memory, packaging and IPC risk |
| GDI, Desktop Duplication or WGC | Simple SDR baseline, GPU-local output access or targeted window capture respectively | Readback, adapter boundaries, first-frame wait, occlusion, consent and color accuracy |
| Opaque DIB overlay or D3D11 flip with Direct2D/DirectWrite | Low setup complexity or fewer transfers during interaction | CPU copies or driver startup, presentation delays and accessibility work |

Investigate composition only for demonstrated layer needs and a toolkit only against a concrete control workload. Evaluate CPU and GPU work together with transfers.

## 9. Feasibility on this machine

- **Cold ≤ 50 ms, stretch ≤ 16.7 ms.** Unverified and sensitive to HDD reads, loader work, GPU initialization and output timing. Configured refresh periods are approximately 6.94 and 13.34 ms. One full interval on the slower display would leave about 3.36 ms of the stretch budget if sequential. This is arithmetic, not a latency bound. Scheduling may overlap or miss refreshes.
- **Listener ≤ 1 MiB Private Working Set.** Equivalent to 256 private resident pages here. Measure `std` first, including registration and residue after repeated sessions. Profile imports and heap retention before considering runtime reduction. Shared pages, private commit and GPU use still need disclosure.
- **Idle and exit.** Blocking event delivery and scoped teardown make approximately zero CPU, zero unnecessary periodic wakeups and zero Mode B survivors plausible. Verify idle acquisition, redraw, effects, CPU, wakeups and the full process set externally.
- **Peak memory.** One tightly packed dual-display BGRA8 snapshot here is 15.82 MiB (3840 × 1080 × 4 bytes). This excludes padding and copies. It illustrates the cost of retaining surfaces in an accelerated mode. No Mode C work is approved.

No timing, memory, CPU or GPU benchmark was run. No threshold was relaxed. [The measurement contract](../PERFORMANCE.md) governs reporting.

## 10. Decisions still open

The [backlog](../adr/README.md) tracks capture, UI, rendering, process topology, executable topology, IPC, image representation, color management, configuration, localization, minimum Windows build, installer, updater, OCR, recording and audio. Only the owner-approved boundaries are accepted.

## 11. Proposed next experiments

| ID | Measure | Decision enabled |
| --- | --- | --- |
| P1-A | Fresh release process, loader, main entry and exit | Establish baseline and available latency budget |
| P1-B | Blocking hotkey listener, conflicts, idle and retained pages | Identify justified runtime or isolation comparisons |
| P1-C | Equivalent source pixels, first valid frame and transfers | Shortlist by source and correctness |
| P1-D | First correct and usable overlay, input, pacing and resources | Shortlist rendering paths |
| P1-E | Real activation through visible interaction and cleanup | Locate dominant costs on a minimal integrated path |
| P1-F | Required modes, lifecycle and aggregate resources | Assess process and image choices and whether further research is warranted |

The [full matrix](../TESTING.md) defines prerequisites, scope, controls, outputs and gates. Start only after owner authorization.

## 12. Verification

| Check | Result |
| --- | --- |
| Structure and internal references | All 21 expected files present, including 18 Markdown documents. All 103 relative links resolve. Tables and whitespace passed checks. External references were reviewed selectively. |
| Scope and consistency | Reviewed the approved requirements against the lifecycle, offline policy, update exception, performance objectives, roadmap and research. One accepted foundational ADR, 16 open technical decisions and six planned experiments. No application or prototype files. |
| License | The body matches the [standard MIT text](https://opensource.org/license/mit) after whitespace and quotation normalization. Holder remains explicitly pending. |
| Repository hygiene | Reviewed status and staged changes. Git whitespace check passed. A file allowlist, manual review and pattern scan found no credentials, unrelated files, sensitive machine identifiers or legacy product references. No implementation tests were applicable. |

Review archive path — `../kirizen-phase-0-review.zip`. Only the 21 listed text files belong in the archive. Verify its CRCs and file contents against the recorded revision. The ZIP comment identifies the final report commit without including Git metadata files.

## 13. Local commits

| Commit | Scope |
| --- | --- |
| `ab8f5a12fa2d8a3f2eefdf624f374d5d19d642d0` | Product and engineering boundaries, repository policy and licensing |
| `9f7bb4a26ea2f8e5caa3fbf1056000d2746d400c` | Specialist research, roadmap and experiments |

The report commit follows these two. Its hash depends on the report contents and is recorded in the archive comment. In the repository retrieve the original report revision using `git log --diff-filter=A --format=%H -- docs/research/PHASE_0_REPORT.md`.

## 14. Limitations

There is no runnable product. The installed host cannot establish Windows 10 compatibility, mixed-DPI or HDR fidelity, multi-adapter recovery, remote-session behavior or true cold-cache performance. Additional fixtures and trace analysis are needed. Primary sources were available online. Rolling documentation and toolkit terms require rechecking against exact releases. The copyright holder is unresolved.

## 15. Lead choices pending review

Used `main` and a shared checkout with disjoint specialist files. Used the current year with a conspicuous MIT holder placeholder. Proposed a 19045 starting fixture, a staged parity comparison, privacy defaults, experiment order, sample sizes and a review archive beside the repository. These choices do not commit the product to a support floor, technology, final UX or performance pass percentile.

## 16. Owner decisions

1. What exact copyright holder should replace the placeholder in LICENSE?
2. Is Phase 1 authorized under the proposed experiment matrix?

Before adopting a support floor or claiming parity, confirm required Windows 10 editions including any LTSC need, the versioned offline comparison scope and which hardware and percentile should govern formal performance acceptance. No framework selection is requested now.
