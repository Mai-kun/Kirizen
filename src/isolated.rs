//! Explicit --window or --hdr-monitor workflow. Never widen the target.
//! The compositor may mask protected pixels. Keep its capture border.
use kirizen::{
    config::Settings,
    image::{Layout, OwnedImage},
    locale::{key, tr},
    windows::{Desktop, Output, discover, discover_hdr},
};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows::{
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{E_ACCESSDENIED, E_FAIL, E_INVALIDARG, E_NOTIMPL, E_OUTOFMEMORY, HWND},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL},
            Direct3D11::*,
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT},
                DXGI_ERROR_WAIT_TIMEOUT, IDXGIDevice,
            },
            Gdi::HMONITOR,
        },
        System::WinRT::{
            Direct3D11::IDirect3DDxgiInterfaceAccess,
            Graphics::Capture::IGraphicsCaptureItemInterop, RO_INIT_MULTITHREADED, RoInitialize,
            RoUninitialize,
        },
    },
    core::{HRESULT, IInspectable, Interface, Result as Native, factory},
};
use windows_sys::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_HEADER,
            DISPLAYCONFIG_SDR_WHITE_LEVEL, DisplayConfigGetDeviceInfo,
        },
        Foundation::{FreeLibrary, HMODULE, LUID, POINT, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DwmFlush, DwmGetWindowAttribute},
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint},
        },
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::{s, w},
};

fn unavailable() -> &'static str {
    tr((
        "Choose a visible, unprotected window. Keep it open and unchanged during capture.",
        "Выберите видимое окно без защиты от захвата. Не закрывайте и не изменяйте его во время съёмки.",
    ))
}

fn timeout() -> &'static str {
    tr(("Capture timed out.", "Истекло время захвата."))
}

#[derive(PartialEq, Eq)]
struct Target {
    handle: usize,
    pid: u32,
    thread: u32,
    title: String,
    bounds: [i32; 4],
}

impl Target {
    fn inspect(handle: usize) -> Option<Self> {
        let window = handle as *mut c_void;
        let mut pid = 0;
        let mut title = [0; 257];
        let mut class = [0; 256];
        let mut rect = RECT::default();
        let mut cloaked = 0u32;
        let mut affinity = WDA_NONE;
        // SAFETY: HWNDs are borrowed. All queries have stack-owned output
        // storage and are repeated after acquisition to detect target loss.
        // GetWindowDisplayAffinity can fail on ordinary nonlayered windows.
        // Reject any positive protection indication and always honor WGC.
        unsafe {
            if window.is_null()
                || window == GetShellWindow()
                || window == GetDesktopWindow()
                || GetAncestor(window, GA_ROOT) != window
                || IsWindowVisible(window) == 0
                || IsIconic(window) != 0
                || GetWindowRect(window, &mut rect) == 0
                || rect.left >= rect.right
                || rect.top >= rect.bottom
                || DwmGetWindowAttribute(
                    window,
                    DWMWA_CLOAKED as u32,
                    std::ptr::from_mut(&mut cloaked).cast(),
                    size_of::<u32>() as u32,
                ) < 0
                || cloaked != 0
                || (GetWindowDisplayAffinity(window, &mut affinity) != 0 && affinity != WDA_NONE)
            {
                return None;
            }
            let thread = GetWindowThreadProcessId(window, &mut pid);
            let count = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
            if thread == 0
                || pid == 0
                || count == 0
                || matches!(
                    String::from_utf16_lossy(&class[..count as usize]).as_str(),
                    "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "#32768"
                )
            {
                return None;
            }
            let count = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
            Some(Self {
                handle,
                pid,
                thread,
                title: String::from_utf16_lossy(&title[..count as usize]),
                bounds: [rect.left, rect.top, rect.right, rect.bottom],
            })
        }
    }

    fn check(&self) -> Native<()> {
        if Self::inspect(self.handle).as_ref() == Some(self) {
            Ok(())
        } else {
            Err(E_INVALIDARG.into())
        }
    }
}

