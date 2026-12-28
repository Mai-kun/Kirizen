//! Synchronous capture of the current, authorized, visible Windows SDR desktop.
//! Cancel before calling, or discard the returned frame. A native call can block.
//! No per-window isolation, protected-content inference or denied-source fallback.

use crate::image::{ImageError, ImageView, Layout};
use std::{fmt, ptr::null_mut};
use windows_sys::Win32::{
    Devices::Display::*,
    Foundation::{
        ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, GetLastError, LUID, POINT,
        SetLastError,
    },
    Graphics::Gdi::*,
    UI::HiDpi::*,
};

/// Failure stage. Numeric values are Win32 status codes where the API supplies them.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CaptureError {
    AccessDenied,
    DpiContext,
    DisplayConfig(u32),
    UnsupportedLayout,
    UnknownColor(u32),
    AdvancedColor,
    TopologyChanged,
    Allocation,
    Image(ImageError),
    ScreenDc,
    MemoryDc,
    Dib,
    Selection,
    Blit(u32),
    Flush,
    Cleanup,
}

use CaptureError as Error;

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "visible SDR capture failed ({self:?})")
    }
}

impl std::error::Error for CaptureError {}

/// A session-local display path and its signed half-open physical pixel bounds.
#[derive(Debug, PartialEq, Eq)]
pub struct Output {
    pub adapter: i64,
    pub source_id: u32,
    pub target_id: u32,
    pub rotation: DISPLAYCONFIG_ROTATION,
    pub hdr: bool,
    pub bounds: [i32; 4],
}

/// Validated rectangular, single-adapter desktop at discovery time.
#[derive(Debug, PartialEq, Eq)]
pub struct Desktop {
    origin: (i32, i32),
    layout: Layout,
    outputs: Vec<Output>,
}

impl Desktop {
    pub fn origin(&self) -> (i32, i32) {
        self.origin
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    pub fn outputs(&self) -> &[Output] {
        &self.outputs
    }

    fn validate(mut outputs: Vec<Output>) -> Result<Self, Error> {
        let invalid = Error::UnsupportedLayout;
        outputs.sort_unstable_by_key(|o| o.bounds);
        let first = outputs.first().ok_or(Error::UnsupportedLayout)?;
        let [mut x, mut y, mut right, mut bottom] = first.bounds;
        let mut pixels = 0u64;
        for (i, output) in outputs.iter().enumerate() {
            let [l, t, r, b] = output.bounds;
            if l >= r
                || t >= b
                || first.adapter != output.adapter
                || outputs[..i].iter().any(|other| {
                    let [a, c, u, v] = other.bounds;
                    other.source_id == output.source_id
                        || other.target_id == output.target_id
                        || (l < u && a < r && t < v && c < b)
                })
            {
                return Err(invalid);
            }
            let area = u64::from(l.abs_diff(r)) * u64::from(t.abs_diff(b));
            pixels = pixels.checked_add(area).ok_or(Error::UnsupportedLayout)?;
            x = x.min(l);
            y = y.min(t);
            right = right.max(r);
            bottom = bottom.max(b);
        }
        let w = x.abs_diff(right);
        let h = y.abs_diff(bottom);
        // Disjoint outputs must cover the entire DIB. Retain the prototype's
        // signed mouse-coordinate limit for compatibility with the overlay.
        if w > 32767 || h > 32767 || u64::from(w) * u64::from(h) != pixels {
            return Err(invalid);
        }
        Ok(Self {
            origin: (x, y),
            layout: Layout::packed(w, h).map_err(Error::Image)?,
            outputs,
        })
    }
}

// SDK 10.0.26100.0 wingdi.h DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2.
// windows-sys 0.61.2 includes only the older, less specific color query.
#[repr(C)]
struct ColorInfo {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    encoding: i32,
    bits_per_channel: u32,
    active_mode: i32,
}
const _: () = assert!(size_of::<ColorInfo>() == 36);

fn require_sdr(status: u32, flags: u32, mode: i32) -> Result<(), Error> {
    match (status, flags & 2, mode) {
        (ERROR_ACCESS_DENIED, _, _) => Err(Error::AccessDenied),
        (ERROR_SUCCESS, 0, 0) => Ok(()), // advancedColorActive clear, active mode SDR
        (ERROR_SUCCESS, _, 1 | 2) => Err(Error::AdvancedColor), // WCG or HDR
        _ => Err(Error::UnknownColor(status)),
    }
}

fn classify_color(status: u32, flags: u32, mode: i32, allow_hdr: bool) -> Result<bool, Error> {
    if allow_hdr && status == ERROR_SUCCESS && flags & 2 != 0 && mode == 2 {
        return Ok(true);
    }
    require_sdr(status, flags, mode).map(|_| false)
}

fn check_color(target: &DISPLAYCONFIG_PATH_TARGET_INFO, allow_hdr: bool) -> Result<bool, Error> {
    let mut packet = ColorInfo {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: 15, // DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2
            size: size_of::<ColorInfo>() as u32,
            adapterId: target.adapterId,
            id: target.id,
        },
        flags: 0,
        encoding: 0,
        bits_per_channel: 0,
        active_mode: -1,
    };
    // SAFETY: Pointer covers the whole writable C packet with header at
    // offset zero. The query completes synchronously and retains no references.
    let status = unsafe { DisplayConfigGetDeviceInfo(std::ptr::from_mut(&mut packet).cast()) };
    classify_color(status as u32, packet.flags, packet.active_mode, allow_hdr)
}

