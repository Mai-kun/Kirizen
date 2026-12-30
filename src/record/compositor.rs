//! Request oriented frames and the exact cursor mode on each monitor.
//! Never remove pixels, disable the OS border or retry a denied request.
use super::FrameWait;
#[cfg(all(feature = "timing", test))]
use super::timeline;
#[cfg(all(feature = "timing", test))]
use std::sync::atomic::AtomicU64;
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::null,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{E_FAIL, E_NOTIMPL},
        Graphics::{
            Direct3D11::{ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D},
            Dxgi::{DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT, IDXGIDevice},
            Gdi::HMONITOR,
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
        },
    },
    core::{IInspectable, Interface, Result, factory},
};
use windows_sys::Win32::{
    Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::{
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CancelWaitableTimer, CreateEventW,
        CreateWaitableTimerExW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent, SetWaitableTimer,
        TIMER_MODIFY_STATE, WaitForMultipleObjects, WaitForSingleObject,
    },
};

pub(super) struct Device {
    direct: IDirect3DDevice,
}

impl Device {
    pub(super) fn open(device: &ID3D11Device, context: &ID3D11DeviceContext) -> Result<Self> {
        // The acquisition MTA spans every pause and device recreation.
        if !GraphicsCaptureSession::IsSupported()? {
            return Err(E_NOTIMPL.into());
        }
        let mt: ID3D11Multithread = context.cast()?;
        // SAFETY: enable serialization before sharing the same live D3D11
        // device with the capture pools, then verify the effective setting.
        unsafe {
            let _ = mt.SetMultithreadProtected(true);
            if !mt.GetMultithreadProtected().as_bool() {
                return Err(E_FAIL.into());
            }
        }
        let dxgi: IDXGIDevice = device.cast()?;
        // SAFETY: the returned wrapper retains the live device by COM reference.
        let direct = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
        Ok(Self { direct })
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = self.direct.Close();
    }
}

// Written only by the acquisition thread. The signal itself is shared with
// WinRT callbacks, which never read or update these counters.
#[cfg(all(feature = "timing", test))]
#[derive(Default)]
struct SlotOutcomes {
    pending: AtomicU64,
    event: AtomicU64,
    timer: AtomicU64,
    timeout: AtomicU64,
    fallback_event: AtomicU64,
    fallback_timeout: AtomicU64,
    stale: AtomicU64,
    final_attempts: AtomicU64,
    final_frames: AtomicU64,
}

#[cfg(all(feature = "timing", test))]
impl SlotOutcomes {
    fn observed(&self, armed: bool, status: u32) {
        let count = match (armed, status) {
            (true, WAIT_OBJECT_0) => &self.event,
            (true, 1) => &self.timer,
            (true, WAIT_TIMEOUT) => &self.timeout,
            (false, WAIT_OBJECT_0) => &self.fallback_event,
            (false, WAIT_TIMEOUT) => &self.fallback_timeout,
            _ => return, // A failed wait aborts capture.
        };
        count.fetch_add(1, Ordering::Relaxed);
    }

    fn expirations(&self) -> u64 {
        self.timer.load(Ordering::Relaxed)
            + self.timeout.load(Ordering::Relaxed)
            + self.fallback_timeout.load(Ordering::Relaxed)
    }

    fn before_wait(&self, enabled: bool, wait: FrameWait) -> Option<u64> {
        (enabled && matches!(wait, FrameWait::Slot(_))).then(|| self.expirations())
    }

    // Only this thread records wait outcomes. A new expiration distinguishes
    // a completed kernel wait from a slot already exhausted at entry. Probe
    // once without waiting in case the callback lagged behind its surface.
    fn final_frame<T>(
        &self,
        before: Option<u64>,
        poll: impl FnOnce() -> Result<T>,
    ) -> Result<Option<T>> {
        if before.is_none_or(|prior| prior == self.expirations()) {
            return Ok(None);
        }
        self.final_attempts.fetch_add(1, Ordering::Relaxed);
        match poll() {
            Ok(frame) => {
                // This counts surfaces only. The normal cache comparison
                // and independent decoder still determine distinct frames.
                self.final_frames.fetch_add(1, Ordering::Relaxed);
                Ok(Some(frame))
            }
            Err(e) if e.code().is_ok() => Ok(None),
            Err(e) => Err(e),
        }
    }
}

