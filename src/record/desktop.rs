//! Visible SDR recording. Windows Graphics Capture provides oriented frames
//! and explicit cursor control. Keep Desktop Duplication on unrotated displays
//! with the cursor enabled when the adapter exposes outputs. All outputs
//! share one device and capture backend.
#[path = "compositor.rs"]
mod compositor;

use kirizen::{image::Layout, locale::tr, windows::Desktop};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{E_ACCESSDENIED, E_FAIL, E_INVALIDARG, E_NOTIMPL, E_OUTOFMEMORY, HMODULE},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::*,
            Dxgi::{Common::*, *},
            Gdi::HMONITOR,
        },
    },
    core::{Interface, Result as Native},
};

type Rect = [i32; 4];

// Acquisition and engine pacing run on the same thread. Buffer raw QPC ticks
// here and print only after capture so a slow pipe cannot delay a frame.
#[cfg(all(test, feature = "timing"))]
pub(crate) mod timeline {
    use std::{cell::RefCell, io::Write};

    type Event = (&'static str, i64, u64);
    thread_local! {
        static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    }

    pub struct Trace;
    impl Trace {
        pub fn start() -> Self {
            // Covers a 30 s 60 Hz trial, including retries. Keep long jobs bounded.
            EVENTS.with_borrow_mut(|events| *events = Vec::with_capacity(65_536));
            Self
        }
    }

    pub fn enabled() -> bool {
        EVENTS.with_borrow(|events| events.capacity() != 0)
    }

    pub fn qpc() -> i64 {
        let mut tick = 0;
        // SAFETY: QPC writes one aligned output during this call.
        unsafe { windows_sys::Win32::System::Performance::QueryPerformanceCounter(&mut tick) };
        tick
    }

    pub fn mark(name: &'static str, value: u64) {
        if enabled() {
            at(name, qpc(), value);
        }
    }

    pub fn at(name: &'static str, tick: i64, value: u64) {
        EVENTS.with_borrow_mut(|events| {
            if events.len() < events.capacity() {
                events.push((name, tick, value));
            }
        });
    }

    impl Drop for Trace {
        fn drop(&mut self) {
            let events = EVENTS.with_borrow_mut(std::mem::take);
            let mut out = std::io::BufWriter::new(std::io::stdout().lock());
            if events.len() == events.capacity() {
                let _ = writeln!(out, "frame_trace_truncated");
            }
            for (name, tick, value) in events {
                let _ = writeln!(out, "frame_trace {name} {tick} {value}");
            }
        }
    }
}

fn failure(error: windows::core::Error) -> String {
    let message = match error.code() {
        E_ACCESSDENIED | DXGI_ERROR_ACCESS_DENIED => tr((
            "Windows denied access during screen capture.",
            "Windows отказала в доступе при захвате экрана.",
        )),
        DXGI_ERROR_ACCESS_LOST | DXGI_ERROR_SESSION_DISCONNECTED => tr((
            "The display or desktop session changed. Select the area again.",
            "Изменился экран или сеанс рабочего стола. Выберите область заново.",
        )),
        DXGI_ERROR_NOT_FOUND | DXGI_ERROR_NOT_CURRENTLY_AVAILABLE => tr((
            "The selected display is unavailable for capture.",
            "Выбранный экран недоступен для записи.",
        )),
        DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET | DXGI_ERROR_DEVICE_HUNG => tr((
            "The graphics device stopped responding or was reset.",
            "Графическое устройство перестало отвечать или было перезапущено.",
        )),
        DXGI_ERROR_UNSUPPORTED | E_NOTIMPL => tr((
            "Screen recording is unavailable with this display configuration.",
            "Запись экрана недоступна с этой конфигурацией дисплеев.",
        )),
        DXGI_ERROR_WAIT_TIMEOUT => tr((
            "Timed out waiting for the first desktop frame.",
            "Время ожидания первого кадра рабочего стола истекло.",
        )),
        _ => tr((
            "Desktop capture failed. Check the display configuration and access.",
            "Не удалось записать экран. Проверьте конфигурацию дисплеев и права доступа.",
        )),
    };
    format!("{message} (0x{:08X})", error.code().0)
}

fn at(operation: &'static str) -> impl FnOnce(windows::core::Error) -> String {
    move |error| format!("{operation} · {}", failure(error))
}

// Only exhaustion of EnumAdapters1 proves that the requested LUID was absent.
// The same HRESULT from a later output or capture call has a different meaning.
fn adapter_failure(error: windows::core::Error) -> String {
    if error.code() != DXGI_ERROR_NOT_FOUND {
        return at("EnumAdapters1")(error);
    }
    let message = tr((
        "Desktop capture failed. Windows cannot find the graphics adapter for this display.",
        "Не удалось записать экран. Windows не удалось найти графический адаптер этого дисплея.",
    ));
    format!("{message} (0x{:08X})", error.code().0)
}

#[cfg(all(feature = "timing", test))]
fn trace_refresh(name: &[u16], wgc: bool) {
    use windows_sys::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW,
    };
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: name is NUL-terminated and the initialized output remains writable
    // for the duration of this synchronous call.
    let ok = name.contains(&0)
        && unsafe { EnumDisplaySettingsW(name.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } != 0;
    println!(
        "display_refresh_hz={:?} wgc={wgc}",
        ok.then_some(mode.dmDisplayFrequency)
    );
}

fn monitor_size(expected: Rect, actual: Rect) -> Native<windows::Graphics::SizeInt32> {
    if actual != expected {
        return Err(DXGI_ERROR_ACCESS_LOST.into());
    }
    // Desktop validation bounds each signed span to 32767 physical pixels.
    let [left, top, right, bottom] = expected;
    Ok(windows::Graphics::SizeInt32 {
        Width: right - left,
        Height: bottom - top,
    })
}

// An active display path can have a valid monitor without a duplication
// output. WGC takes that monitor directly, on the original adapter's device.
fn capture_monitor(bounds: Rect) -> Native<(HMONITOR, windows::Graphics::SizeInt32)> {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFOEXW, MonitorFromPoint},
    };
    let [x, y, ..] = bounds;
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: the recorder is PMv2. Borrow the monitor only on this thread.
    // The full sized descriptor is live and writable throughout the query.
    let monitor = unsafe {
        let h = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL);
        if h.is_null() || GetMonitorInfoW(h, std::ptr::from_mut(&mut info).cast()) == 0 {
            return Err(DXGI_ERROR_ACCESS_LOST.into());
        }
        HMONITOR(h)
    };
    let r = info.monitorInfo.rcMonitor;
    let size = monitor_size(bounds, [r.left, r.top, r.right, r.bottom])?;
    #[cfg(all(feature = "timing", test))]
    trace_refresh(&info.szDevice, true);
    Ok((monitor, size))
}

