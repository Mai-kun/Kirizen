# Windows activation and capture research

Phase 0, 2026-12-16. The linked contracts establish API availability and failure cases. All test plans, fallback rules and build recommendations below are proposals. No Kirizen executable was built or measured. See [architecture](../ARCHITECTURE.md) for decision status and [performance](../PERFORMANCE.md) for measurement boundaries.

## Proposed Windows floor

Start compatibility testing at **Windows 10 22H2 x64, build 19045**, alongside Windows 11 x64. This keeps one general Windows 10 release in the initial test set and includes both direct capture targeting and cursor control. It excludes earlier releases including Enterprise LTSC 2021 (19044), which could support the same API subset. Add 19044 to the comparison if LTSC coverage matters. Test a clean standard-user portable launch and installed launch on each candidate before proposing a support commitment. Check imports as well as runtime feature flags. A newer SDK alone cannot establish compatibility.

The [Windows release history](https://learn.microsoft.com/windows/release-health/release-information) maps versions to builds. Ordinary Windows 10 servicing ended October 14, 2025, with [edition and servicing exceptions](https://learn.microsoft.com/windows/release-health/supported-versions-windows-client). Product compatibility and Microsoft security servicing are separate questions. Validate the floor on maintained test images where possible and obtain owner approval. Do not silently drop Windows 10.

## Activation and lifecycle

### Mode A

[RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey) can target the current thread with a null window handle. Use distinct IDs and consider `MOD_NOREPEAT`. Handle thread `WM_HOTKEY` directly. Follow the [Win32 message loop](https://learn.microsoft.com/en-us/windows/win32/winmsg/using-messages-and-message-queues) with blocking `GetMessage`, separate error (-1), quit (0) and message (>0) paths. Dispatch window messages if a window exists. A tray icon or broadcast notifications may justify a hidden top-level window later. Measure its incremental cost.

On registration failure preserve the error immediately and offer a different binding. When changing to a different chord, try a fresh ID before releasing the old one. Reusing an ID can retain the old binding. Unregister explicitly on the owning thread during shutdown. Keep capture work out of the wait loop. Coalesce repeat triggers during an in-flight request and expose a cancellation path. Defer graphics, codecs and editor initialization until requested. After success, failure or cancel, drop request resources and resume waiting.

| Trigger | Documented constraint | Recommended behavior |
|---|---|---|
| Ordinary modifier chord | Another registration can win. F12 is reserved for debugging. | Check both registration and actual delivery when another app has focus. Report collisions without identifying other processes. |
| Print Screen | [Windows keyboard settings](https://support.microsoft.com/en-gb/accessibility/windows/keyboard-shortcuts-in-windows?nochrome=true) can direct it to snipping. [Full-screen clipboard behavior](https://support.microsoft.com/en-us/windows/apps/use-snipping-tool-to-capture-screenshots) also exists. RegisterHotKey documents possible foreground overrides. | Treat as best effort. Explain the existing user setting when relevant. A foreground win cannot establish reliable background delivery. Never silently change Settings. |
| Win+Shift+S | Windows reserves Windows-key shortcuts and assigns this one to snipping. The [ms-screenclip protocol](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-snipping-tool) describes invoking Snipping Tool. It provides no guarantee of rerouting that key to Kirizen. | Offer another chord. Avoid protocol hijacking, shell patches, key interception and registry workarounds. |

### Mode B

Start from the executable, a Start menu or desktop shortcut, or an explicit local command. A user-configured [Shell link hotkey](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishelllinkw-sethotkey) can delegate activation to the shell. Validate shortcut location, shell availability, collisions, moved portable paths and launch delay. An exited process cannot service `WM_HOTKEY`. Do not promise arbitrary global bindings in this mode.

On last window close finish or cancel outstanding requested outputs, revoke callbacks, close sessions and handles, join workers and exit all owned processes. A copied image must remain pasteable after exit. Avoid relying on later rendering by a vanished clipboard owner.

## Capture options and constraints

| Candidate | Documented behavior | First experiment |
|---|---|---|
| DXGI 1.2 [Desktop Duplication](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api), Windows 8 onward | Output surfaces normally use BGRA8 UNORM via `DuplicateOutput`. Rotated content appears in an unrotated surface. The pointer may already be embedded or supplied separately. | Capture one output, rotate before stitching, composite the pointer exactly once if requested and possible. Validate cursor exclusion before promising it. Cropping a visible desktop can include occluding windows. |
| [Windows Graphics Capture](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture) (WGC) | [Session](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession) available from 1803 (17134). System picker and visible border are part of the standard experience. Check `IsSupported` and handle denial, cancellation and closed targets. | Compare direct monitor capture with DXGI. Separately test direct window capture with partial occlusion, minimization, resizing and target closure. Measure picker time separately when required, preserving total user wait. |
| GDI [BitBlt](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-bitblt) | `SRCCOPY` copies visible pixels. `CAPTUREBLT` can include layered windows. No color management during blits. DCs for different devices can cause failure. | Baseline for one-shot SDR capture into a compatible memory DC with a DIB section. Validate stride, row order and alpha. Check layered and accelerated content. Restore selected objects and release DCs and bitmaps. Retain only if it fills a measured gap. |

### DXGI ownership and timing

[DuplicateOutput](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutput1-duplicateoutput) requires a device on the adapter driving the output. Map monitors to outputs and adapter LUIDs per topology. The fastest GPU may drive none of the requested displays. A process gets one duplication per output and the default session limit is four duplicating processes. There is no atomic multi-output snapshot. Compare per-output timestamps, record skew and measure cross-adapter copies. Account for all textures and CPU readbacks.

[AcquireNextFrame](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutputduplication-acquirenextframe) can return a pointer-only change. A pending wait cannot be canceled. Use a finite deadline during capture, handle timeout separately and pair each successful acquire with release even on errors. Copy needed pixels into owned storage before release. Inspect [frame metadata](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/ns-dxgi1_2-dxgi_outdupl_frame_info) including last present time and masking. Require a validated image, never count a pointer event alone as a fresh desktop update. Test static and changing desktops.

### WGC version gates

- Win32 [HWND](https://learn.microsoft.com/en-us/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createforwindow) and [HMONITOR](https://learn.microsoft.com/en-us/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createformonitor) interop requires 1903 (18362). Test these paths separately from the picker and newer packaged APIs. Verify actual [capability requirements](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/app-capability-declarations) for each packaging model.
- [CreateFreeThreaded](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.direct3d11captureframepool) arrived in 1809 (17763). The [Win32 sample](https://github.com/robmikh/Win32CaptureSample) contrasts internal-thread delivery with a pumped DispatcherQueue. Initialize WinRT on participating threads, synchronize access and revoke handlers before teardown. Copy only valid `ContentSize` within the surface. Discard clipped frames and recreate the pool on size changes. Do not expose undefined margins.
- [Cursor control](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.iscursorcaptureenabled) arrived in 2004 (19041). [IsBorderRequired](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.isborderrequired) starts at API build 20348, beyond 19045. Disabling the border requires a declared package capability and user consent and can be ignored. Preserve OS indicators. No dependency on border suppression for portable use.

## Coordinates and color

Declare [Per-Monitor V2](https://learn.microsoft.com/en-us/windows/win32/hidpi/high-dpi-desktop-application-development-on-windows) awareness (1703+) before window creation. Use signed physical desktop pixel rectangles with exclusive right and bottom edges. The [virtual screen](https://learn.microsoft.com/en-us/windows/win32/gdi/the-virtual-screen) may extend left and above the primary origin. Intersect the selection with each display, subtract its origin for local sampling, and offset into the destination relative to the selection origin. Initialize gaps deterministically. Bound allocation using checked arithmetic before composing sparse layouts. Deduplicate mirrored sources.

Scale controls per window and react to DPI changes without rescaling source pixels. [GetWindowRect](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getwindowrect) can be DPI-virtualized and include invisible resize borders. Compare DWM extended frame bounds in physical coordinates against actual captured pixels. Test one-pixel selections across seams and handle all four rotations.

[Advanced Color](https://learn.microsoft.com/en-us/windows/win32/direct3darticles/high-dynamic-range) includes linear scRGB with values outside 0–1. Windows 11 22H2 extends automatic color management to qualifying SDR displays. Query per-output [DXGI metadata](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_6/ns-dxgi1_6-dxgi_output_desc1) where supported and record the actual surface format. Neither a display's HDR mode nor bit depth alone identifies the transfer function of captured data.

Test WGC FP16 (`R16G16B16A16_FLOAT`) end to end on HDR, as Microsoft recommends. DXGI 1.5 [DuplicateOutput1](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_5/nf-dxgi1_5-idxgioutput5-duplicateoutput1) can negotiate high-color formats for fullscreen surfaces. Validate returned formats and color interpretation per source before claiming HDR fidelity. Compare known grayscale ramps, saturated patches, SDR white and bright highlights. For SDR export test linearization, reference-white normalization, highlight compression, gamut mapping and tagged sRGB encoding against a reference image. Avoid raw clipping or blending unlike color spaces across displays. Record CPU versus GPU conversion time, transfers and peak storage. One tightly packed 3840 × 2160 surface costs about 31.6 MiB BGRA8 or 63.3 MiB FP16 before padding or extra buffers.

## Recovery and privacy

| Condition | Proposed response |
|---|---|
| [Resolution change](https://learn.microsoft.com/en-us/windows/win32/gdi/wm-displaychange), dock, rotation, adapter switch, stale item | Recheck topology at activation and on relevant notifications or errors. [Re-enumerate adapters](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgifactory1-iscurrent) when stale. Cancel mismatched selections and invalidate old frames. |
| DXGI access lost, unsupported mode, contention | Drop invalid duplication. Recreate only after validating session and topology. Bound retries, distinguish busy from unsupported and never spin. Consider a proven equivalent alternative only for ordinary availability failures. |
| D3D removal or reset | Inspect [GetDeviceRemovedReason](https://learn.microsoft.com/en-us/windows/win32/api/d3d11/nf-d3d11-id3d11device-getdeviceremovedreason), discard dependent capture and render objects, rebuild on a valid adapter or fail clearly. |
| Secure desktop, lock, denied access, protected or excluded content | Stop on denial or session switch. Preserve OS masking, flag known omissions and never retry another path to defeat restrictions. [Window display affinity](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity) includes capture exclusion from 2004 and is no general confidentiality guarantee. Black pixels alone cannot diagnose protection. |
| Remote session | DXGI explicitly reports disconnected sessions. [Managed virtual desktops](https://learn.microsoft.com/en-us/windows-365/enterprise/windows-cloud-io-protection) may restrict capture. Test capture inside a connected session separately from capturing a client window. On disconnect discard pending frames. Revalidate output availability, DPI and policy after reconnect. No blanket RDP guarantee. |

## Phase 1 decision tests

1. **P1-B** — Compare thread-only and justified window-based activation, hotkey collision, held key, rebind, focus and exit. Validate shell launch separately. Record OS settings as observed. Do not change them automatically.
2. **P1-C** — Start with the same SDR monitor, target content, cursor semantics and output destination. Separate device setup, first valid frame, copy, conversion and cleanup. Compare static, moving and occluded content using synthetic indexed patterns. Reject stale, clipped, contaminated or incorrectly oriented frames. Exercise mixed DPI, HDR, multiple adapters and remote sessions on available fixtures. Mark missing coverage explicitly.
3. **P1-E** — Freeze the intended frame before displaying Kirizen chrome. Prove the overlay shows those exact pixels and accepts selection input. Include all outputs in readiness and log worst pairwise skew. Exercise cancel, session loss and reactivation. Compare only candidates that passed correctness and access checks.

Hypotheses to test include lower one-shot SDR setup cost with GDI, lower transfer cost when DXGI and rendering share an adapter, and more reliable window isolation with WGC. No ranking is established.

## Future Linux constraints

For Wayland, investigate actual compositor and portal support. XDG [Screenshot v3](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html) returns a URI, which requires a local storage and retention review. [ScreenCast v6](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) typically involves user selection and PipeWire streams. [GlobalShortcuts v2](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html) uses application sessions. Probe deployed versions, refusal and session closure. Reassess X11 separately. These differences justify keeping Windows handles out of image operations. They do not justify a Linux implementation now.