fn caption(title: &str) -> String {
    title
        .chars()
        .take(100)
        .map(|c| {
            if c.is_control()
                || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{ffff}')
            {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn hdr_error() -> &'static str {
    tr((
        "Select a monitor with Windows HDR enabled. Its layout and SDR brightness must remain unchanged.",
        "Выберите монитор с включённым HDR в Windows. Не изменяйте расположение экранов и яркость SDR.",
    ))
}

fn white_level(output: &Output) -> Native<u32> {
    let mut packet = DISPLAYCONFIG_SDR_WHITE_LEVEL {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
            size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
            adapterId: LUID {
                LowPart: output.adapter as u32,
                HighPart: (output.adapter >> 32) as i32,
            },
            id: output.target_id,
        },
        SDRWhiteLevel: 0,
    };
    // SAFETY: the C header is the first field of the complete writable packet.
    // Restrict reference white to a positive value up to 10,000 nits.
    if unsafe { DisplayConfigGetDeviceInfo(&mut packet.header) } != 0
        || !(1..=125_000).contains(&packet.SDRWhiteLevel)
    {
        return Err(E_FAIL.into());
    }
    Ok(packet.SDRWhiteLevel)
}

enum Source {
    Window(Target),
    Hdr {
        desktop: Desktop,
        index: usize,
        level: u32,
    },
}

impl Source {
    fn check(&self) -> Native<()> {
        match self {
            Self::Window(target) => target.check(),
            Self::Hdr {
                desktop,
                index,
                level,
            } => {
                if discover_hdr().as_ref() != Ok(desktop)
                    || white_level(&desktop.outputs()[*index])? != *level
                {
                    return Err(E_INVALIDARG.into());
                }
                Ok(())
            }
        }
    }

    fn item(&self) -> Native<GraphicsCaptureItem> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        self.check()?;
        match self {
            Self::Window(target) => {
                // SAFETY: Windows validates this borrowed handle. Request
                // only the confirmed window and never a replacement target.
                unsafe { interop.CreateForWindow(HWND(target.handle as _)) }
            }
            Self::Hdr { desktop, index, .. } => {
                let [x, y, right, bottom] = desktop.outputs()[*index].bounds;
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                // SAFETY: the monitor is borrowed, validated against the
                // confirmed physical bounds and used only on this thread.
                let item: GraphicsCaptureItem = unsafe {
                    let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL);
                    if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
                        return Err(E_FAIL.into());
                    }
                    let b = info.rcMonitor;
                    if [b.left, b.top, b.right, b.bottom] != [x, y, right, bottom] {
                        return Err(E_INVALIDARG.into());
                    }
                    interop.CreateForMonitor(HMONITOR(monitor))?
                };
                let size = item.Size()?;
                if size.Width != right - x || size.Height != bottom - y {
                    return Err(E_INVALIDARG.into());
                }
                Ok(item)
            }
        }
    }
}

fn choose(point: POINT, hdr: bool) -> Result<(Source, String), String> {
    if hdr {
        let desktop = discover_hdr().map_err(|_| hdr_error())?;
        let index = desktop
            .outputs()
            .iter()
            .position(|o| {
                let [l, t, r, b] = o.bounds;
                o.hdr && (l..r).contains(&point.x) && (t..b).contains(&point.y)
            })
            .ok_or_else(hdr_error)?;
        let output = &desktop.outputs()[index];
        let level = white_level(output).map_err(|_| hdr_error())?;
        let [x, y, r, b] = output.bounds;
        let question = format!(
            "{} · {}×{} ({x}, {y})\n\n{}",
            tr(("HDR monitor", "Монитор HDR")),
            r - x,
            b - y,
            tr((
                "Capture this whole monitor? The editor will show a tone-mapped 8-bit SDR image. HDR brightness and colors outside sRGB will change.",
                "Снять этот экран целиком? В редакторе откроется 8-битное SDR-изображение с тональной компрессией. Яркость HDR и цвета за пределами sRGB изменятся.",
            ))
        );
        return Ok((
            Source::Hdr {
                desktop,
                index,
                level,
            },
            question,
        ));
    }
    // SAFETY: inspect the top-level HWND under the pointer only. All handles
    // are borrowed and checked again before the first frame.
    let handle = unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) };
    let target = Target::inspect(handle as usize).ok_or_else(unavailable)?;
    let title = caption(&target.title);
    if title.trim().is_empty() || target.pid == std::process::id() {
        return Err(unavailable().into());
    }
    let question = format!(
        "{}\n\n«{}»",
        tr((
            "Capture this whole window, including areas covered by other windows, and open it in the editor?",
            "Снять это окно целиком, включая перекрытые другими окнами области, и открыть в редакторе?",
        )),
        title
    );
    Ok((Source::Window(target), question))
}

