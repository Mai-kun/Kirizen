# Kirizen · Phase 0.1 review

16 December 2026 · Cross-platform foundation revision · Awaiting owner review

## 1. Executive summary

Kirizen targets Windows 11 and Linux on x86-64. Validate Windows first and account for Linux now. The main portability issue is whether the desktop permits a particular interaction, such as selecting across several monitors or pasting after the source process exits. Keep image and workflow logic usable even when the desktop grants only a single source.

The existing [Phase 0 report](PHASE_0_REPORT.md) remains a historical record. Inspection found a clean local `main` at `2dc8dfb` following `9f7bb4a` and `ab8f5a1`. There was no prior Phase 0.1 archive. No product, prototype or build target was introduced.

## 2. Specialist execution

Four independent Codex subagents each owned one research document in the shared checkout. The four active slots included the lead. B, A and C started concurrently. D took the next available slot after A completed. Each inspected Phase 0 material and researched the revised scope.

| Specialist | Document and finding |
| --- | --- |
| A · Windows | [Windows 11 revision](WINDOWS_11_REVISION.md) proposes a serviced floor and identifies tests still needed despite removing Windows 10. |
| B · Linux | [Linux platform](LINUX_PLATFORM.md) compares portal and X11 paths, desktop declarations, clipboard lifetime and both distribution formats. |
| C · UI | [Cross-platform UI](CROSS_PLATFORM_UI.md) separates capture, windowing, widgets, text, drawing and processing. It narrows early experiments to two Windows controls. |
| D · Architecture | [Cross-platform architecture](CROSS_PLATFORM_ARCHITECTURE.md) separates request ownership from desktop services and defines comparable lifecycle and resource observations. |

The lead reviewed all four outputs before applying shared edits. The integrated plan separates desktop overlay coverage from image editing, requires clipboard handoff evidence before claiming persistence and retains all user-visible authorization waits.

## 3. Approved changes

- [MIT](../../LICENSE) now reads `Copyright (c) 2026 Mai-kun`. The license body is unchanged.
- [PL-01 through PL-04](../REQUIREMENTS.md) require Windows 11 portable executable and installer, and Linux AppImage and native executable for both Wayland and X11. Aim for broad mainstream distribution and desktop coverage with maximum practical parity. Disclose capability limits.
- Both platforms start on x86-64. ARM64 and Flatpak are deferred. Preserve ordinary unprivileged use, both modes where supported, optional local history, English and Russian, accessible design and independent motion and sound settings.
- All core functionality remains offline. Optional updates are the only application networking exception. Checks can be disabled independently. Require authenticity, integrity and explicit install approval on each platform.

## 4. Superseded scope

[ADR 0002](../adr/0002-platform-strategy.md) supersedes only the platform portion of [0001](../adr/0001-product-boundaries.md). Windows 10 and its 19045 proposal and testing obligations are retired. Linux moved out of FUT-02 into the approved platform baseline. Its implementation follows Windows validation. Earlier version references remain as API history or historical evidence. The [roadmap](../ROADMAP.md) places Linux implementation, parity and stabilization in Phases 9–11. The owner can revisit timing.

## 5. Windows 11 recommendation

**Proposed, pending owner approval — Windows 11 25H2 x86-64 build 26200.** Test alongside 26H2 build 26300. Microsoft's [release table](https://learn.microsoft.com/en-us/windows/release-health/windows11-release-information) shows Home and Pro servicing for 25H2 through 12 October 2027. Earlier 24H2 remains relevant to managed Enterprise, Education and LTSC deployments. Including it adds a test branch. Newer numerical builds alone do not prove compatibility. Recheck servicing, editions and actual hardware before release.

Retain WGC, DXGI and visible SDR GDI comparisons. Test missing graphics capabilities, blocked sources, DPI changes, color, multiple adapters and recovery. No shortcut takeover or backend is guaranteed.

## 6. Linux capability summary

The [full matrix](LINUX_PLATFORM.md) grades available mechanisms. No distribution or desktop has passed product validation.

| Task | Wayland | Native X11 |
| --- | --- | --- |
| Desktop or window capture | Authorized sources and compositor policy determine selection, placement and cursor options. | Evaluate readable drawables, optional extensions and occlusion independently. |
| Activation | Portal bindings require a live session. A desktop command may launch Mode B. | Passive grabs can conflict. Direct launch remains distinct. |
| Copy then exit | Confirm independent retention or disclose the limitation. | Test clipboard manager takeover and the missing-manager case. |
| Display and media | Verify stream geometry, scaling and actual source grants. | Verify transforms, visual format and cursor. |

Both need HDR, audio, tray and accessibility tests. Reviewed KDE and GNOME backend revisions declare Screenshot, ScreenCast and GlobalShortcuts. XApp, COSMIC and wlr examples cover subsets. Identify the selected backend per interface, including on Xfce and Cinnamon. Declarations alone cannot establish runtime behavior.

## 7. Architecture and distribution

[Architecture](../ARCHITECTURE.md) keeps checked image operations, editor state, localization, output actions and history policy eligible for reuse. Keep authorization, native buffers, focus, shortcuts, clipboard ownership, audio, recording and installation tied to the platform. Refusal ends the request. Missing mapping may justify a disclosed in-window crop of an authorized image. Mode B never leaves a Kirizen clipboard helper.