fn adapter(id: LUID) -> i64 {
    (i64::from(id.HighPart) << 32) | i64::from(id.LowPart)
}

fn output(
    path: &DISPLAYCONFIG_PATH_INFO,
    modes: &[DISPLAYCONFIG_MODE_INFO],
    allow_hdr: bool,
) -> Result<Output, Error> {
    let source = &path.sourceInfo;
    let target = &path.targetInfo;
    let id = adapter(source.adapterId);
    if path.flags & DISPLAYCONFIG_PATH_ACTIVE == 0
        || target.targetAvailable == 0
        || !matches!(
            target.rotation,
            DISPLAYCONFIG_ROTATION_IDENTITY
                | DISPLAYCONFIG_ROTATION_ROTATE90
                | DISPLAYCONFIG_ROTATION_ROTATE180
                | DISPLAYCONFIG_ROTATION_ROTATE270
        )
        || adapter(target.adapterId) != id
    {
        return Err(Error::UnsupportedLayout);
    }
    // SAFETY: QueryDisplayConfig without QDC_VIRTUAL_MODE_AWARE returns a
    // full u32 modeInfoIdx. Check it against this very same mode table.
    let index = unsafe { source.Anonymous.modeInfoIdx };
    let mode = modes.get(index as usize).ok_or(Error::UnsupportedLayout)?;
    if mode.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE
        || mode.id != source.id
        || adapter(mode.adapterId) != id
    {
        return Err(Error::TopologyChanged);
    }
    // SAFETY: The validated discriminator selects the sourceMode union field.
    let s = unsafe { mode.Anonymous.sourceMode };
    if s.pixelFormat != DISPLAYCONFIG_PIXELFORMAT_32BPP {
        return Err(Error::UnsupportedLayout);
    }
    let (x, y) = (s.position.x, s.position.y);
    let r = x
        .checked_add_unsigned(s.width)
        .ok_or(Error::UnsupportedLayout)?;
    let b = y
        .checked_add_unsigned(s.height)
        .ok_or(Error::UnsupportedLayout)?;
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: Borrowed monitor at this physical position in scoped PMv2.
    // The local output is sized and writable for this synchronous query.
    unsafe {
        let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL);
        if mon.is_null() || GetMonitorInfoW(mon, &mut info) == 0 {
            return Err(Error::TopologyChanged);
        }
    }
    let area = info.rcMonitor;
    if [x, y, r, b] != [area.left, area.top, area.right, area.bottom] {
        return Err(Error::TopologyChanged);
    }
    // The source mode and GDI monitor rectangle describe the oriented desktop.
    // BitBlt operates in those coordinates. Never rotate those pixels twice.
    let hdr = check_color(target, allow_hdr)?;
    Ok(Output {
        adapter: id,
        source_id: source.id,
        target_id: target.id,
        rotation: target.rotation,
        hdr,
        bounds: [x, y, r, b],
    })
}