// A virtual display can have a valid source LUID but no DXGI outputs.
// Only an empty enumeration is eligible. A missing match on a nonempty
// adapter, a failed descriptor or a denied duplication stays an error.
fn enumerated<T>(index: u32, result: Native<T>) -> Native<Option<T>> {
    match result {
        Err(e) if index == 0 && e.code() == DXGI_ERROR_NOT_FOUND => Ok(None),
        other => other.map(Some),
    }
}

fn duplicate(
    adapter: &IDXGIAdapter1,
    device: &ID3D11Device,
    bounds: Rect,
    operation: &mut &'static str,
) -> Native<Option<Output>> {
    let mut index = 0;
    loop {
        *operation = "EnumOutputs";
        // SAFETY: adapter and outputs are held throughout enumeration.
        let Some(output) = enumerated(index, unsafe { adapter.EnumOutputs(index) })? else {
            return Ok(None);
        };
        *operation = "IDXGIOutput::GetDesc";
        // SAFETY: owned output, synchronous descriptor query.
        let desc = unsafe { output.GetDesc()? };
        let area = desc.DesktopCoordinates;
        if desc.AttachedToDesktop.as_bool()
            && [area.left, area.top, area.right, area.bottom] == bounds
        {
            #[cfg(all(feature = "timing", test))]
            trace_refresh(&desc.DeviceName, false);
            if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY {
                return Err(DXGI_ERROR_ACCESS_LOST.into());
            }
            let output: IDXGIOutput1 = output.cast()?;
            *operation = "DuplicateOutput";
            // SAFETY: the device was created on this output's adapter.
            return Ok(Some(Output::Duplicate(unsafe {
                output.DuplicateOutput(device)?
            })));
        }
        index += 1;
    }
}

fn intersection([x, y, r, b]: Rect, [l, t, u, v]: Rect) -> Option<Rect> {
    let (left, top, right, bottom) = (x.max(l), y.max(t), r.min(u), b.min(v));
    (left < right && top < bottom).then_some([left, top, right, bottom])
}

fn use_compositor(cursor: bool, rect: Rect, outputs: &[kirizen::windows::Output]) -> bool {
    use windows_sys::Win32::Devices::Display::DISPLAYCONFIG_ROTATION_IDENTITY;
    // Duplication returns unrotated surfaces. For a selection crossing a
    // rotated output use WGC throughout so only one backend draws the cursor.
    !cursor
        || outputs.iter().any(|o| {
            o.rotation != DISPLAYCONFIG_ROTATION_IDENTITY && intersection(rect, o.bounds).is_some()
        })
}

pub struct Grabber {
    parts: Vec<Part>,
    context: ID3D11DeviceContext,
    factory: IDXGIFactory1,
    rect: Rect,
    stride: usize,
    previous: Arc<Vec<u8>>,
    first: bool,
    pointer: Pointer,
    // Dropped after all sessions and pools, including on partial startup.
    compositor: Option<compositor::Device>,
    #[cfg(all(feature = "timing", test))]
    prefix: bool,
    #[cfg(all(feature = "timing", test))]
    trace: CaptureTrace,
}

#[cfg(all(feature = "timing", test))]
#[derive(Default, Debug)]
struct CaptureTrace {
    reads: u64,
    empty: u64,
    identical: u64,
    prefix_reads: u64,
    prefix_equal_bytes: u64,
    acquire_copy_us: u128,
    map_pack_us: u128,
}

#[cfg(all(feature = "timing", test))]
impl Drop for Grabber {
    fn drop(&mut self) {
        println!("{:?}", self.trace);
        for part in &self.parts {
            if matches!(part.output, Output::Duplicate(_)) {
                println!("dxgi_accumulated_frames={}", part.accumulated.get());
            }
        }
    }
}

struct Part {
    bounds: Rect,
    source: D3D11_BOX,
    offset: usize,
    stage: ID3D11Texture2D,
    output: Output,
    #[cfg(all(feature = "timing", test))]
    accumulated: std::cell::Cell<u64>,
}

enum Output {
    Duplicate(IDXGIOutputDuplication),
    Compositor(compositor::Session),
}

// Never restart a relative timeout after a retry, notification or descheduling.
// The initial acquisition shares one mandatory deadline across all outputs.
#[derive(Clone, Copy)]
enum FrameWait {
    First(Instant),
    Slot(Instant),
    Immediate,
}

impl FrameWait {
    fn new(first: bool, outputs: usize, until: Option<Instant>, now: Instant) -> Self {
        if first {
            Self::First(now + Duration::from_secs(2))
        } else if let (1, Some(end)) = (outputs, until) {
            Self::Slot(end)
        } else {
            // Never stack per-output waits across unrelated display clocks.
            Self::Immediate
        }
    }

    fn remaining(self, now: Instant) -> Duration {
        match self {
            Self::First(end) | Self::Slot(end) => end.saturating_duration_since(now),
            Self::Immediate => Duration::ZERO,
        }
    }

    fn can_retry(self, now: Instant) -> bool {
        matches!(self, Self::Slot(_)) && self.remaining(now) >= Duration::from_millis(1)
    }

    fn dxgi_ms(self, now: Instant) -> Native<u32> {
        let ms = self.remaining(now).as_millis() as u32;
        if ms == 0 && matches!(self, Self::First(_)) {
            return Err(DXGI_ERROR_WAIT_TIMEOUT.into());
        }
        Ok(ms)
    }
}

// The encoder may still be reading the old image. Only the last owner
// can recycle its storage. Empty reads never expose scratch to the writer.
fn commit_frame(previous: &mut Arc<Vec<u8>>, scratch: &mut Vec<u8>, changed: bool) {
    if changed {
        let next = Arc::new(std::mem::take(scratch));
        *scratch = Arc::into_inner(std::mem::replace(previous, next)).unwrap_or_default();
    }
}

// Experiment for a single, complete WGC image. Compare visible bytes only.
// On a mismatch, pack that row and the remaining suffix normally. This
// avoids a second pass over driver memory even for a last-row change.
#[cfg(all(feature = "timing", test))]
struct RowPrefix<'a> {
    cache: &'a [u8],
    bytes: usize,
}