pub fn select(settings: &Settings, hdr: bool) -> Result<Option<OwnedImage>, String> {
    let message = if hdr {
        tr((
            "Point at the HDR monitor and press Enter without clicking. Press Esc to cancel.",
            "Наведите указатель на монитор HDR и нажмите Enter, не щёлкая мышью. Для отмены нажмите Esc.",
        ))
    } else {
        tr((
            "Point at a visible part of the window and press Enter without clicking. You can confirm the window before capture. Press Esc to cancel.",
            "Наведите указатель на видимую часть окна и нажмите Enter, не щёлкая мышью. Перед съёмкой подтвердите выбор окна. Для отмены нажмите Esc.",
        ))
    };
    let prompt: Vec<_> = message.encode_utf16().chain([0]).collect();
    let mut point = POINT::default();
    let failure = if hdr { hdr_error() } else { unavailable() };
    // SAFETY: synchronous native prompt, OK is the default for Enter. Sample
    // only after it closes. No hook or simulated input is necessary.
    unsafe {
        if MessageBoxW(
            null_mut(),
            prompt.as_ptr(),
            w!("Kirizen"),
            MB_OKCANCEL | MB_SETFOREGROUND,
        ) != IDOK
        {
            return Ok(None);
        }
        if GetCursorPos(&mut point) == 0 {
            return Err(failure.into());
        }
    }
    let (target, mut question) = choose(point, hdr)?;
    if settings.history {
        question.push_str(tr((
            "\n\nLocal history may keep an unedited copy.",
            "\n\nВ локальной истории может остаться исходный снимок.",
        )));
    }
    if kirizen::notice::show(&question, MB_YESNO | MB_DEFBUTTON2) != IDYES {
        return Ok(None);
    }
    // SAFETY: synchronize removal of the local confirmation dialog before
    // acquiring the monitor. No input or desktop data is read by this call.
    if hdr && unsafe { DwmFlush() } < 0 {
        return Err(failure.into());
    }
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    let deadline = Instant::now() + Duration::from_secs(8);
    std::thread::Builder::new()
        .spawn(move || {
            // Only the image or a numeric status leaves this MTA thread. Avoid
            // passing handles owned by WinRT or driver-specific error text.
            let result = match Apartment::start() {
                Ok(_apartment) => capture(&target, deadline).map_err(|e| e.code()),
                Err(e) => Err(e.code()),
            };
            let _ = send.send(result);
        })
        .map_err(|_| failure.to_owned())?;
    match receive.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(Ok(image)) if Instant::now() < deadline => Ok(Some(image)),
        Ok(Ok(_)) => Err(timeout().into()),
        Ok(Err(DXGI_ERROR_WAIT_TIMEOUT)) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Err(timeout().into())
        }
        Ok(Err(E_NOTIMPL)) => Err(tr(key::UNSUPPORTED_DISPLAY_CONFIGURATION_KIRIZEN_NEEDS).into()),
        Ok(Err(code)) => Err(format!("{} (0x{:08X})", failure, code.0)),
        Err(_) => Err(failure.into()),
    }
}

// Resolve D3D11 only after explicit consent. Ordinary capture keeps its
// existing imports. Both signatures match the Windows SDK system ABI.
type CreateDevice = unsafe extern "system" fn(
    *mut c_void,
    D3D_DRIVER_TYPE,
    HMODULE,
    D3D11_CREATE_DEVICE_FLAG,
    *const D3D_FEATURE_LEVEL,
    u32,
    u32,
    *mut *mut c_void,
    *mut D3D_FEATURE_LEVEL,
    *mut *mut c_void,
) -> HRESULT;
type WrapDevice = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
type Export = unsafe extern "system" fn() -> isize;

struct Apartment;
impl Apartment {
    fn start() -> Native<Self> {
        // SAFETY: only the capture thread owns this MTA initialization.
        // Drop all COM owners, including WinRT error details, before leaving.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: corresponding successful initialization on this worker.
        unsafe { RoUninitialize() };
    }
}

