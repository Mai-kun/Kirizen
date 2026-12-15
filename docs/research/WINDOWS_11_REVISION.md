# Windows 11 support and capture changes

Phase 0.1 · 2026-12-16 · Documentation review only

[PL-01](../REQUIREMENTS.md) limits the first release to Windows 11 x86-64, with a portable executable and an installer. ARM64 remains deferred. This revision replaces the Windows 10 floor proposal in the [Phase 0 platform study](WINDOWS_PLATFORM.md). Its capture algorithms and failure cases remain useful.

## Proposed minimum pending owner approval

Start with **Windows 11 25H2 x86-64, build 26200**, and test 26H2 alongside it. This is the oldest general release still serviced across Home, Pro, Enterprise and Education on the review date. The choice limits test cost while retaining a previous release. Capture API availability alone would allow an earlier floor.

Microsoft's [release and servicing table](https://learn.microsoft.com/en-us/windows/release-health/windows11-release-information) gives these dates for the General Availability Channel. Recheck them before release and record the full build revision, edition and channel for each result.

| Candidate | Home and Pro | Enterprise and Education | Tradeoff |
| --- | --- | --- | --- |
| 24H2 · 26100 | Servicing ended | Through 2027-10-12 | Lowering the floor would reach more managed machines. Enterprise LTSC 2024 also uses 26100 and has a separate lifecycle through 2029-10-09. Both need explicit coverage decisions. |
| 25H2 · 26200 | Through 2027-10-12 | Through 2028-10-10 | Proposed floor. Revisit if release slips beyond Home and Pro servicing. |
| 26H2 · 26300 | Through 2028-10-10 | Through 2029-10-09 | A single release would reduce fixtures but exclude serviced 25H2 devices without a demonstrated API need. |

Microsoft targets 26H1 (28000) at specific new devices. A numerical build comparison alone would include that branch. Qualify releases by architecture and tested configuration. The [local inventory](PHASE_0_REPORT.md) records 26H2 Pro 26300.9974, two SDR outputs at 100% and one GPU. It cannot establish 25H2 compatibility.

## Work removed with Windows 10

Retire 19045 and LTSC 19044 fixtures, servicing exceptions and Windows 10 release checks for both distributions. Drop comparisons of Windows 10 shell defaults and compatibility branches solely for missing Windows 11 capture properties. Keep standard-user offline launch, import checks and permission tests for **both** distributions on the proposed floor and 26H2. An installer alone establishes no package identity.

## Windows 11 checks that remain

Apply the [experiment matrix](../TESTING.md) and [performance contract](../PERFORMANCE.md). The following are proposed checks. No backend has passed them.

### Activation · P1-B and P1-F

Use [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey) for an ordinary configurable chord in Mode A. Test collision, rebind, background delivery, repeat suppression and release. Avoid F12 and Windows-key chords. Windows assigns [Win+Shift+S and Win+Shift+R](https://support.microsoft.com/en-us/windows/apps/use-snipping-tool-to-capture-screenshots) to snipping. The [ms-screenclip 1.2 protocol](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-snipping-tool) invokes Snipping Tool and gives Kirizen no documented shortcut takeover.

Test Print Screen with both observed [keyboard settings](https://support.microsoft.com/en-gb/accessibility/windows/keyboard-shortcuts-in-windows?nochrome=true) and another application focused. Windows permits some foreground overrides. Explain conflicts and offer a different binding without changing system settings. In Mode B verify direct and shell launch separately. An exited process cannot own a hotkey.

### Source selection · P1-C

- **Windows Graphics Capture (WGC).** Direct [window](https://learn.microsoft.com/en-us/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createforwindow) and [monitor](https://learn.microsoft.com/en-us/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createformonitor) targeting predate Windows 11. Check [session support and cursor handling](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession), picker cancellation, occlusion, resize and target closure. Build 26100 introduced [IncludeSecondaryWindows](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.includesecondarywindows?view=winrt-26100). Test an intersecting popup extending beyond its parent. Qualifying secondary windows can be clipped to the main bounds. Preserve capture indicators. [Border suppression](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.isborderrequired) still requires a package capability and user consent.
- **DXGI 1.2 Desktop Duplication.** [DuplicateOutput](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutput1-duplicateoutput) requires a device on each driving adapter and provides no synchronized desktop snapshot. Match outputs to adapters, correct rotation, verify the pointer appears at most once and report timestamp skew across mixed refresh rates. A visible desktop crop can include occluders.
- **GDI fallback candidate.** Compare [BitBlt](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-bitblt) on the same visible SDR source. It performs no color management. Retain only for a measured availability or cost advantage with equivalent pixels and protection behavior. Exclude isolated window and HDR substitution.

### Selection, color and recovery · P1-C through P1-E

Test [Per-Monitor V2](https://learn.microsoft.com/en-us/windows/win32/hidpi/high-dpi-desktop-application-development-on-windows) at 100% and 150% across a negative-origin seam. Move controls between displays and verify one-pixel selections in physical coordinates. Freeze before showing the overlay. Measure readiness on the last required output.

Include ordinary SDR, [automatically color-managed SDR](https://learn.microsoft.com/en-us/windows/win32/direct3darticles/high-dynamic-range) available on qualifying displays since 22H2, and mixed HDR/SDR. Compare [WGC FP16 throughout](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture) with negotiated [DXGI 1.5 DuplicateOutput1](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_5/nf-dxgi1_5-idxgioutput5-duplicateoutput1) formats. Check reference white, highlights and tone-mapped exports per output before promising fidelity.

Test [capture exclusion](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity) on a controlled top-level window and preserve [protected-content masks](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/ns-dxgi1_2-dxgi_outdupl_frame_info). On secure desktop, denial, lock or disconnect, stop and discard pending frames. Never elevate or switch APIs to bypass a restriction. Follow the [security model](../SECURITY.md).

On [DXGI access loss](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutputduplication-acquirenextframe), invalidate the duplication and revalidate session and topology. On [D3D11 removal or reset](https://learn.microsoft.com/en-us/windows/win32/api/d3d11/nf-d3d11-id3d11device-getdeviceremovedreason), release dependent capture and presentation resources. Bound recovery and require a fresh indexed frame or fail visibly. Verify no stale output after reconnect, docking or adapter changes.