#[cfg(all(feature = "timing", test))]
impl RowPrefix<'_> {
    fn skip(&mut self, start: usize, pixels: &[u8]) -> bool {
        if start != self.bytes || &self.cache[start..start + pixels.len()] != pixels {
            return false;
        }
        self.bytes += pixels.len();
        true
    }

    fn finish(&self, dst: &mut [u8]) {
        // After Unmap, restore the prefix from CPU memory only for changes.
        // An identical frame never commits the untouched scratch buffer.
        if self.bytes < dst.len() {
            dst[..self.bytes].copy_from_slice(&self.cache[..self.bytes]);
        }
    }
}

impl Grabber {
    pub fn new(
        desktop: &Desktop,
        rect: Rect,
        cursor: bool,
        high_rate: bool,
    ) -> Result<Self, String> {
        let [x, y, r, b] = rect;
        let (left, top) = desktop.origin();
        if x < left
            || y < top
            || r <= x
            || b <= y
            || r.abs_diff(left) > desktop.layout().width()
            || b.abs_diff(top) > desktop.layout().height()
        {
            return Err(failure(E_INVALIDARG.into()));
        }

        // SAFETY: typed factory and adapter references are owned on this thread.
        // The validated desktop has at least one path and a single adapter LUID.
        let factory: IDXGIFactory1 =
            unsafe { CreateDXGIFactory1() }.map_err(at("CreateDXGIFactory1"))?;
        let mut index = 0;
        let adapter = loop {
            // SAFETY: live factory, adapter and return-by-value descriptor.
            let adapter = unsafe { factory.EnumAdapters1(index) }.map_err(adapter_failure)?;
            // SAFETY: the retained adapter owns the interface during this query.
            let id = unsafe { adapter.GetDesc1() }
                .map_err(at("IDXGIAdapter1::GetDesc1"))?
                .AdapterLuid;
            if (i64::from(id.HighPart) << 32 | i64::from(id.LowPart))
                == desktop.outputs()[0].adapter
            {
                break adapter;
            }
            index += 1;
        };
        let mut operation = tr(("Capture buffer", "Буфер захвата"));
        Self::open(
            desktop,
            rect,
            cursor,
            high_rate,
            factory,
            &adapter,
            &mut operation,
        )
        .map_err(|error| at(operation)(error))
    }