fn topology() -> Result<Desktop, Error> {
    query_topology(false)
}

/// Source metadata for explicit floating-point WGC acquisition only.
/// This does not grant HDR access through the ordinary SDR BitBlt path.
pub fn discover_hdr() -> Result<Desktop, CaptureError> {
    physical(|| query_topology(true))
}

fn query_topology(allow_hdr: bool) -> Result<Desktop, Error> {
    // Fixed metadata caps avoid unbounded allocation or retries during hotplug.
    let mut paths = [DISPLAYCONFIG_PATH_INFO::default(); 32];
    let mut modes = [DISPLAYCONFIG_MODE_INFO::default(); 96];
    let (mut n, mut m) = (paths.len() as u32, modes.len() as u32);
    // SAFETY: Each count describes its distinct writable array. Active-only
    // requires a null topology ID. No pointers survive this synchronous call.
    let status = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut n,
            paths.as_mut_ptr(),
            &mut m,
            modes.as_mut_ptr(),
            null_mut(),
        )
    };
    match status {
        ERROR_SUCCESS => (),
        ERROR_ACCESS_DENIED => return Err(Error::AccessDenied),
        ERROR_INSUFFICIENT_BUFFER => return Err(Error::UnsupportedLayout),
        other => return Err(Error::DisplayConfig(other)),
    }
    let paths = paths.get(..n as usize).ok_or(Error::UnsupportedLayout)?;
    let modes = modes.get(..m as usize).ok_or(Error::UnsupportedLayout)?;
    let mut outputs = Vec::new();
    outputs
        .try_reserve_exact(paths.len())
        .map_err(|_| Error::Allocation)?;
    for path in paths {
        outputs.push(output(path, modes, allow_hdr)?);
    }
    Desktop::validate(outputs)
}

struct Dpi(DPI_AWARENESS_CONTEXT);

impl Dpi {
    fn restore(&mut self) -> Result<(), Error> {
        // SAFETY: The previous context belongs to this synchronous thread.
        if !self.0.is_null() && unsafe { SetThreadDpiAwarenessContext(self.0) }.is_null() {
            return Err(Error::Cleanup);
        }
        self.0 = null_mut();
        Ok(())
    }
}

impl Drop for Dpi {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

fn physical<T>(f: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    // SAFETY: Predefined context changes only this thread. The raw-pointer
    // guard cannot cross threads and restores the original context on unwind.
    let mut dpi =
        Dpi(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) });
    if dpi.0.is_null() {
        return Err(Error::DpiContext);
    }
    let result = f();
    dpi.restore()?;
    result
}

/// Inspect the current source without acquiring pixels. Capture discovers anew.
pub fn discover() -> Result<Desktop, CaptureError> {
    physical(topology)
}

#[derive(Default)]
struct Dib {
    bitmap: HBITMAP,
    bits: *mut u8,
}

