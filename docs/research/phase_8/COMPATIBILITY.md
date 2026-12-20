# Phase 8 · Windows compatibility

**Private Windows 11 x64 candidate.** The lead reported Windows 11 Pro 26H2 build 26300.10251 on the development machine. That is one inventory observation. The minimum build, supported editions and servicing policy remain open under [PL-01 and PL-03](../../REQUIREMENTS.md). This review is **execution-unverified**. It traces source and earlier evidence. The [candidate report](../PHASE_8_REPORT.md) records new results and the [matrix](MATRIX.md) identifies individual workflows.

## What the installer can admit

The [MSI source](../../../packaging/installer.ps1) reads CurrentBuildNumber through AppSearch. Its initial installation conditions check Msix64, client product type, build ≥ 22000 and per-user scope. This admits builds earlier than the [proposed 25H2 floor](../WINDOWS_11_REVISION.md). The portable ZIP has no MSI gate. Neither path tests actual display metadata, installed runtime DLLs, OCR engines or available encoders at installation.

| Windows 11 x64 target | Qualification still needed |
| --- | --- |
| 25H2 · 26200 | Retain as the provisional minimum from the prior platform study. Exercise both packages on a clean, patched standard account before choosing it. |
| 26H2 · 26300 | Repeat the same checks on the target channel. Keep the development host's Pro results separate from Home, Enterprise and Education. |
| Other releases and editions | Treat managed 24H2 and LTSC as separate decisions. A larger build number alone cannot qualify the 26H1 branch. Include media-restricted configurations such as N in any edition claim that covers them. |

Confirm servicing at release review for each proposed edition and record the full revision, architecture, channel, account type, policy restrictions, graphics driver, display configuration and component prerequisites. Reconcile the approved scope with installer conditions and portable instructions. Windows 10 and ARM64 are outside this candidate.

## Launch and feature dependencies

The [Phase 7 import inventory](../phase_7/imports.jsonl) is a baseline. Inspect the final package binaries independently. Direct imports can prevent startup before an application error dialog is possible. They also leave dynamically loaded modules and runtime capability checks unaccounted for.

| Boundary | Evidence and consequence |
| --- | --- |
| All four programs | All four previous binaries imported VCRUNTIME140.dll and Windows CRT API sets. The [ZIP and MSI payloads](../../../packaging/candidate.py) assume host prerequisites. Test offline on a clean image without development tools and identify missing runtime components. |
| Capture, Settings and recorder | The [worker](../../../src/main.rs) and [Settings](../../../src/bin/kirizen-settings.rs) request per-monitor V2 thread awareness. The [recorder](../../../src/bin/kirizen-recorder.rs) requests it process-wide. Failure can prevent the corresponding UI from opening. W uses DWM frame attributes. No production path requires Windows Graphics Capture (WGC). |
| Recorder | Only the earlier recorder directly imported D3D11, DXGI, mfplat and mfreadwrite. If those imports remain, missing Media Foundation DLLs can prevent even the GIF console opening. With the DLLs present, test Desktop Duplication, H.264, optional AAC and each selected WASAPI endpoint separately. A registered transform or an enumerated device proves little about decoded output. |
| OCR | [ADR 0007](../../adr/0007-offline-tools.md) records the documented desktop package identity requirement for Windows.Media.Ocr and prior unpackaged success. Neither the ZIP nor this conventional MSI supplies that identity. Repeat recognition of known English and Russian fixtures in each distribution and check unavailable engines and missing languages offline. A successful host trial leaves the support contract unresolved. |

## Display and color limits

[Discovery](../../../src/windows.rs) validates **every active path**. It requires a single adapter, unique source and target IDs, unrotated 32 bpp outputs matching monitor rectangles, and complete rectangular coverage without overlap. Caps include 32 paths, 96 modes and 32,767 pixels per desktop axis. Image, overlay and [recording](../../adr/0008-recorder.md) budgets apply separately.

The mandatory DisplayConfigGetDeviceInfo request uses a 36-byte advanced color v2 packet, type 15, from [SDK 10.0.26100.0](../PHASE_2_1_REPORT.md). That header version does not establish a working OS floor. The code accepts explicit SDR mode with advanced color inactive. It rejects active WCG or HDR, inconsistent flags, unknown modes and failed queries. Access denied is distinct internally. There is no older-query fallback, HDR conversion or color fidelity claim for automatically managed displays. One ineligible output can block a screenshot and even [recorder startup](../../../src/record/ui.rs) when the intended rectangle lies entirely on another SDR screen. Opening a local PNG bypasses desktop acquisition.

Still capture compares topology around the GDI blit. The [recording engine](../../../src/record/engine.rs) periodically rechecks discovery during acquisition. [Desktop Duplication](../../../src/record/desktop.rs) checks texture format and dimensions and treats protected-content notification as denial. These checks cannot exclude brief transitions or synchronize outputs. GDI pixels alone cannot diagnose a protected surface.