    fn open(
        desktop: &Desktop,
        rect: Rect,
        cursor: bool,
        high_rate: bool,
        factory: IDXGIFactory1,
        adapter: &IDXGIAdapter1,
        operation: &mut &'static str,
    ) -> Native<Self> {
        let [x, y, r, b] = rect;
        let layout = Layout::packed(x.abs_diff(r), y.abs_diff(b)).map_err(|_| E_INVALIDARG)?;
        let mut previous = Vec::new();
        previous
            .try_reserve_exact(layout.byte_len())
            .map_err(|_| E_OUTOFMEMORY)?;
        previous.resize(layout.byte_len(), 0);

        let (mut device, mut context) = (None, None);
        *operation = "D3D11CreateDevice";
        // SAFETY: explicit adapter with UNKNOWN driver type, separate writable
        // slots receive owned COM references. Only this worker uses the context.
        unsafe {
            D3D11CreateDevice(
                adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device = device.ok_or(E_FAIL)?;
        let context = context.ok_or(E_FAIL)?;
        #[cfg(all(test, feature = "timing"))]
        let cursor_choice = cursor && std::env::var("KIRIZEN_FORCE_WGC").as_deref() != Ok("1");
        #[cfg(not(all(test, feature = "timing")))]
        let cursor_choice = cursor;
        let mut wrapper = if use_compositor(cursor_choice, rect, desktop.outputs()) {
            *operation = tr(("WGC device", "Устройство WGC"));
            Some(compositor::Device::open(&device, &context)?)
        } else {
            None
        };
        let mut parts = Vec::new();
        for path in desktop.outputs() {
            let Some([l, t, u, v]) = intersection(rect, path.bounds) else {
                continue;
            };
            let [a, c, ..] = path.bounds;
            let source = D3D11_BOX {
                left: l.abs_diff(a),
                top: t.abs_diff(c),
                front: 0,
                right: u.abs_diff(a),
                bottom: v.abs_diff(c),
                back: 1,
            };
            let desc = D3D11_TEXTURE2D_DESC {
                Width: u.abs_diff(l),
                Height: v.abs_diff(t),
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            };
            let mut stage = None;
            *operation = "CreateTexture2D";
            // SAFETY: writable output slot. The crop is fully overwritten
            // from a real present before the first CPU map.
            unsafe { device.CreateTexture2D(&desc, None, Some(&mut stage))? };
            let duplication = if wrapper.is_none() {
                duplicate(adapter, &device, path.bounds, operation)?
            } else {
                None
            };
            let output = if let Some(output) = duplication {
                output
            } else {
                let wrapper = match &mut wrapper {
                    Some(active) => active,
                    slot @ None if desktop.outputs().len() == 1 => {
                        *operation = tr(("WGC device", "Устройство WGC"));
                        slot.insert(compositor::Device::open(&device, &context)?)
                    }
                    None => return Err(DXGI_ERROR_NOT_FOUND.into()),
                };
                *operation = "GetMonitorInfoW";
                let (monitor, size) = capture_monitor(path.bounds)?;
                Output::Compositor(compositor::Session::start(
                    wrapper, monitor, size, cursor, high_rate, operation,
                )?)
            };
            parts.push(Part {
                bounds: path.bounds,
                source,
                offset: t.abs_diff(y) as usize * layout.stride() + l.abs_diff(x) as usize * 4,
                stage: stage.ok_or(E_FAIL)?,
                output,
                #[cfg(all(feature = "timing", test))]
                accumulated: std::cell::Cell::new(0),
            });
        }
        *operation = "QueryDisplayConfig";
        if kirizen::windows::discover().as_ref() != Ok(desktop) {
            return Err(DXGI_ERROR_ACCESS_LOST.into());
        }
        #[cfg(all(feature = "timing", test))]
        let prefix = high_rate
            && wrapper.is_some()
            && matches!(parts.as_slice(), [part] if part.offset == 0
                && (part.source.right - part.source.left) as usize * 4 == layout.stride()
                && (part.source.bottom - part.source.top) as usize * layout.stride() == previous.len())
            && std::env::var("KIRIZEN_SAMPLE").as_deref()
                == Ok("1920,1080,60,3,fixture,auto,moving8,full,prefix");
        Ok(Self {
            parts,
            context,
            factory,
            rect,
            stride: layout.stride(),
            previous: Arc::new(previous),
            first: true,
            pointer: Pointer::default(),
            compositor: wrapper,
            #[cfg(all(feature = "timing", test))]
            prefix,
            #[cfg(all(feature = "timing", test))]
            trace: CaptureTrace::default(),
        })
    }

    pub(super) fn single_output(&self) -> bool {
        self.parts.len() == 1
    }
    pub(super) fn single_compositor(&self) -> bool {
        self.parts.len() == 1 && self.compositor.is_some()
    }

    /// Return the immutable top-down image, sharing it on repeated reads.
    /// Scratch may be empty after a successful swap. Discard on any error.
    pub fn read(
        &mut self,
        dst: &mut Vec<u8>,
        until: Option<Instant>,
    ) -> Result<(bool, Arc<Vec<u8>>), String> {
        if dst.len() != self.previous.len() {
            return Err(failure(E_INVALIDARG.into()));
        }
        let wait = FrameWait::new(self.first, self.parts.len(), until, Instant::now());
        // A compositor notification can carry pixels identical to the last
        // frame. Allow one newer sample within the SAME slot budget. Never
        // poll or stack another full timeout on a static desktop.
        let changed = self.sample(dst, wait)?
            || (wait.can_retry(Instant::now()) && self.sample(dst, wait)?);
        if self.first && !changed {
            return Err(failure(DXGI_ERROR_WAIT_TIMEOUT.into()));
        }
        commit_frame(&mut self.previous, dst, changed);
        self.first = false;
        Ok((changed, Arc::clone(&self.previous)))
    }

    fn sample(&mut self, dst: &mut [u8], wait: FrameWait) -> Result<bool, String> {
        #[cfg(all(feature = "timing", test))]
        let start = Instant::now();
        #[cfg(all(feature = "timing", test))]
        timeline::mark(
            "attempt",
            if self.first {
                0
            } else {
                wait.remaining(start).as_micros() as u64
            },
        );
        let mut changed = false;
        for part in &self.parts {
            let mut operation = "Direct3D11CaptureFrame";
            changed |= part
                .acquire(&self.context, &mut self.pointer, wait, &mut operation)
                .map_err(|error| at(operation)(error))?;
        }
        // SAFETY: factory retained on this worker. Invalidate cached frames on loss.
        if !unsafe { self.factory.IsCurrent() }.as_bool() {
            return Err(failure(DXGI_ERROR_ACCESS_LOST.into()));
        }
        #[cfg(all(feature = "timing", test))]
        {
            self.trace.reads += 1;
            self.trace.acquire_copy_us += start.elapsed().as_micros();
            self.trace.empty += u64::from(!changed);
        }
        if !changed {
            #[cfg(all(feature = "timing", test))]
            timeline::mark("empty", 0);
            return Ok(false);
        }
        #[cfg(all(feature = "timing", test))]
        let start = Instant::now();
        #[cfg(all(feature = "timing", test))]
        let mut prefix = (self.prefix && !self.first).then_some(RowPrefix {
            cache: &self.previous,
            bytes: 0,
        });
        for part in &self.parts {
            part.pack(
                &self.context,
                self.stride,
                dst,
                #[cfg(all(feature = "timing", test))]
                prefix.as_mut(),
            )
            .map_err(at("ID3D11DeviceContext::Map"))?;
        }
        #[cfg(all(feature = "timing", test))]
        {
            self.trace.map_pack_us += start.elapsed().as_micros();
        }
        if self.compositor.is_none() {
            self.pointer
                .draw(self.rect, self.stride, dst)
                .map_err(at("DXGI_OUTDUPL_POINTER_SHAPE_INFO"))?;
        }
        #[cfg(not(all(feature = "timing", test)))]
        let fresh = self.first || self.previous.as_slice() != dst;
        #[cfg(all(feature = "timing", test))]
        let fresh = if let Some(p) = prefix {
            self.trace.prefix_reads += 1;
            self.trace.prefix_equal_bytes += p.bytes as u64;
            p.bytes != dst.len()
        } else {
            self.first || self.previous.as_slice() != dst
        };
        #[cfg(all(feature = "timing", test))]
        if !fresh {
            self.trace.identical += 1;
            timeline::mark("identical", 0);
        }
        Ok(fresh)
    }
}

/// Called only after AcquireNextFrame succeeds. ProtectedContentMaskedOut
/// describes the image DXGI has already filtered for this whole output.
/// Preserve that exact surface, masks included. Never try another source.
/// A pointer-only event supplies no replacement desktop image.
fn process_present(
    info: &DXGI_OUTDUPL_FRAME_INFO,
    copy_surface: impl FnOnce() -> Native<()>,
) -> Native<bool> {
    if info.LastPresentTime == 0 {
        return Ok(info.LastMouseUpdateTime != 0 || info.PointerShapeBufferSize != 0);
    }
    copy_surface()?;
    Ok(true)
}

impl Part {
    fn copy(&self, context: &ID3D11DeviceContext, image: &ID3D11Texture2D) -> Native<()> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: live acquired texture and writable descriptor on this thread.
        unsafe { image.GetDesc(&mut desc) };
        let [x, y, r, b] = self.bounds;
        if desc.Width != x.abs_diff(r)
            || desc.Height != y.abs_diff(b)
            || desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
            || desc.SampleDesc.Count != 1
            || desc.MipLevels != 1
            || desc.ArraySize != 1
        {
            return Err(DXGI_ERROR_ACCESS_LOST.into());
        }
        // SAFETY: same device and format. The checked output intersection
        // fits this texture and exactly covers staging subresource zero.
        // Submit before ReleaseFrame. Only the private stage is mapped later.
        unsafe {
            context.CopySubresourceRegion(&self.stage, 0, 0, 0, 0, image, 0, Some(&self.source));
        }
        #[cfg(all(feature = "timing", test))]
        timeline::mark("submitted", 0);
        Ok(())
    }

    fn acquire(
        &self,
        context: &ID3D11DeviceContext,
        pointer: &mut Pointer,
        wait: FrameWait,
        operation: &mut &'static str,
    ) -> Native<bool> {
        let duplication = match &self.output {
            Output::Compositor(session) => {
                return session.read(wait, |image| self.copy(context, image));
            }
            Output::Duplicate(duplication) => duplication,
        };
        let first = matches!(wait, FrameWait::First(_));
        loop {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource = None;
            *operation = "AcquireNextFrame";
            let ms = wait.dxgi_ms(Instant::now())?;
            // SAFETY: exclusive worker, no frame outstanding, writable result slots.
            if let Err(e) = unsafe { duplication.AcquireNextFrame(ms, &mut info, &mut resource) } {
                return if !first && e.code() == DXGI_ERROR_WAIT_TIMEOUT {
                    Ok(false)
                } else {
                    Err(e)
                };
            }
            let result = (|| -> Native<bool> {
                #[cfg(all(feature = "timing", test))]
                timeline::mark("dxgi", info.LastPresentTime.max(0) as u64);
                *operation = "GetFramePointerShape";
                pointer.update(duplication, self.bounds, &info)?;
                process_present(&info, || {
                    #[cfg(all(feature = "timing", test))]
                    self.accumulated
                        .set(self.accumulated.get() + u64::from(info.AccumulatedFrames));
                    *operation = "ID3D11Texture2D";
                    let image: ID3D11Texture2D = resource.as_ref().ok_or(E_FAIL)?.cast()?;
                    self.copy(context, &image)
                })
            })();
            drop(resource);
            // SAFETY: exactly one matching acquire. All fallible uses of the
            // surface above finish before releasing, including error paths.
            if let Err(error) = unsafe { duplication.ReleaseFrame() } {
                *operation = "ReleaseFrame";
                return Err(error);
            }
            let changed = result?;
            if !first || info.LastPresentTime != 0 {
                return Ok(changed);
            }
        }
    }

    fn pack(
        &self,
        context: &ID3D11DeviceContext,
        stride: usize,
        dst: &mut [u8],
        #[cfg(all(feature = "timing", test))] mut prefix: Option<&mut RowPrefix<'_>>,
    ) -> Native<()> {
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        #[cfg(all(feature = "timing", test))]
        timeline::mark("map", 0);
        // SAFETY: exclusive context, CPU-readable stage. Map synchronizes the
        // submitted copy, and a timeout leaves the last completed crop intact.
        unsafe { context.Map(&self.stage, 0, D3D11_MAP_READ, 0, Some(&mut map))? };
        #[cfg(all(feature = "timing", test))]
        timeline::mark("mapped", 0);
        let pitch = map.RowPitch as usize;
        let row = (self.source.right - self.source.left) as usize * 4;
        let rows = (self.source.bottom - self.source.top) as usize;
        let valid = !map.pData.is_null() && pitch >= row;
        if valid {
            for y in 0..rows {
                let start = self.offset + y * stride;
                // SAFETY: descriptor guarantees rows of at least row bytes.
                // Borrow only copied pixels, excluding pitch padding, until Unmap.
                let pixels = unsafe {
                    std::slice::from_raw_parts(map.pData.cast::<u8>().add(y * pitch), row)
                };
                #[cfg(all(feature = "timing", test))]
                if prefix.as_mut().is_some_and(|p| p.skip(start, pixels)) {
                    continue;
                }
                dst[start..start + row].copy_from_slice(pixels);
            }
        }
        // SAFETY: successful Map, all temporary slices expired on this thread.
        unsafe { context.Unmap(&self.stage, 0) };
        #[cfg(all(feature = "timing", test))]
        if valid && let Some(prefix) = prefix {
            prefix.finish(dst);
        }
        #[cfg(all(feature = "timing", test))]
        timeline::mark("packed", 0);
        if valid { Ok(()) } else { Err(E_FAIL.into()) }
    }
}

#[derive(Default)]
struct Pointer {
    time: i64,
    owner: Option<Rect>,
    position: Option<[i32; 2]>,
    shape: DXGI_OUTDUPL_POINTER_SHAPE_INFO,
    bytes: Vec<u8>,
}

impl Pointer {
    // Return whether this output can also supply a replacement shape.
    fn update_position(&mut self, bounds: Rect, info: &DXGI_OUTDUPL_FRAME_INFO) -> bool {
        let time = info.LastMouseUpdateTime;
        if time == 0 {
            return self.owner.is_none_or(|o| o == bounds);
        }
        self.move_to(bounds, time, info.PointerPosition)
    }