// An auto-reset event coalesces callbacks like the former one-slot channel.
// Only the acquisition thread arms the private one-shot timer. No process
// timer-resolution change, polling loop or periodic wake on an idle desktop.
struct FrameSignal {
    event: OwnedHandle,
    timer: Option<OwnedHandle>,
    #[cfg(all(feature = "timing", test))]
    armed: std::sync::atomic::AtomicU64,
    #[cfg(all(feature = "timing", test))]
    fallback: std::sync::atomic::AtomicU64,
    #[cfg(all(feature = "timing", test))]
    outcomes: SlotOutcomes,
}

impl FrameSignal {
    fn new(high_rate: bool) -> Result<Self> {
        // SAFETY: unnamed, non-inheritable kernel objects with no callback
        // data. Transfer every successful handle to exactly one owner.
        unsafe {
            let event = CreateEventW(null(), 0, 0, null());
            if event.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            let event = OwnedHandle::from_raw_handle(event);
            let timer = if high_rate {
                let raw = CreateWaitableTimerExW(
                    null(),
                    null(),
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    SYNCHRONIZATION_SYNCHRONIZE | TIMER_MODIFY_STATE,
                );
                (!raw.is_null()).then(|| OwnedHandle::from_raw_handle(raw))
            } else {
                None
            };
            Ok(Self {
                event,
                timer,
                #[cfg(all(feature = "timing", test))]
                armed: Default::default(),
                #[cfg(all(feature = "timing", test))]
                fallback: Default::default(),
                #[cfg(all(feature = "timing", test))]
                outcomes: Default::default(),
            })
        }
    }

    fn notify(&self) -> Result<()> {
        // SAFETY: the callback retains the event owner through this call.
        if unsafe { SetEvent(self.event.as_raw_handle()) } == 0 {
            return Err(windows::core::Error::from_thread());
        }
        Ok(())
    }

    fn wait(&self, budget: FrameWait) -> Result<bool> {
        self.wait_inner(budget, true)
    }

    fn wait_inner(&self, budget: FrameWait, check_pending: bool) -> Result<bool> {
        let mut left = budget.remaining(Instant::now());
        if left.is_zero() {
            return Ok(false);
        }
        let event = self.event.as_raw_handle();
        // SAFETY: both handles stay live under this borrow. Windows copies
        // the relative due time (100 ns ticks). No APC or resume request.
        // All waits are bounded even if the optional timer is unavailable.
        unsafe {
            if matches!(budget, FrameWait::Slot(_))
                && let Some(timer) = &self.timer
            {
                // A direct pool read can leave its notification pending.
                // Consume one hint before arming a timer. The caller must
                // still try the pool again, including on a racing arrival.
                // Never reset the event or discard a notification blindly.
                if check_pending {
                    match WaitForSingleObject(event, 0) {
                        WAIT_OBJECT_0 => {
                            #[cfg(all(feature = "timing", test))]
                            self.outcomes.pending.fetch_add(1, Ordering::Relaxed);
                            return Ok(true);
                        }
                        WAIT_TIMEOUT => {}
                        _ => return Err(windows::core::Error::from_thread()),
                    }
                    left = budget.remaining(Instant::now());
                    if left.is_zero() {
                        return Ok(false);
                    }
                }
                let timer = timer.as_raw_handle();
                let due = -(left.as_nanos().div_ceil(100) as i64);
                if SetWaitableTimer(timer, &due, 0, None, null(), 0) != 0 {
                    #[cfg(all(feature = "timing", test))]
                    self.armed.fetch_add(1, Ordering::Relaxed);
                    let handles = [event, timer];
                    let ms = left.as_nanos().div_ceil(1_000_000) as u32;
                    let status = WaitForMultipleObjects(2, handles.as_ptr(), 0, ms);
                    #[cfg(all(feature = "timing", test))]
                    self.outcomes.observed(true, status);
                    return match status {
                        WAIT_OBJECT_0 => {
                            CancelWaitableTimer(timer);
                            Ok(true)
                        }
                        1 | WAIT_TIMEOUT => Ok(false),
                        _ => Err(windows::core::Error::from_thread()),
                    };
                }
            }
            let ms = budget
                .remaining(Instant::now())
                .as_nanos()
                .div_ceil(1_000_000) as u32;
            if ms == 0 {
                return Ok(false);
            }
            #[cfg(all(feature = "timing", test))]
            if matches!(budget, FrameWait::Slot(_)) {
                self.fallback.fetch_add(1, Ordering::Relaxed);
            }
            let status = WaitForSingleObject(event, ms);
            #[cfg(all(feature = "timing", test))]
            if matches!(budget, FrameWait::Slot(_)) {
                self.outcomes.observed(false, status);
            }
            match status {
                WAIT_OBJECT_0 => Ok(true),
                WAIT_TIMEOUT => Ok(false),
                _ => Err(windows::core::Error::from_thread()),
            }
        }
    }
}