fn exports() -> Native<(CreateDevice, WrapDevice)> {
    // WGC's free-threaded pool can still release native resources on other
    // threads after Close returns. Retain one module reference through process
    // exit, like a static import, but only on the explicit optional path.
    static EXPORTS: std::sync::OnceLock<Option<(CreateDevice, WrapDevice)>> =
        std::sync::OnceLock::new();
    // SAFETY: only the named system DLL, exports and matching SDK signatures.
    // Unload only if neither function has ever been called.
    let functions = EXPORTS.get_or_init(|| unsafe {
        let module = LoadLibraryExW(w!("d3d11.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module.is_null() {
            return None;
        }
        let create = GetProcAddress(module, s!("D3D11CreateDevice"));
        let wrap = GetProcAddress(module, s!("CreateDirect3D11DeviceFromDXGIDevice"));
        match (create, wrap) {
            (Some(create), Some(wrap)) => Some((
                std::mem::transmute::<Export, CreateDevice>(create),
                std::mem::transmute::<Export, WrapDevice>(wrap),
            )),
            _ => {
                FreeLibrary(module);
                None
            }
        }
    });
    functions.ok_or_else(|| E_FAIL.into())
}

fn device() -> Native<(ID3D11Device, ID3D11DeviceContext, IDirect3DDevice)> {
    let (create, wrap) = exports()?;
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;
    let mut inspectable: Option<IInspectable> = None;
    // SAFETY: only named exports of the pinned system D3D11 module. The
    // three interface slots use windows-rs's nullable COM reference layout.
    // No interface escapes the wrapper's lifetime. Enable serialization on
    // the immediate context before sharing with the free-threaded pool.
    unsafe {
        create(
            null_mut(),
            D3D_DRIVER_TYPE_HARDWARE,
            null_mut(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            null(),
            0,
            D3D11_SDK_VERSION,
            std::ptr::from_mut(&mut device).cast(),
            null_mut(),
            std::ptr::from_mut(&mut context).cast(),
        )
        .ok()?;
        let device = device.ok_or(E_FAIL)?;
        let context = context.ok_or(E_FAIL)?;
        let protection: ID3D11Multithread = context.cast()?;
        let _ = protection.SetMultithreadProtected(true);
        if !protection.GetMultithreadProtected().as_bool() {
            return Err(E_FAIL.into());
        }
        let dxgi: IDXGIDevice = device.cast()?;
        wrap(dxgi.as_raw(), std::ptr::from_mut(&mut inspectable).cast()).ok()?;
        Ok((device, context, inspectable.ok_or(E_FAIL)?.cast()?))
    }
}

fn layout(size: SizeInt32) -> Native<Layout> {
    if !(1..=16_384).contains(&size.Width) || !(1..=16_384).contains(&size.Height) {
        return Err(E_INVALIDARG.into());
    }
    Layout::packed(size.Width as u32, size.Height as u32)
        .ok()
        .filter(|l| l.byte_len() <= 64 << 20)
        .ok_or_else(|| E_INVALIDARG.into())
}

fn capture(target: &Source, deadline: Instant) -> Native<OwnedImage> {
    // SAFETY: worker thread. Set physical coordinates before querying the target.
    if unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.is_null()
    {
        return Err(E_FAIL.into());
    }
    let (desktop, white) = match target {
        Source::Window(_) => (Some(discover().map_err(|_| E_NOTIMPL)?), None),
        Source::Hdr { level, .. } => (None, Some(*level)),
    };
    if !GraphicsCaptureSession::IsSupported()? {
        return Err(E_ACCESSDENIED.into());
    }
    let item = target.item()?;
    let size = item.Size()?;
    let layout = layout(size)?;
    // One FP16 pool texture, one FP16 staging texture and the 8-bit result.
    // Driver pitch and internal GPU allocations are accounted separately.
    if white.is_some() && layout.byte_len() > kirizen::image::MAX_LIVE_BYTES / 5 {
        return Err(E_OUTOFMEMORY.into());
    }
    let format = if white.is_some() {
        DirectXPixelFormat::R16G16B16A16Float
    } else {
        DirectXPixelFormat::B8G8R8A8UIntNormalized
    };
    #[cfg(test)]
    eprintln!("WGC item ready");
    let (device, context, direct) = device()?;
    let mut pool = None;
    let mut session = None;
    let mut frame = None;
    let result = (|| {
        let pool = pool.insert(Direct3D11CaptureFramePool::CreateFreeThreaded(
            &direct, format, 1, size,
        )?);
        let session = session.insert(pool.CreateCaptureSession(&item)?);
        session.SetIsCursorCaptureEnabled(false)?;
        if session.IsCursorCaptureEnabled()? || item.Size()? != size {
            return Err(E_FAIL.into());
        }
        target.check()?;
        if Instant::now() >= deadline {
            return Err(DXGI_ERROR_WAIT_TIMEOUT.into());
        }
        session.StartCapture()?;
        #[cfg(test)]
        eprintln!("WGC session started");
        let frame = frame.insert(first_frame(pool, deadline)?);
        if frame.ContentSize()? != size || item.Size()? != size {
            return Err(E_INVALIDARG.into());
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: queried texture remains live through readback,
        // on its originating device, until the frame is closed.
        let texture = unsafe { access.GetInterface()? };
        readback(&device, &context, &texture, layout, white)
    })();
    #[cfg(test)]
    eprintln!("WGC readback completed, closing");
    // Try all closes on partial initialization, preserving earlier errors.
    let cleanup = frame
        .map_or(Ok(()), |f| f.Close())
        .and(session.map_or(Ok(()), |s| s.Close()))
        .and(pool.map_or(Ok(()), |p| p.Close()))
        .and(direct.Close());
    #[cfg(test)]
    eprintln!("WGC close completed");
    let image = result?;
    cleanup?;
    target.check()?;
    if let Some(desktop) = desktop
        && discover().as_ref() != Ok(&desktop)
    {
        return Err(E_NOTIMPL.into());
    }
    Ok(image)
}

fn first_frame(
    pool: &Direct3D11CaptureFramePool,
    deadline: Instant,
) -> Native<Direct3D11CaptureFrame> {
    let end = deadline.min(Instant::now() + Duration::from_secs(2));
    loop {
        if Instant::now() >= end {
            return Err(DXGI_ERROR_WAIT_TIMEOUT.into());
        }
        match pool.TryGetNextFrame() {
            Ok(frame) => return Ok(frame),
            // Successful null means the first frame is still pending.
            Err(e) if e.code().is_ok() => std::thread::sleep(Duration::from_millis(2)),
            Err(e) => return Err(e),
        }
    }
}

fn readback(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    source: &ID3D11Texture2D,
    layout: Layout,
    white: Option<u32>,
) -> Native<OwnedImage> {
    let mut pixels = Vec::<u8>::new();
    let (format, row) = if white.is_some() {
        (DXGI_FORMAT_R16G16B16A16_FLOAT, layout.stride() * 2)
    } else {
        (DXGI_FORMAT_B8G8R8A8_UNORM, layout.stride())
    };
    pixels
        .try_reserve_exact(layout.byte_len())
        .map_err(|_| E_OUTOFMEMORY)?;
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: acquired texture and writable descriptor on the owning worker.
    unsafe { source.GetDesc(&mut desc) };
    if desc.Width != layout.width()
        || desc.Height != layout.height()
        || desc.Format != format
        || desc.SampleDesc.Count != 1
        || desc.MipLevels != 1
        || desc.ArraySize != 1
    {
        return Err(E_FAIL.into());
    }
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.MiscFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    let mut staging = None;
    let mut map = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: single subresource with identical checked source and staging
    // geometry. Map waits for the private copy. Read only actual row bytes,
    // excluding padding. No row borrows survive the matching Unmap.
    unsafe {
        device.CreateTexture2D(&desc, None, Some(&mut staging))?;
        let stage = staging.ok_or(E_FAIL)?;
        context.CopyResource(&stage, source);
        context.Map(&stage, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        let pitch = map.RowPitch as usize;
        if !map.pData.is_null() && pitch >= row {
            for y in 0..layout.height() as usize {
                let bytes = std::slice::from_raw_parts(map.pData.cast::<u8>().add(y * pitch), row);
                if let Some(level) = white {
                    if !tone_map_row(bytes, level, &mut pixels) {
                        break;
                    }
                } else {
                    pixels.extend_from_slice(bytes);
                }
            }
        }
        context.Unmap(&stage, 0);
    }
    if pixels.len() != layout.byte_len() {
        return Err(E_FAIL.into());
    }
    if white.is_none() && straighten(&mut pixels) {
        OwnedImage::from_bgra(layout.width(), layout.height(), pixels)
    } else {
        OwnedImage::from_packed(layout.width(), layout.height(), pixels)
    }
    .map_err(|_| E_INVALIDARG.into())
}

// Finite IEEE binary16 components only. scRGB uses the sRGB primaries
// in linear light. One unit represents 80 nits. Use a float exponent
// adjustment for normal numbers and exact 2^-24 steps for subnormals.
fn half(bytes: &[u8]) -> Option<f32> {
    let bits = u16::from_le_bytes([bytes[0], bytes[1]]);
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = u32::from((bits >> 10) & 31);
    let fraction = u32::from(bits & 1023);
    let value = match exponent {
        31 => return None,
        0 => fraction as f32 / 16_777_216.0,
        _ => f32::from_bits(((exponent + 112) << 23) | (fraction << 13)),
    };
    Some(value * sign)
}

fn tone_map_row(row: &[u8], level: u32, dst: &mut Vec<u8>) -> bool {
    if level == 0 || !row.len().is_multiple_of(8) {
        return false;
    }
    let scale = 1000.0 / level as f32;
    for rgba in row.as_chunks::<8>().0 {
        let (Some(r), Some(g), Some(b), Some(a)) = (
            half(rgba),
            half(&rgba[2..]),
            half(&rgba[4..]),
            half(&rgba[6..]),
        ) else {
            return false;
        };
        if !(0.0..=1.0).contains(&a) {
            return false;
        }
        // The monitor is opaque. Composite any premultiplied transparent
        // area on black and clear hidden samples. Clip negative scRGB.
        let linear = [b, g, r].map(|v| if a == 0.0 { 0.0 } else { v.max(0.0) * scale });
        let peak = linear.into_iter().fold(0.0, f32::max);
        // Keep shadow and midtone values to 60% of reference white.
        // Compress brighter colors together to preserve channel ratios.
        let gain = if peak <= 0.6 {
            1.0
        } else {
            let excess = peak - 0.6;
            (0.6 + 0.4 * excess / (0.4 + excess)) / peak
        };
        for channel in linear {
            let c = (channel * gain).clamp(0.0, 1.0);
            let srgb = if c <= 0.0031308 {
                12.92 * c
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            };
            dst.push((255.0 * srgb).round() as u8);
        }
        dst.push(255);
    }
    true
}

// Composited BGRA surfaces can have premultiplied translucent corners.
// The editor owns straight BGRA. Never retain RGB behind fully clear pixels.
fn straighten(pixels: &mut [u8]) -> bool {
    let mut alpha = false;
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let a = u32::from(pixel[3]);
        if a == 255 {
            continue;
        }
        alpha = true;
        for color in &mut pixel[..3] {
            *color = (u32::from(*color) * 255 + a / 2)
                .checked_div(a)
                .unwrap_or(0)
                .min(255) as u8;
        }
    }
    alpha
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_label_cannot_embed_instructions_or_change_direction() {
        assert_eq!(caption("app\0\n\u{202e}ok"), "app   ok");
        assert_eq!(caption(&"а".repeat(200)).chars().count(), 100);
    }

    #[test]
    fn reject_empty_large_or_oversized_window_before_pool_creation() {
        for (width, height) in [(0, 4), (32, -2), (16385, 32), (4096, 4097)] {
            assert!(
                layout(SizeInt32 {
                    Width: width,
                    Height: height
                })
                .is_err()
            );
        }
        assert_eq!(
            layout(SizeInt32 {
                Width: 4096,
                Height: 4096
            })
            .unwrap()
            .byte_len(),
            64 << 20
        );
    }

    #[test]
    fn unassociate_alpha_and_clear_hidden_rgb() {
        let mut pixels = [91, 87, 255, 0, 64, 128, 0, 128, 33, 75, 135, 255];
        assert!(straighten(&mut pixels));
        assert_eq!(pixels, [0, 0, 0, 0, 128, 255, 0, 128, 33, 75, 135, 255]);
        assert!(!straighten(&mut pixels[8..]));
    }

    fn mapped(components: [u16; 4], level: u32) -> Option<Vec<u8>> {
        let bytes = components.map(u16::to_le_bytes);
        let mut pixels = Vec::new();
        tone_map_row(bytes.as_flattened(), level, &mut pixels).then_some(pixels)
    }

    #[test]
    fn hdr_reference_white_scales_linear_values_before_the_srgb_transfer() {
        assert_eq!(half(&[1, 0]), Some(1.0 / 16_777_216.0));
        assert_eq!(half(&[0xFF, 0x7B]), Some(65504.0));
        let red = mapped([0x3800, 0, 0xbc00, 0x3c00], 1000).unwrap();
        assert_eq!(red, [0, 0, 188, 255]);
        assert_eq!(mapped([0x3c00, 0, 0, 0x3c00], 2000).unwrap(), red);
        let white = mapped([0x3c00; 4], 1000).unwrap();
        assert_eq!(white, [231, 231, 231, 255]);
        let bright = mapped([0x4400, 0x4400, 0x4400, 0x3c00], 1000).unwrap();
        assert!(bright[0] > white[0] && bright[0] < 255);
        assert_eq!(
            mapped([0x4400, 0x4400, 0x4400, 0], 1000).unwrap(),
            [0, 0, 0, 255]
        );
        for invalid in [0x7c00, 0x7fff, 0xfc00] {
            assert!(mapped([invalid, 0, 0, 0x3c00], 1000).is_none());
        }
        assert!(mapped([0x3c00; 4], 0).is_none());
    }

    struct Popup(*mut c_void, *const u16, HMODULE);

    impl Popup {
        fn new(white: bool, [x, y, width, height]: [i32; 4]) -> Self {
            use windows_sys::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, WHITE_BRUSH};
            // SAFETY: static class names and default callback live for the
            // whole process. Borrow stock brushes. Each private class and
            // generated window belongs solely to this test thread.
            unsafe {
                let class = if white {
                    w!("KirizenWhiteFixture")
                } else {
                    w!("KirizenBlackFixture")
                };
                let instance = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null());
                let details = WNDCLASSW {
                    hInstance: instance,
                    lpfnWndProc: Some(DefWindowProcW),
                    lpszClassName: class,
                    hbrBackground: GetStockObject(if white { WHITE_BRUSH } else { BLACK_BRUSH }),
                    ..Default::default()
                };
                assert_ne!(RegisterClassW(&details), 0);
                let h = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    class,
                    w!("Kirizen fixture"),
                    WS_POPUP | WS_VISIBLE,
                    x,
                    y,
                    width,
                    height,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                );
                assert!(!h.is_null());
                let popup = Popup(h, class, instance);
                windows_sys::Win32::Graphics::Gdi::UpdateWindow(h);
                assert!(windows_sys::Win32::Graphics::Dwm::DwmFlush() >= 0);
                popup
            }
        }
    }

    impl Drop for Popup {
        fn drop(&mut self) {
            // SAFETY: owned popup on its creating test thread.
            unsafe {
                DestroyWindow(self.0);
                UnregisterClassW(self.1, self.2);
            }
        }
    }

    #[test]
    #[ignore = "shows two temporary synthetic windows on an idle SDR desktop"]
    fn isolated_pixels_under_occlusion_and_close() {
        // SAFETY: thread-local setting before creating either test window.
        let previous =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        assert!(!previous.is_null());
        let _apartment = Apartment::start().unwrap();
        eprintln!("WGC test apartment ready");
        let white = Popup::new(true, [40, 40, 320, 180]);
        let black = Popup::new(false, [100, 85, 120, 90]);
        let target = Source::Window(Target::inspect(white.0 as usize).unwrap());
        let cover = Source::Window(Target::inspect(black.0 as usize).unwrap());
        let overlay = capture(&cover, Instant::now() + Duration::from_secs(8)).unwrap();
        assert!(
            overlay
                .view()
                .bytes()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3] == [0; 3])
        );
        for _ in 0..3 {
            // SAFETY: inspect z-order only, from the live white popup toward
            // the front. Do not query or retain unrelated window contents.
            let mut above = white.0;
            for _ in 0..512 {
                above = unsafe { GetWindow(above, GW_HWNDPREV) };
                if above.is_null() || above == black.0 {
                    break;
                }
            }
            assert_eq!(above, black.0);
            let image = capture(&target, Instant::now() + Duration::from_secs(8)).unwrap();
            let view = image.view();
            assert_eq!((view.layout().width(), view.layout().height()), (320, 180));
            for row in view
                .bytes()
                .as_chunks::<{ 320 * 4 }>()
                .0
                .iter()
                .skip(8)
                .take(164)
            {
                assert!(
                    row.as_chunks::<4>()
                        .0
                        .iter()
                        .skip(8)
                        .take(304)
                        .all(|p| p[..3] == [255; 3])
                );
            }
        }
        drop(black);
        drop(white);
        assert!(target.check().is_err());
        drop(_apartment);
        eprintln!("WGC test apartment closed");
        // SAFETY: restore prior context on the owning test thread.
        unsafe { SetThreadDpiAwarenessContext(previous) };
    }
}