    fn update(
        &mut self,
        duplication: &IDXGIOutputDuplication,
        bounds: Rect,
        info: &DXGI_OUTDUPL_FRAME_INFO,
    ) -> Native<()> {
        let current = self.update_position(bounds, info);
        let len = info.PointerShapeBufferSize as usize;
        if !current || len == 0 {
            return Ok(());
        }
        if len > 1024 * 1024 {
            return Err(E_INVALIDARG.into());
        }
        self.bytes
            .try_reserve_exact(len.saturating_sub(self.bytes.len()))
            .map_err(|_| E_OUTOFMEMORY)?;
        self.bytes.resize(len, 0);
        let mut used = 0;
        // SAFETY: this worker owns a live acquisition. Slots are distinct and
        // writable. The byte allocation covers the advertised buffer exactly.
        unsafe {
            duplication.GetFramePointerShape(
                info.PointerShapeBufferSize,
                self.bytes.as_mut_ptr().cast(),
                &mut used,
                &mut self.shape,
            )?;
        }
        if used as usize > len {
            return Err(E_FAIL.into());
        }
        self.bytes.truncate(used as usize);
        Ok(())
    }

    fn move_to(&mut self, bounds: Rect, time: i64, pos: DXGI_OUTDUPL_POINTER_POSITION) -> bool {
        // Only the owning output can hide the pointer. A late notification
        // from the previous monitor must not erase a newer visible pointer.
        let visible = pos.Visible.as_bool();
        if time <= 0 || time < self.time || (!visible && self.owner.is_some_and(|o| o != bounds)) {
            return false;
        }
        if visible {
            // DXGI already supplies the shape's top-left, relative to the output.
            // HotSpot describes the click position and is not subtracted again.
            self.position = Some([
                bounds[0].saturating_add(pos.Position.x),
                bounds[1].saturating_add(pos.Position.y),
            ]);
            self.owner = Some(bounds);
            self.time = time;
        } else if self.owner == Some(bounds) {
            self.position = None;
            self.owner = None;
            self.time = time;
        }
        true
    }