impl Dib {
    fn close(&mut self) -> Result<(), Error> {
        // SAFETY: Sole owner. The selecting DC guard runs first on all paths.
        // No slice survives close. Windows owns the section's backing memory.
        if !self.bitmap.is_null() && unsafe { DeleteObject(self.bitmap) } == 0 {
            return Err(Error::Cleanup);
        }
        self.bitmap = null_mut();
        self.bits = null_mut();
        Ok(())
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[derive(Default)]
struct Context {
    screen: HDC,
    memory: HDC,
    previous: HGDIOBJ,
    #[cfg(test)]
    fail_close_once: bool,
}

impl Context {
    fn close(&mut self) -> Result<(), Error> {
        #[cfg(test)]
        if std::mem::take(&mut self.fail_close_once) {
            return Err(Error::Cleanup); // Drop must retry with all three handles live.
        }
        let mut ok = true;
        // SAFETY: On this same thread restore the borrowed stock bitmap
        // before destroying the private DC. Release the screen DC exactly once.
        // Attempt every step even when restoration fails.
        unsafe {
            if !self.previous.is_null() {
                ok = !SelectObject(self.memory, self.previous).is_null();
                self.previous = null_mut();
            }
            if !self.memory.is_null() {
                if DeleteDC(self.memory) == 0 {
                    ok = false;
                } else {
                    self.memory = null_mut();
                }
            }
            if !self.screen.is_null() {
                ok &= ReleaseDC(null_mut(), self.screen) == 1;
                self.screen = null_mut();
            }
        }
        if ok { Ok(()) } else { Err(Error::Cleanup) }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// One immutable, thread-bound DIB detached from its DC. No full-size copy.
pub struct Frozen {
    source: Desktop,
    dib: Dib,
    #[cfg(feature = "timing")]
    timings: [(&'static str, i64); 11],
}

impl Frozen {
    pub fn source(&self) -> &Desktop {
        &self.source
    }

    pub fn view(&self) -> ImageView<'_> {
        let layout = self.source.layout;
        // SAFETY: Only acquire constructs Frozen, with this exact packed layout.
        // It initialized all bytes, flushed GDI and detached the bitmap. The
        // handle stays private and this slice cannot outlive or close its owner.
        let data = unsafe { std::slice::from_raw_parts(self.dib.bits, layout.byte_len()) };
        ImageView::new(layout, data).expect("slice built from its own validated layout")
    }

    /// Release the bitmap and observe errors. Drop also attempts destruction.
    pub fn close(mut self) -> Result<(), CaptureError> {
        self.dib.close()
    }

    /// Regression instrumentation only. Timestamps on the acquiring thread.
    #[cfg(feature = "timing")]
    pub fn timing_events(&self) -> &[(&'static str, i64)] {
        &self.timings
    }

    /// Keep the native SDR probe's original GDI, blit and detach boundaries.
    #[cfg(feature = "timing")]
    pub fn timings(&self) -> [i64; 4] {
        [1usize, 6, 7, 9].map(|i| self.timings[i].1)
    }
}

#[cfg(feature = "timing")]
fn tick() -> i64 {
    let mut stamp = 0;
    // SAFETY: Aligned local writable counter. QPC is available on Windows 11.
    unsafe { windows_sys::Win32::System::Performance::QueryPerformanceCounter(&mut stamp) };
    stamp
}

/// Freeze all currently visible displays for an explicit full-desktop request.
/// A changed source invalidates the frame. Never retry a denial through another API.
pub fn capture() -> Result<Frozen, CaptureError> {
    #[cfg(test)]
    let acquire = || acquire(None);
    physical(acquire)
}

fn acquire(#[cfg(test)] fault: Option<Error>) -> Result<Frozen, Error> {
    // Test builds can substitute a failing zero/null return at one boundary.
    // The production error branch and all preceding resources remain real.
    #[cfg(not(test))]
    macro_rules! attempt {
        ($stage:expr, $call:expr) => {
            $call
        };
    }
    #[cfg(test)]
    macro_rules! attempt {
        ($stage:expr, $call:expr) => {{
            if fault == Some($stage) {
                Default::default()
            } else {
                $call
            }
        }};
    }
    #[cfg(feature = "timing")]
    let topology_begin = tick();
    let source = topology()?;
    let layout = source.layout;
    let (x, y) = source.origin;
    let (w, h) = (layout.width() as i32, layout.height() as i32);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    // Locals drop in reverse declaration order, even during partial setup.
    let mut dib = Dib::default();
    let mut dc = Context::default();
    #[cfg(feature = "timing")]
    let mut timings = [("", 0); 11];
    #[cfg(feature = "timing")]
    {
        timings[0] = ("topology_begin", topology_begin);
        timings[1] = ("gdi_start", tick());
    }
    // SAFETY: All DCs and bitmap are private to this operation and thread.
    // Each handle is checked before use. The validated dimensions fit i32.
    // The DIB header specifies packed DWORD-aligned rows and the exact checked
    // byte length. No slice aliases the writable bits during GDI access.
    unsafe {
        dc.screen = attempt!(Error::ScreenDc, GetDC(null_mut()));
        if dc.screen.is_null() {
            return Err(Error::ScreenDc);
        }
        #[cfg(feature = "timing")]
        {
            timings[2] = ("screen_dc", tick());
        }
        dc.memory = attempt!(Error::MemoryDc, CreateCompatibleDC(dc.screen));
        if dc.memory.is_null() {
            return Err(Error::MemoryDc);
        }
        #[cfg(feature = "timing")]
        {
            timings[3] = ("memory_dc", tick());
        }
        let mut bits = null_mut();
        dib.bitmap = attempt!(
            Error::Dib,
            CreateDIBSection(dc.screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0)
        );
        if dib.bitmap.is_null() || bits.is_null() {
            return Err(Error::Dib);
        }
        dib.bits = bits.cast();
        #[cfg(feature = "timing")]
        {
            timings[4] = ("dib_allocated", tick());
        }
        dib.bits.write_bytes(0, layout.byte_len()); // initialize reserved X as well
        #[cfg(feature = "timing")]
        {
            timings[5] = ("dib_zeroed", tick());
        }
        dc.previous = attempt!(Error::Selection, SelectObject(dc.memory, dib.bitmap));
        if dc.previous.is_null() {
            return Err(Error::Selection);
        }
        #[cfg(feature = "timing")]
        {
            timings[6] = ("blit", tick());
        }
        SetLastError(0);
        let copied = attempt!(
            Error::Blit(0),
            BitBlt(dc.memory, 0, 0, w, h, dc.screen, x, y, SRCCOPY | CAPTUREBLT)
        );
        let code = if copied == 0 { GetLastError() } else { 0 };
        #[cfg(feature = "timing")]
        {
            timings[7] = ("copied", tick());
        }
        let flushed = GdiFlush();
        #[cfg(feature = "timing")]
        {
            timings[8] = ("flushed", tick());
        }
        if copied == 0 {
            return Err(if code == ERROR_ACCESS_DENIED {
                Error::AccessDenied
            } else {
                Error::Blit(code)
            });
        }
        if flushed == 0 {
            return Err(Error::Flush);
        }
    }
    #[cfg(test)]
    {
        dc.fail_close_once = fault == Some(Error::Cleanup);
    }
    dc.close()?;
    #[cfg(feature = "timing")]
    {
        timings[9] = ("detached", tick());
    }
    let current = topology()?;
    #[cfg(feature = "timing")]
    {
        timings[10] = ("topology_checked", tick());
    }
    #[cfg(test)]
    let current = {
        let mut changed = current;
        if fault == Some(Error::TopologyChanged) {
            changed.outputs[0].target_id ^= 1;
        }
        changed
    };
    if current != source {
        return Err(Error::TopologyChanged);
    }
    Ok(Frozen {
        source,
        dib,
        #[cfg(feature = "timing")]
        timings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Threading::{
        GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources, GetProcessHandleCount,
    };

    fn output(id: u32, bounds: [i32; 4]) -> Output {
        Output {
            adapter: 0,
            source_id: id,
            target_id: id,
            rotation: DISPLAYCONFIG_ROTATION_IDENTITY,
            hdr: false,
            bounds,
        }
    }

    #[test]
    fn hdr_metadata_cannot_enable_sdr_capture() {
        assert_eq!(classify_color(0, 2, 2, true), Ok(true));
        assert_eq!(classify_color(0, 2, 2, false), Err(Error::AdvancedColor));
        assert!(classify_color(0, 0, 2, true).is_err());
        assert!(classify_color(0, 2, 1, true).is_err());
        assert!(classify_color(5, 2, 2, true).is_err());
        let source = || output(1, [-1080, 0, 0, 1920]);
        let mut rotated = source();
        rotated.rotation = DISPLAYCONFIG_ROTATION_ROTATE90;
        assert_ne!(
            Desktop::validate(vec![source()]).unwrap(),
            Desktop::validate(vec![rotated]).unwrap()
        );
    }

    #[test]
    fn strict_active_color() {
        assert_eq!(require_sdr(0, 0x11, 0), Ok(())); // supported, inactive
        for mode in [1, 2] {
            assert_eq!(require_sdr(0, 3, mode), Err(Error::AdvancedColor));
        }
        for (code, flags, mode) in [(0, 0, -1), (0, 2, 0), (87, 0, 0)] {
            assert_eq!(
                require_sdr(code, flags, mode),
                Err(Error::UnknownColor(code))
            );
        }
        assert_eq!(
            require_sdr(ERROR_ACCESS_DENIED, 0, 0),
            Err(Error::AccessDenied)
        );
    }

    #[test]
    fn disjoint_exact_cover_and_identity() {
        let pair = |r| vec![output(0, [0, 0, 2, 2]), output(1, [-2, 0, r, 2])];
        let desktop = Desktop::validate(pair(0)).unwrap();
        assert_eq!(desktop.origin(), (-2, 0));
        assert_eq!(desktop.layout(), Layout::packed(4, 2).unwrap());
        for right in [-1, 1, i32::MIN] {
            assert_eq!(
                Desktop::validate(pair(right)),
                Err(Error::UnsupportedLayout)
            );
        }
        let mut changed = pair(0);
        changed[0].target_id = 42;
        assert_ne!(desktop, Desktop::validate(changed).unwrap());
        let mut adapters = pair(0);
        adapters[0].adapter = 9;
        assert_eq!(Desktop::validate(adapters), Err(Error::UnsupportedLayout));
        assert_eq!(
            Desktop::validate(vec![output(0, [0, 0, 16384, 8192])]),
            Err(Error::Image(ImageError::BudgetExceeded))
        );
    }

    fn counts() -> (u32, u32) {
        // SAFETY: Current process pseudo-handle is borrowed, output is writable.
        unsafe {
            let process = GetCurrentProcess();
            let mut handles = 0;
            assert_ne!(GetProcessHandleCount(process, &mut handles), 0);
            SetLastError(0);
            let gdi = GetGuiResources(process, GR_GDIOBJECTS);
            assert!(gdi != 0 || GetLastError() == 0);
            (gdi, handles)
        }
    }

    #[test]
    #[ignore = "requires the covered, authorized synthetic desktop"]
    fn native_failures() {
        assert_eq!(std::env::var("KIRIZEN_FIXTURE").as_deref(), Ok("1"));
        // SAFETY: Read the current thread context without changing it.
        let original = unsafe { GetThreadDpiAwarenessContext() };
        capture().unwrap().close().unwrap(); // warm thread-local OS state
        let initial = counts();
        for round in 0..3 {
            for fault in [
                Error::ScreenDc,
                Error::MemoryDc,
                Error::Dib,
                Error::Selection,
                Error::Blit(0),
                Error::Cleanup,
                Error::TopologyChanged,
            ] {
                assert_eq!(physical(|| acquire(Some(fault))).err(), Some(fault));
                assert_eq!(counts().0, initial.0, "GDI after {fault:?}");
                // SAFETY: Both contexts came from this test thread.
                assert_ne!(
                    unsafe {
                        AreDpiAwarenessContextsEqual(original, GetThreadDpiAwarenessContext())
                    },
                    0
                );
            }
            let frozen = capture().unwrap();
            assert_eq!(counts().0, initial.0 + 1);
            if round > 0 {
                let bad = crate::image::Rect::new(0, 0, u32::MAX, 1).unwrap();
                assert!(frozen.view().crop(bad).is_err());
            }
            drop(frozen); // cancellation before selection
            let after = counts();
            println!(
                "FAULT {}",
                serde_json::json!({
                    "round":round, "before_gdi":initial.0, "after_gdi":after.0,
                    "before_handles":initial.1, "after_handles":after.1
                })
            );
            assert_eq!(after.0, initial.0);
        }
    }
}