#[cfg(test)]
fn test_interval(high_rate: bool, sample: &str) -> Option<i64> {
    if !high_rate || sample.split(',').any(|s| s == "factory-interval") {
        return None;
    }
    // Test whether a 6 ms interval admits adjacent compositor ticks at
    // 144 Hz on a mixed-refresh desktop. Keep the 8 ms slot grace fixed.
    #[cfg(feature = "timing")]
    {
        let fields = sample.split(',');
        if fields.clone().nth(2) == Some("60")
            && fields.clone().nth(4) == Some("fixture")
            && ["moving8", "full", "interval6"]
                .iter()
                .all(|flag| fields.clone().skip(6).any(|s| s == *flag))
        {
            return Some(60_000);
        }
    }
    Some(80_000)
}

#[cfg(all(feature = "timing", test))]
fn final_probe_allowed(sample: &str, requested: Option<&str>) -> bool {
    requested == Some("1") && sample == "1920,1080,60,5,fixture,auto,moving8,full"
}

pub(super) struct Session {
    item: GraphicsCaptureItem,
    size: SizeInt32,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    closed: Arc<AtomicBool>,
    token: Option<i64>,
    notification: Arc<FrameSignal>,
    arrival_token: Option<i64>,
    #[cfg(all(feature = "timing", test))]
    arrivals: Arc<std::sync::atomic::AtomicU64>,
    #[cfg(all(feature = "timing", test))]
    arrival_ticks: Arc<[std::sync::atomic::AtomicI64]>,
    #[cfg(all(feature = "timing", test))]
    drained: std::cell::Cell<u64>,
    #[cfg(all(feature = "timing", test))]
    final_probe: bool,
}