    fn draw(&self, rect: Rect, stride: usize, dst: &mut [u8]) -> Native<()> {
        let Some([px, py]) = self.position else {
            return Ok(());
        };
        let s = &self.shape;
        let kind = DXGI_OUTDUPL_POINTER_SHAPE_TYPE(s.Type as i32);
        let mono = kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME;
        let masked = kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR;
        let pitch = s.Pitch as usize;
        let width = s.Width as usize;
        let height = s.Height as usize;
        let row = if mono { width.div_ceil(8) } else { width * 4 };
        if (!mono && !masked && kind != DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR)
            || width == 0
            || height == 0
            || (mono && !height.is_multiple_of(2))
            || pitch < row
            || height * pitch > self.bytes.len()
        {
            return Err(E_INVALIDARG.into());
        }
        let h = if mono { height / 2 } else { height };
        let area = [
            px,
            py,
            px.saturating_add_unsigned(s.Width),
            py.saturating_add_unsigned(h as u32),
        ];
        let Some([left, top, right, bottom]) = intersection(rect, area) else {
            return Ok(());
        };
        for y in top..bottom {
            let line = y.abs_diff(py) as usize * pitch;
            let out = y.abs_diff(rect[1]) as usize * stride;
            for x in left..right {
                let col = x.abs_diff(px) as usize;
                let i = out + x.abs_diff(rect[0]) as usize * 4;
                let pixel = &mut dst[i..i + 3];
                if mono {
                    // Packed AND mask on top, XOR mask below. MSB first.
                    let bit = 0x80 >> (col % 8);
                    let byte = line + col / 8;
                    let and = self.bytes[byte] & bit != 0;
                    let xor = self.bytes[byte + h * pitch] & bit != 0;
                    for c in pixel {
                        if !and {
                            *c = 0;
                        }
                        if xor {
                            *c = !*c;
                        }
                    }
                } else {
                    let offset = line + col * 4;
                    let src = &self.bytes[offset..offset + 4];
                    let alpha = u32::from(src[3]);
                    for (c, &v) in pixel.iter_mut().zip(src) {
                        *c = if masked {
                            if alpha == 0 { v } else { *c ^ v }
                        } else {
                            ((alpha * u32::from(v) + (255 - alpha) * u32::from(*c) + 127) / 255)
                                as u8
                        };
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::POINT;

    #[cfg(feature = "timing")]
    fn pack_fixture(
        source: &[u8],
        pitch: usize,
        row: usize,
        cache: &[u8],
        dst: &mut [u8],
        trial: bool,
    ) -> bool {
        let mut prefix = trial.then_some(RowPrefix { cache, bytes: 0 });
        for (y, line) in source.chunks_exact(pitch).enumerate() {
            let start = y * row;
            let pixels = &line[..row];
            if prefix.as_mut().is_some_and(|p| p.skip(start, pixels)) {
                continue;
            }
            dst[start..start + row].copy_from_slice(pixels);
        }
        if let Some(p) = prefix {
            p.finish(dst);
            p.bytes != dst.len()
        } else {
            cache != dst
        }
    }

    #[cfg(feature = "timing")]
    #[test]
    fn prefix_compares_all_channels_and_ignores_only_padding() {
        let previous: Vec<u8> = (0..60).collect();
        for pitch in [12, 17] {
            for changed in std::iter::once(None).chain((0..previous.len()).map(Some)) {
                let mut expected = previous.clone();
                if let Some(i) = changed {
                    expected[i] ^= 128;
                }
                let mut source = vec![255; 5 * pitch];
                for (line, pixels) in source
                    .chunks_exact_mut(pitch)
                    .zip(expected.as_chunks::<12>().0)
                {
                    line[..12].copy_from_slice(pixels);
                }
                for trial in [false, true] {
                    let mut scratch = vec![99; 60];
                    let fresh = pack_fixture(&source, pitch, 12, &previous, &mut scratch, trial);
                    assert_eq!(fresh, changed.is_some());
                    assert_eq!(if fresh { &scratch } else { &previous }, &expected);
                    if trial && !fresh {
                        assert_eq!(scratch, [99; 60]);
                    }
                }
            }
        }
    }

    #[cfg(feature = "timing")]
    #[test]
    #[ignore = "prebuilt CPU row comparison, no screen, GPU or encoder"]
    fn prefix_handoff_1080p() {
        use std::hint::black_box;
        // CPU memory only. This cannot model driver row reads, Map/Unmap
        // latency, surface arrival, retries, or the cost of a busy encoder.
        const ROW: usize = 1920 * 4;
        const SIZE: usize = ROW * 1080;
        let cache = vec![37u8; SIZE];
        let mut scratch = vec![0; SIZE];
        for pitch in [ROW, ROW + 256] {
            for (name, change) in [
                ("first", Some(0)),
                ("last", Some(SIZE - 1)),
                ("identical", None),
            ] {
                let mut expected = cache.clone();
                if let Some(index) = change {
                    expected[index] ^= 1;
                }
                let mut source = vec![91; pitch * 1080];
                for (line, pixels) in source
                    .chunks_exact_mut(pitch)
                    .zip(expected.as_chunks::<ROW>().0)
                {
                    line[..ROW].copy_from_slice(pixels);
                }
                for trial in [false, true, true, false] {
                    let mut samples = Vec::new();
                    for i in 0..34 {
                        scratch.fill(0);
                        let start = Instant::now();
                        let fresh = pack_fixture(
                            black_box(&source),
                            pitch,
                            ROW,
                            black_box(&cache),
                            black_box(&mut scratch),
                            black_box(trial),
                        );
                        black_box(&scratch);
                        let elapsed = start.elapsed().as_nanos();
                        assert_eq!(fresh, change.is_some());
                        assert!((if fresh { &scratch } else { &cache }) == &expected);
                        if i >= 4 {
                            samples.push(elapsed);
                        }
                    }
                    let mut sorted = samples.clone();
                    sorted.sort_unstable();
                    println!(
                        "prefix={trial} case={name} pitch={pitch} p50_ns={} p95_ns={} pack_compare_ns={samples:?}",
                        sorted[14].midpoint(sorted[15]),
                        sorted[28],
                    );
                }
            }
        }
    }

    #[cfg(feature = "timing")]
    #[test]
    #[ignore = "prebuilt release cache comparison, no screen or encoder"]
    fn cache_handoff_1080p() {
        use std::hint::black_box;
        // Same immutable input, same packed scratch and synchronous reader.
        // Measure packing plus cache handoff, never interpret as capture FPS.
        const SIZE: usize = 1920 * 1080 * 4;
        let mut source = vec![37u8; SIZE];
        let mut scratch = vec![0; SIZE];
        let mut previous = Arc::new(vec![0; SIZE]);
        for shared in [false, true, true, false] {
            let mut times = Vec::new();
            for id in 1..=104u8 {
                source[0] = id;
                let start = Instant::now();
                scratch.copy_from_slice(black_box(&source));
                assert_ne!(previous[0], scratch[0]);
                let packet = if shared {
                    commit_frame(&mut previous, &mut scratch, true);
                    previous.clone()
                } else {
                    Arc::get_mut(&mut previous)
                        .unwrap()
                        .copy_from_slice(&scratch);
                    Arc::new(std::mem::take(&mut scratch))
                };
                black_box(packet.as_slice());
                let elapsed = start.elapsed().as_nanos();
                assert_eq!(&*packet, &source);
                assert_eq!(&*previous, &source);
                if let Some(reclaimed) = Arc::into_inner(packet) {
                    scratch = reclaimed;
                }
                if id > 4 {
                    times.push(elapsed);
                }
            }
            println!("shared={shared} pack_handoff_ns={times:?}");
        }
    }

    #[test]
    fn repeated_and_held_packets_never_alias_writable_scratch() {
        let mut cache = Arc::new(vec![0; 8]);
        let mut scratch = vec![1; 8];
        let original = scratch.as_ptr();
        commit_frame(&mut cache, &mut scratch, true);
        assert_eq!(cache.as_ptr(), original);
        let held = Arc::clone(&cache);
        scratch.fill(9);
        commit_frame(&mut cache, &mut scratch, false);
        assert!(Arc::ptr_eq(&cache, &held));
        assert_eq!(&**cache, &[1; 8]);
        let repeated = Arc::clone(&cache);
        commit_frame(&mut cache, &mut scratch, true);
        assert!(scratch.is_empty());
        assert!(Arc::into_inner(repeated).is_none());
        assert_eq!(&**cache, &[9; 8]);
        let old = Arc::into_inner(held).unwrap();
        assert_eq!(old.as_ptr(), original);
        assert_eq!(old, [1; 8]);
        // A pending packet outlives even session teardown on pause.
        let last = Arc::clone(&cache);
        drop(cache);
        assert_eq!(Arc::into_inner(last).unwrap(), [9; 8]);
    }

    #[test]
    fn a_late_wait_or_retry_spends_only_the_remaining_slot() {
        let due = Instant::now();
        let at = |us| due + Duration::from_micros(us);
        let wait = FrameWait::new(false, 1, Some(at(8_000)), at(2_000));
        assert_eq!(wait.dxgi_ms(at(2_000)).unwrap(), 6);
        assert!(wait.can_retry(at(7_000)));
        assert!(!wait.can_retry(at(7_001)));
        // A preemption after retry admission leaves a fractional wait for
        // WGC. DXGI accepts only whole milliseconds and must round down.
        assert_eq!(wait.remaining(at(7_500)), Duration::from_micros(500));
        assert_eq!(wait.dxgi_ms(at(7_500)).unwrap(), 0);
        assert_eq!(wait.remaining(at(8_000)), Duration::ZERO);
        assert_eq!(wait.remaining(at(12_000)), Duration::ZERO);
        assert_eq!(wait.dxgi_ms(at(12_000)).unwrap(), 0);
    }

    #[test]
    fn only_first_acquisition_waits_across_outputs() {
        let now = Instant::now();
        let grace = Some(now + Duration::from_millis(8));
        for wait in [
            FrameWait::new(false, 2, grace, now),
            FrameWait::new(false, 1, None, now),
        ] {
            assert!(!wait.can_retry(now));
            assert_eq!(wait.remaining(now), Duration::ZERO);
            assert_eq!(wait.dxgi_ms(now).unwrap(), 0);
        }
        let first = FrameWait::new(true, 2, grace, now);
        assert!(!first.can_retry(now));
        assert_eq!(first.remaining(now), Duration::from_secs(2));
        let second_output = now + Duration::from_millis(1_750);
        assert_eq!(first.dxgi_ms(second_output).unwrap(), 250);
        assert_eq!(
            first
                .dxgi_ms(now + Duration::from_secs(2))
                .unwrap_err()
                .code(),
            DXGI_ERROR_WAIT_TIMEOUT
        );
    }

    #[test]
    fn compositor_monitor_requires_the_selected_signed_bounds() {
        let expected = [-1920, -180, 0, 900];
        let size = monitor_size(expected, expected).unwrap();
        assert_eq!((size.Width, size.Height), (1920, 1080));
        for changed in [
            [0, -180, 1920, 900],  // same dimensions on another display
            [-1920, -180, 0, 899], // extent changed
            [-1600, 0, -320, 720], // selected subregion instead of monitor
        ] {
            assert_eq!(
                monitor_size(expected, changed).unwrap_err().code(),
                DXGI_ERROR_ACCESS_LOST
            );
        }
    }

    #[test]
    fn missing_adapter_is_distinct_from_denial_or_missing_output() {
        assert_ne!(
            adapter_failure(DXGI_ERROR_NOT_FOUND.into()),
            failure(DXGI_ERROR_NOT_FOUND.into())
        );
        for code in [E_ACCESSDENIED, DXGI_ERROR_ACCESS_LOST, E_FAIL] {
            assert_eq!(
                adapter_failure(code.into()),
                at("EnumAdapters1")(code.into())
            );
        }
    }

    #[test]
    fn access_denial_keeps_its_operation_without_diagnosing_content() {
        let start = at("DuplicateOutput")(E_ACCESSDENIED.into());
        let read = at("AcquireNextFrame")(E_ACCESSDENIED.into());
        assert!(start.starts_with("DuplicateOutput"));
        assert!(read.starts_with("AcquireNextFrame"));
        assert!(read.ends_with("(0x80070005)"));
        assert!(!read.contains("protected") && !read.contains("защищён"));
        assert!(
            at("CreateForMonitor")(DXGI_ERROR_NOT_FOUND.into()).contains(tr((
                "The selected display is unavailable for capture.",
                "Выбранный экран недоступен для записи."
            )))
        );
    }

    #[test]
    fn masked_present_keeps_the_os_surface_and_propagates_real_denials() {
        let mut info = DXGI_OUTDUPL_FRAME_INFO {
            ProtectedContentMaskedOut: true.into(),
            LastPresentTime: 123,
            ..Default::default()
        };
        let mut destination = [255; 4];
        assert!(
            process_present(&info, || {
                destination.copy_from_slice(&[0, 0, 42, 0]);
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(destination, [0, 0, 42, 0]);
        let denial = process_present(&info, || Err(E_ACCESSDENIED.into())).unwrap_err();
        assert_eq!(denial.code(), E_ACCESSDENIED);
        info.LastPresentTime = 0;
        info.LastMouseUpdateTime = 456;
        assert!(process_present(&info, || panic!("pointer only")).unwrap());
    }

    #[test]
    fn only_empty_output_enumeration_allows_monitor_capture() {
        assert_eq!(enumerated(0, Ok(42)).unwrap(), Some(42));
        let missing = || Err::<(), _>(DXGI_ERROR_NOT_FOUND.into());
        assert!(enumerated(0, missing()).unwrap().is_none());
        assert_eq!(
            enumerated(1, missing()).unwrap_err().code(),
            DXGI_ERROR_NOT_FOUND
        );
        for code in [E_ACCESSDENIED, DXGI_ERROR_ACCESS_LOST, E_FAIL] {
            assert_eq!(
                enumerated::<()>(0, Err(code.into())).unwrap_err().code(),
                code
            );
        }
    }

    #[test]
    fn cursor_exclusion_or_any_rotated_intersection_uses_one_compositor() {
        use windows_sys::Win32::Devices::Display::*;
        let panel = |rotation, bounds| kirizen::windows::Output {
            adapter: 0,
            source_id: 0,
            target_id: 0,
            hdr: false,
            rotation,
            bounds,
        };
        for rotation in [
            DISPLAYCONFIG_ROTATION_ROTATE90,
            DISPLAYCONFIG_ROTATION_ROTATE180,
            DISPLAYCONFIG_ROTATION_ROTATE270,
        ] {
            let outputs = [
                panel(rotation, [-90, 0, 0, 160]),
                panel(DISPLAYCONFIG_ROTATION_IDENTITY, [0, 0, 160, 90]),
            ];
            assert!(use_compositor(true, [-1, 0, 40, 35], &outputs));
            assert!(use_compositor(false, [0, 0, 40, 35], &outputs));
            assert!(!use_compositor(true, [0, 0, 40, 35], &outputs));
        }
    }

    #[test]
    fn signed_crop_has_no_seam_overlap() {
        let crop = [-5, -2, 8, 3];
        assert_eq!(intersection(crop, [-100, -20, 0, 40]), Some([-5, -2, 0, 3]));
        assert_eq!(intersection(crop, [0, -20, 100, 40]), Some([0, -2, 8, 3]));
        assert_eq!(intersection(crop, [8, -20, 100, 40]), None);
    }

    #[test]
    fn moving_pointer_uses_output_origin_and_ignores_stale_hides() {
        let left = [-100, -20, 0, 40];
        let right = [0, -20, 100, 40];
        let mut p = Pointer::default();
        let pos = DXGI_OUTDUPL_POINTER_POSITION {
            Visible: true.into(),
            Position: POINT { x: 98, y: 21 },
        };
        assert!(p.move_to(left, 9, pos));
        assert_eq!(p.position, Some([-2, 1]));
        assert!(p.move_to(right, 10, pos));
        assert!(!p.move_to(left, 11, Default::default()));
        assert!(!p.move_to(left, 9, pos));
        assert_eq!(p.position, Some([98, 1]));
        assert!(p.move_to(right, 12, Default::default()));
        assert_eq!(p.position, None);
    }

    #[test]
    fn shape_only_updates_do_not_move_or_replace_another_outputs_pointer() {
        let left = [-100, -20, 0, 40];
        let right = [0, -20, 100, 40];
        let mut p = Pointer::default();
        let visible = DXGI_OUTDUPL_POINTER_POSITION {
            Visible: true.into(),
            Position: POINT { x: 98, y: 0 },
        };
        assert!(p.move_to(left, 9, visible));
        let mut update = DXGI_OUTDUPL_FRAME_INFO {
            PointerShapeBufferSize: 64,
            ..Default::default()
        };
        assert!(!p.update_position(right, &update));
        assert!(p.update_position(left, &update));
        update.LastMouseUpdateTime = 8;
        assert!(!p.update_position(left, &update));
        assert_eq!(p.position, Some([-2, -20]));
        assert_eq!(p.time, 9);
    }

    #[test]
    fn clipped_color_shape_ignores_hotspot_and_padding() {
        let mut pointer = Pointer {
            position: Some([-2, 0]),
            shape: DXGI_OUTDUPL_POINTER_SHAPE_INFO {
                Type: DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR.0 as u32,
                Width: 2,
                Height: 1,
                Pitch: 12,
                HotSpot: POINT { x: 1, y: 0 },
            },
            bytes: vec![0, 0, 0, 255, 255, 100, 0, 128, 1, 2, 3, 4],
            ..Default::default()
        };
        let mut dst = [0, 0, 255, 17];
        pointer.draw([-1, 0, 0, 1], 4, &mut dst).unwrap();
        assert_eq!(dst, [128, 50, 127, 17]);
        pointer.bytes.pop();
        assert!(pointer.draw([-1, 0, 0, 1], 4, &mut dst).is_err());
    }

    #[test]
    fn monochrome_and_masked_color_preserve_reserved_channel() {
        let mut pointer = Pointer {
            position: Some([0, 0]),
            shape: DXGI_OUTDUPL_POINTER_SHAPE_INFO {
                Type: DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME.0 as u32,
                Width: 4,
                Height: 2,
                Pitch: 1,
                ..Default::default()
            },
            bytes: vec![0b00110000, 0b01010000],
            ..Default::default()
        };
        let mut dst = [42; 16];
        pointer.draw([0, 0, 4, 1], 16, &mut dst).unwrap();
        assert_eq!(
            dst,
            [
                0, 0, 0, 42, 255, 255, 255, 42, 42, 42, 42, 42, 213, 213, 213, 42
            ]
        );
        pointer.shape.Type = DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR.0 as u32;
        pointer.shape.Width = 2;
        pointer.shape.Height = 1;
        pointer.shape.Pitch = 8;
        pointer.bytes = vec![1, 2, 3, 0, 255, 0, 255, 255];
        pointer.draw([0, 0, 4, 1], 16, &mut dst).unwrap();
        assert_eq!(&dst[..8], &[1, 2, 3, 42, 0, 255, 0, 42]);
    }
}