[Security](../SECURITY.md) addresses portal file retention, user-private locations, IPC, external clipboard managers and per-format trust. Verify the whole AppImage or native executable independently before installing. Audit bundled and host library requirements, including glibc and runtime mounting, separately from application startup. No common installation mechanism is mandated.

## 8. UI and rendering

Keep the Windows CPU bitmap and D3D11 flip paths as controls. Evaluate a shared editor or settings panel only if integration cost warrants it. Slint needs renderer, Cyrillic and licensing checks. egui needs accessibility, feature and dependency review. winit and wgpu address separate windowing and drawing needs. [Design](../DESIGN.md) preserves the minimalist direction without deciding branding, typography or layouts.

## 9. Performance methodology

The [contract](../PERFORMANCE.md) retains cold activation ≤ 50 ms, stretch ≤ 16.7 ms, Windows listener ≤ 1 MiB Private Working Set, approximately zero idle CPU, zero unnecessary periodic wakeups and zero Mode B survivors. No continuous idle capture, static rendering or input-blocking effects.

Time from request through a correct, visible, interactive frame, including mandatory dialogs. Report prompt dwell, initialization, first pixels, presentation and input separately. Linux RSS, PSS and private resident or USS estimates have distinct meanings. Report all owned processes, separate service deltas and GPU use with uncertainty. No Windows counter is inferred from Linux RSS. No results or weaker acceptance criteria are claimed.

## 10. Revised Phase 1 plan

The [matrix](../TESTING.md) remains Windows-first. Eliminate incorrect or unsuitable candidates before larger trials.

| Experiment | Question |
| --- | --- |
| P1-A · startup | How much of the cold budget remains after process initialization? |
| P1-B · listener | Does a blocking listener meet the idle and hotkey requirements? |
| P1-C · capture | Which paths produce correct, authorized pixels for each source at acceptable cost? |
| P1-D · overlay | Which small implementation shows correct pixels and accepts immediate input? |
| P1-E · activation | Where does a real capture pair spend the full trigger-to-selection interval? |
| P1-F · modes | Does the listener recover its idle state and does every on-demand process exit? |

Propose ten paired external observations against Windows Snipping Tool alongside E/F where feasible. Match the task and observable endpoints, report timing bounds, and keep internal Kirizen timestamps separate. No reference tail claims from this pilot. Record Linux implications at each decision. No Linux experiment is required or authorized.

## 11. Decision backlog

[The 18 Proposed items](../adr/README.md) retain the original 16 open choices with revised evidence and add the Linux distribution baseline and desktop integration. The platform direction is accepted. Framework, renderer, capture API, process and executable topology, image format, update mechanics and other implementation choices remain unresolved.

## 12. Verification

| Check | Result |
| --- | --- |
| Scope and history | Confirmed the three Phase 0 commits, reviewed status and diffs and preserved the original report with a historical notice. Only documentation, licensing and repository guidance changed. |
| Policy and decisions | Compared the MIT body, unchanged requirement rows, performance targets and BuildMgr instructions with Phase 0. Confirmed Windows 11 scope, both Linux session types and formats, deferred ARM64 and Flatpak, update-only networking and the ADR supersession. |
| Research and plans | Reviewed four independent outputs, the six revised experiments, the reference comparison and the 18 open choices. Checked primary sources including Windows lifecycle data, portal contracts, tagged backend declarations, Linux memory counters and toolkit dependencies. |
| Document integrity | Checked all 27 expected text files and 181 relative links, heading and table structure, whitespace and common credential patterns. Screened 195 distinct external URLs through the research tool and replaced two inaccessible links with retrievable primary sources. Link retrieval does not establish runtime compatibility. |

The cumulative review archive path is `../kirizen-phase-0-1-review.zip`. Its allowlist includes the root policy, overview, license, repository text settings, engineering documentation, ADRs, both reports and all eight research studies. The previous ZIP remains separate. Final archive checks use entry names, CRCs and byte comparisons with the committed files.

## 13. Local commits

| Revision | Scope |
| --- | --- |
| `1ff20bcf70b3cd328508b1b8472f4f33dcfecbf2` | Four specialist studies and scope notes on the Phase 0 research |
| `a2f3e4679d76fcb65ce40e88990b016b7b003e9c` | License, approved strategy, shared documentation, ADRs and historical report notice |

The report is committed separately. Its own hash depends on the report contents. Retrieve it with `git log --diff-filter=A --format=%H -- docs/research/PHASE_0_1_REPORT.md`.

## 14. Limitations

This was a documentation review. The previous workstation inventory identifies a 26H2 host. It cannot validate 25H2, mixed-DPI or HDR behavior. Read-only inspection found a WSL 2 registration and only the Windows x86-64 target on the active Rust toolchain. No Linux environment was started, installed or qualified. No application measurements, competitor benchmarks or software installations were performed. Portal documentation, toolkit versions and servicing dates must be rechecked at implementation time.

## 15. Lead proposals without owner direction

The proposed 25H2 floor, desktop samples, ten-pair pilot, conditional toolkit panel and in-window selection fallback are recommendations for review. They do not define new acceptance thresholds or guarantee parity. Linux memory accounting has no newly assigned numeric limit.

## 16. Owner decisions

1. Approve 25H2 build 26200 as the minimum Windows 11 release, or require evaluation of managed 24H2 deployments before setting the floor?
2. Authorize the Windows-only Phase 1 experiments under the revised plan?

Phase 0.1 stops here. Any early Linux feasibility study needs its own justification and separate approval.