impl Session {
    pub(super) fn start(
        device: &Device,
        monitor: HMONITOR,
        size: SizeInt32,
        cursor: bool,
        high_rate: bool,
        operation: &mut &'static str,
    ) -> Result<Self> {
        *operation = "CreateForMonitor";
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: borrowed monitor with verified physical bounds on this desktop.
        // Check the extent now and the adapter and topology again after setup.
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor)? };
        if item.Size()? != size {
            return Err(DXGI_ERROR_ACCESS_LOST.into());
        }
        *operation = "Direct3D11CaptureFramePool";
        let wake = Arc::new(FrameSignal::new(high_rate)?);
        #[cfg(all(feature = "timing", test))]
        println!("wgc_slot_timer={}", wake.timer.is_some());
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device.direct,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )?;
        *operation = "CreateCaptureSession";
        let session = pool.CreateCaptureSession(&item).inspect_err(|_| {
            let _ = pool.Close();
        })?;
        let closed = Arc::new(AtomicBool::new(false));
        // A wakeup is just a hint. Frames stay in the native two-slot pool.
        // One stale notification can prompt a retry, never a backlog.
        #[cfg(all(feature = "timing", test))]
        let arrivals = Arc::new(std::sync::atomic::AtomicU64::default());
        #[cfg(all(feature = "timing", test))]
        let arrival_ticks: Arc<[_]> = (0..if timeline::enabled() { 8192 } else { 0 })
            .map(|_| std::sync::atomic::AtomicI64::default())
            .collect();
        let mut active = Self {
            item,
            size,
            pool,
            session,
            closed: closed.clone(),
            token: None,
            notification: wake.clone(),
            arrival_token: None,
            #[cfg(all(feature = "timing", test))]
            arrivals: arrivals.clone(),
            #[cfg(all(feature = "timing", test))]
            arrival_ticks: arrival_ticks.clone(),
            #[cfg(all(feature = "timing", test))]
            drained: std::cell::Cell::new(0),
            #[cfg(all(feature = "timing", test))]
            final_probe: high_rate
                && timeline::enabled()
                && std::env::var_os("KIRIZEN_PACING").is_none()
                && final_probe_allowed(
                    &std::env::var("KIRIZEN_SAMPLE").unwrap_or_default(),
                    std::env::var("KIRIZEN_FINAL_PROBE").ok().as_deref(),
                ),
        };
        let closing = wake.clone();
        // A late invocation owns only synchronization objects. It never touches the worker,
        // GPU or borrowed state, including during partial startup and teardown.
        let handler = TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
            closed.store(true, Ordering::Release);
            closing.notify()
        });
        active.token = Some(active.item.Closed(&handler)?);
        let arrived =
            TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |_, _| {
                #[cfg(all(feature = "timing", test))]
                {
                    let index = arrivals.fetch_add(1, Ordering::Relaxed);
                    if let Some(slot) = arrival_ticks.get(index as usize) {
                        slot.store(timeline::qpc(), Ordering::Release);
                    }
                }
                wake.notify()
            });
        active.arrival_token = Some(active.pool.FrameArrived(&arrived)?);
        // A 16 ms floor can suppress alternating 13.3 ms presents on a
        // 75 Hz output. Allow a half-slot for sources feeding a 60 Hz
        // recording. Older Windows versions keep their system interval.
        #[cfg(not(test))]
        let interval = high_rate.then_some(80_000);
        #[cfg(test)]
        let interval = test_interval(
            high_rate,
            &std::env::var("KIRIZEN_SAMPLE").unwrap_or_default(),
        );
        if let Some(interval) = interval
            && active
                .session
                .MinUpdateInterval()
                .is_ok_and(|t| t.Duration > interval)
        {
            let _ = active
                .session
                .SetMinUpdateInterval(windows::Foundation::TimeSpan { Duration: interval });
        }
        #[cfg(all(feature = "timing", test))]
        println!(
            "wgc_min_interval_100ns={:?}",
            active.session.MinUpdateInterval().ok().map(|t| t.Duration)
        );
        *operation = "IsCursorCaptureEnabled";
        active.session.SetIsCursorCaptureEnabled(cursor)?;
        if active.session.IsCursorCaptureEnabled()? != cursor {
            return Err(E_FAIL.into());
        }
        *operation = "StartCapture";
        active.session.StartCapture()?;
        Ok(active)
    }

    pub(super) fn read(
        &self,
        wait: FrameWait,
        copy: impl FnOnce(&ID3D11Texture2D) -> Result<()>,
    ) -> Result<bool> {
        #[cfg(all(feature = "timing", test))]
        let mut woke_for_slot = false;
        let mut frame = loop {
            if self.closed.load(Ordering::Acquire) {
                return Err(DXGI_ERROR_ACCESS_LOST.into());
            }
            match self.pool.TryGetNextFrame() {
                Ok(frame) => break frame,
                // windows-core projects a successful null as an empty Error.
                Err(e) if e.code().is_ok() => {
                    #[cfg(all(feature = "timing", test))]
                    if woke_for_slot {
                        self.notification
                            .outcomes
                            .stale
                            .fetch_add(1, Ordering::Relaxed);
                    }
                    #[cfg(all(feature = "timing", test))]
                    let before = self
                        .notification
                        .outcomes
                        .before_wait(self.final_probe, wait);
                    if !self.notification.wait(wait)? {
                        if self.closed.load(Ordering::Acquire) {
                            return Err(DXGI_ERROR_ACCESS_LOST.into());
                        }
                        #[cfg(all(feature = "timing", test))]
                        if let Some(frame) = self
                            .notification
                            .outcomes
                            .final_frame(before, || self.pool.TryGetNextFrame())?
                        {
                            break frame;
                        }
                        return if matches!(wait, FrameWait::First(_)) {
                            Err(DXGI_ERROR_WAIT_TIMEOUT.into())
                        } else {
                            Ok(false)
                        };
                    }
                    #[cfg(all(feature = "timing", test))]
                    {
                        woke_for_slot = matches!(wait, FrameWait::Slot(_));
                    }
                }
                Err(e) => return Err(e),
            }
        };
        let result = (|| {
            // A two-buffer pool can hold a newer frame after a slow sample.
            match self.pool.TryGetNextFrame() {
                Ok(newer) => {
                    #[cfg(all(feature = "timing", test))]
                    {
                        self.drained.set(self.drained.get() + 1);
                        if timeline::enabled() {
                            timeline::mark("older", source_time(&frame));
                        }
                    }
                    std::mem::replace(&mut frame, newer).Close()?
                }
                Err(e) if e.code().is_ok() => {}
                Err(e) => return Err(e),
            }
            #[cfg(all(feature = "timing", test))]
            if timeline::enabled() {
                timeline::mark("wgc", source_time(&frame));
            }
            if frame.ContentSize()? != self.size || self.closed.load(Ordering::Acquire) {
                return Err(DXGI_ERROR_ACCESS_LOST.into());
            }
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            // SAFETY: the frame and surface remain live until copying into
            // private staging is submitted on this device. No texture escapes.
            let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
            copy(&texture)
        })();
        result.and(frame.Close())?;
        Ok(true)
    }
}