The prior [capture-core checks](../PHASE_2_1_REPORT.md) covered simulated color states and real SDR pixels. Physical HDR, mixed SDR/HDR, WCG, automatic color management, rotation, adapter changes, docking, remote sessions, lock and access loss remain separate cases. Use controlled synthetic sources. Verify refusal or invalidation, no stale publication, cleanup and fresh recovery after eligibility returns. Never widen a denial or disable OS protections.

## Visible bounds and isolated windows

**W suggests a visible desktop rectangle.** The [window search](../../../src/modes.rs) skips minimized, hidden and cloaked candidates and clips current frame bounds to the frozen desktop. A target can move after freeze. Occluders remain in the crop, as observed in the [earlier modes fixture](../phase_4_5/modes.jsonl). Scrolling and recording also use visible pixels. No isolated or minimized-window capture is offered.

The [Phase 1.2 experiment](../PHASE_1_2_REPORT.md) and [failure ledger](../../../experiments/graphics/evidence/REVIEW.md) support keeping isolation experimental.

| Earlier direct WGC observation | Interpretation |
| --- | --- |
| The 800 × 600 fixture excluded an unrelated occluder and, by default, an owned popup. Explicit secondary-window inclusion captured the intersecting 80 × 120 pixels. | Correct for the tested content and popup policy. Other window types, minimized targets and restrictions remain open. |
| An initial resize rejected 736 × 536 content in an 800 × 600 backing allocation. Eight corrected resizes passed. | Validate content size, backing extent and pitch separately. Exercise growth, rapid resize and stale queued frames too. |
| Zero of nine Closed notifications arrived within two seconds. Eight later trials confirmed destruction through the controller and IsWindow after timeout. | A known fixture's destruction is a separate observation. A handle may be reused. The notification deadline was missed in every trial. |
| One monitor trial and four dual-output attempts ended with access violation 0xC0000005. Six later pairs succeeded after lifetime changes. | Cause unresolved. These failures involved monitor capture. The shared session and device lifetime still need stress coverage before reuse. |

The [prototype](../../../experiments/graphics/src/capture/wgc.rs) checks session support, targets the supplied HWND directly, uses bounded callback signals, copies pixels before closing frames and attempts handler removal and resource closure on errors. It waits for Closed only in the scripted close case, **after** acquiring pixels. That case can return the pre-close bytes for the test oracle. Its two-second receive timeout cannot bound blocking native calls.

Before any promotion, supervise repeated setup and teardown across drivers. Destroy, resize, minimize or replace the controlled target before the first frame and during readback. Test cancellation, exclusion, denial, device loss and late callbacks. Require bounded termination, no stale or replacement-window output, stable resources and independent pixel checks. Preserve indicators and never redirect an isolated request to desktop capture.

## Standard accounts and portable storage

Use a genuine standard account in a disposable environment. Keep elevated and filtered administrator results separate. The [portable fixture](../../../tests/portable8.py) records token facts and targets a writable Unicode directory, fixed dual-SDR geometry and 96 DPI. Its checks cover payload bytes, selected startup behavior and cleanup. They cannot establish installation, persistent settings changes, read-only media or a clean machine's dependencies.

- Keep all four executables together in a trusted local directory. With a regular kirizen.portable marker, [preferences](../../../src/config.rs) and optional history live beside the programs. Without it, preferences use `%LOCALAPPDATA%\Kirizen\settings.ini`. A read-only marked directory can prevent locks, staged writes and history creation. Check failure reporting and absence of unexpected profile writes.
- Move a closed disposable copy, reopen both languages, verify adjacent preferences and history and inspect configured absolute destinations. Check collisions, missing siblings, concurrent launches and cleanup. Protect original history even after redaction. Avoid moving a copy with active sign-in registration.
- Test per-user installation, shortcuts, upgrade, downgrade refusal, repair, interrupted rollback and removal in isolation. Inspect installed bytes, surviving user data and unrelated files. Keep persistent registration off on the development machine. Verify offline operation and attempted connections separately.

## Accessibility and scaling

[Phase 7](../PHASE_7_REPORT.md) recorded native bilingual client renders, focus changes, dropdown input and editor resizing at 96 DPI. Synthetic edge checks at 100%, 125%, 150% and 200% exercise artwork. Physical layout evidence stops at 100%.

- The [overlay](../../../src/overlay.rs) scales one hint bitmap from one window DPI and stamps it on each output. The [history browser](../../../src/browser.rs) starts from system DPI. Check both on unequal scales and small logical desktops. Move Settings, editor, OCR, history and recorder between displays. Check clipping, font changes, focus, pointer alignment, Fit and actual-size zoom. Verify stable one-pixel selections across a negative-origin seam and cancellation on a display or DPI change during selection.
- Inspect the UI Automation tree and Narrator output in English and Russian. Check names, roles, active tools, disabled controls, reading order, selection dimensions, recording state, errors and focus restoration. Owner-drawn buttons, the canvas and overlay need explicit observation. A visible focus ring alone leaves spoken state unknown.
- Complete keyboard-only workflows with both layouts, large text, light, dark and system themes, contrast themes and reduced motion. Check the [theme policy](../../../src/theme.rs) with motion and sound independently disabled. Verify that focus remains visible over arbitrary synthetic imagery and that state changes remain understandable without color or sound.