// The frame's system-relative timestamp (100 ns) describes the source.
// The notification's QPC records callback delivery and can lag or coalesce.
#[cfg(all(feature = "timing", test))]
fn source_time(frame: &windows::Graphics::Capture::Direct3D11CaptureFrame) -> u64 {
    frame
        .SystemRelativeTime()
        .map_or(0, |time| time.Duration.max(0) as u64)
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(token) = self.arrival_token.take() {
            let _ = self.pool.RemoveFrameArrived(token);
        }
        #[cfg(all(feature = "timing", test))]
        println!(
            "slot_armed={} slot_fallback={}",
            self.notification.armed.load(Ordering::Relaxed),
            self.notification.fallback.load(Ordering::Relaxed)
        );
        #[cfg(all(feature = "timing", test))]
        {
            let outcomes = &self.notification.outcomes;
            println!(
                "slot_event={} slot_timer={} slot_timeout={} slot_fallback_event={} slot_fallback_timeout={} slot_stale={} slot_pending={} slot_final_enabled={} slot_final_attempts={} slot_final_frames={}",
                outcomes.event.load(Ordering::Relaxed),
                outcomes.timer.load(Ordering::Relaxed),
                outcomes.timeout.load(Ordering::Relaxed),
                outcomes.fallback_event.load(Ordering::Relaxed),
                outcomes.fallback_timeout.load(Ordering::Relaxed),
                outcomes.stale.load(Ordering::Relaxed),
                outcomes.pending.load(Ordering::Relaxed),
                u32::from(self.final_probe),
                outcomes.final_attempts.load(Ordering::Relaxed),
                outcomes.final_frames.load(Ordering::Relaxed),
            );
        }
        #[cfg(all(feature = "timing", test))]
        println!(
            "wgc_notifications={} wgc_discarded_older={}",
            self.arrivals.load(Ordering::Relaxed),
            self.drained.get()
        );
        if let Some(token) = self.token.take() {
            let _ = self.item.RemoveClosed(token);
        }
        let _ = self.session.Close();
        let _ = self.pool.Close();
        #[cfg(all(feature = "timing", test))]
        for (index, stamp) in self.arrival_ticks.iter().enumerate() {
            let tick = stamp.load(Ordering::Acquire);
            if tick != 0 {
                timeline::at("arrival", tick, index as u64);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn shorter_interval_is_scoped_to_the_timing_motion_trial() {
        let full = "1920,1080,60,5,fixture,auto,moving8,full,interval6";
        assert_eq!(
            test_interval(true, full),
            Some(if cfg!(feature = "timing") {
                60_000
            } else {
                80_000
            })
        );
        assert_eq!(test_interval(false, full), None);
        assert_eq!(
            test_interval(true, &format!("{full},factory-interval")),
            None
        );
        for control in [
            full.replace(",60,", ",30,"),
            full.replace("fixture", "dual"),
            full.replace("moving8,", ""),
            full.replace("full,", ""),
            full.replace(",interval6", ""),
            full.replace("interval6", "interval60"),
        ] {
            assert_eq!(test_interval(true, &control), Some(80_000));
        }
    }

    #[cfg(feature = "timing")]
    #[test]
    fn final_probe_requires_the_exact_short_trial_and_explicit_opt_in() {
        let sample = "1920,1080,60,5,fixture,auto,moving8,full";
        assert!(final_probe_allowed(sample, Some("1")));
        for value in [None, Some(""), Some("0"), Some("true"), Some("11")] {
            assert!(!final_probe_allowed(sample, value));
        }
        for other in [
            sample.replace(",5,", ",30,"),
            sample.replace(",60,", ",30,"),
            sample.replace(",full", ""),
            format!("{sample},prefix"),
        ] {
            assert!(!final_probe_allowed(&other, Some("1")));
        }
    }

    #[cfg(feature = "timing")]
    #[test]
    fn final_probe_needs_a_new_slot_expiration() {
        let counters = SlotOutcomes::default();
        let now = Instant::now();
        let slot = FrameWait::Slot(now);
        let never = || -> Result<u8> { unreachable!() };
        for (enabled, wait) in [
            (false, slot),
            (true, FrameWait::First(now)),
            (true, FrameWait::Immediate),
        ] {
            let before = counters.before_wait(enabled, wait);
            counters.observed(true, WAIT_TIMEOUT);
            assert_eq!(counters.final_frame(before, never).unwrap(), None);
        }
        // An expired budget skipped the wait entirely. Old timer outcomes
        // must not grant a probe. Neither should an event or a stale wake.
        let before = counters.before_wait(true, slot);
        assert_eq!(counters.final_frame(before, never).unwrap(), None);
        counters.observed(true, WAIT_OBJECT_0);
        counters.stale.fetch_add(1, Ordering::Relaxed);
        assert_eq!(counters.final_frame(before, never).unwrap(), None);
        assert_eq!(counters.final_attempts.load(Ordering::Relaxed), 0);
    }

    #[cfg(feature = "timing")]
    #[test]
    fn final_probe_distinguishes_a_surface_an_empty_pool_and_device_loss() {
        let counters = SlotOutcomes::default();
        let slot = FrameWait::Slot(Instant::now());
        let before = counters.before_wait(true, slot);
        counters.observed(true, 1);
        assert_eq!(counters.final_frame(before, || Ok(42)).unwrap(), Some(42));
        let before = counters.before_wait(true, slot);
        counters.observed(true, WAIT_TIMEOUT);
        let empty = || Err::<u8, _>(windows::core::Error::empty());
        assert_eq!(counters.final_frame(before, empty).unwrap(), None);
        let before = counters.before_wait(true, slot);
        counters.observed(false, WAIT_TIMEOUT);
        let lost = || Err::<u8, _>(DXGI_ERROR_ACCESS_LOST.into());
        assert_eq!(
            counters.final_frame(before, lost).unwrap_err().code(),
            DXGI_ERROR_ACCESS_LOST
        );
        assert_eq!(counters.final_attempts.load(Ordering::Relaxed), 3);
        assert_eq!(counters.final_frames.load(Ordering::Relaxed), 1);
    }

    #[cfg(feature = "timing")]
    #[test]
    fn timer_and_event_only_wait_outcomes_are_disjoint() {
        let counters = SlotOutcomes::default();
        for status in [WAIT_OBJECT_0, 1, WAIT_TIMEOUT, 1] {
            counters.observed(true, status);
        }
        for status in [WAIT_OBJECT_0, WAIT_TIMEOUT, WAIT_TIMEOUT] {
            counters.observed(false, status);
        }
        assert_eq!(counters.event.load(Ordering::Relaxed), 1);
        assert_eq!(counters.timer.load(Ordering::Relaxed), 2);
        assert_eq!(counters.timeout.load(Ordering::Relaxed), 1);
        assert_eq!(counters.fallback_event.load(Ordering::Relaxed), 1);
        assert_eq!(counters.fallback_timeout.load(Ordering::Relaxed), 2);
        assert_eq!(counters.stale.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn callbacks_coalesce_and_expired_waits_do_not_consume_signals() {
        for high_rate in [false, true] {
            let signal = FrameSignal::new(high_rate).unwrap();
            signal.notify().unwrap();
            signal.notify().unwrap();
            assert!(!signal.wait(FrameWait::Immediate).unwrap());
            assert!(!signal.wait(FrameWait::Slot(Instant::now())).unwrap());
            let slot = || FrameWait::Slot(Instant::now() + Duration::from_millis(8));
            assert!(
                signal
                    .wait(FrameWait::Slot(Instant::now() + Duration::from_secs(2)))
                    .unwrap()
            );
            assert!(!signal.wait(slot()).unwrap());
            signal.notify().unwrap();
            assert!(
                signal
                    .wait(FrameWait::First(Instant::now() + Duration::from_secs(2)))
                    .unwrap()
            );
            assert!(!signal.wait(slot()).unwrap());
            #[cfg(feature = "timing")]
            {
                let outcomes = &signal.outcomes;
                let events = outcomes.event.load(Ordering::Relaxed);
                let fallback = outcomes.fallback_event.load(Ordering::Relaxed);
                // The startup wake does not count towards slot waits.
                let pending = outcomes.pending.load(Ordering::Relaxed);
                assert_eq!(pending, u64::from(signal.timer.is_some()));
                assert_eq!(events + fallback + pending, 1);
                assert_eq!(
                    signal.armed.load(Ordering::Relaxed),
                    events
                        + outcomes.timer.load(Ordering::Relaxed)
                        + outcomes.timeout.load(Ordering::Relaxed)
                );
                assert_eq!(
                    signal.fallback.load(Ordering::Relaxed),
                    fallback + outcomes.fallback_timeout.load(Ordering::Relaxed)
                );
            }
        }
    }

    #[cfg(feature = "timing")]
    #[test]
    #[ignore = "prebuilt pending notification comparison, no screen or encoder"]
    fn pending_notification_cost() {
        let signal = FrameSignal::new(true).unwrap();
        assert!(signal.timer.is_some());
        for check in [false, true, true, false] {
            let armed = signal.armed.load(Ordering::Relaxed);
            let mut timings = Vec::new();
            for _ in 0..32 {
                let start = Instant::now();
                for _ in 0..256 {
                    signal.notify().unwrap();
                    let slot = FrameWait::Slot(Instant::now() + Duration::from_secs(2));
                    assert!(signal.wait_inner(slot, check).unwrap());
                }
                timings.push(start.elapsed().as_nanos() / 256);
            }
            assert_eq!(
                signal.armed.load(Ordering::Relaxed) - armed,
                if check { 0 } else { 8192 }
            );
            println!("check={check} pending_ns={timings:?}");
        }
    }

    #[cfg(feature = "timing")]
    #[test]
    #[ignore = "prebuilt release wait comparison, no screen or encoder"]
    fn frame_wait_overshoot() {
        use std::sync::mpsc;
        let signal = FrameSignal::new(true).unwrap();
        assert!(signal.timer.is_some());
        let (_sender, receiver) = mpsc::sync_channel::<()>(1);
        for timer in [false, true, true, false] {
            let mut times = Vec::new();
            for i in 0..64 {
                let budget = Duration::from_millis([2, 4, 6, 8][i % 4]);
                let end = Instant::now() + budget;
                if timer {
                    assert!(!signal.wait(FrameWait::Slot(end)).unwrap());
                } else {
                    assert_eq!(
                        receiver.recv_timeout(end.saturating_duration_since(Instant::now())),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    );
                }
                let now = Instant::now();
                times.push(
                    now.duration_since(end).as_nanos() as i64
                        - end.duration_since(now).as_nanos() as i64,
                );
            }
            println!("timer={timer} overshoot_ns={times:?}");
        }
        assert_eq!(signal.armed.load(Ordering::Relaxed), 128);
        assert_eq!(signal.fallback.load(Ordering::Relaxed), 0);
    }
}
