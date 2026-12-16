//! P1-C. A free-threaded WGC pool signals this thread for a single SDR readback.

use crate::{Request, hold, readback, tick, transition};
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL, ERROR_TIMEOUT, HMODULE, HWND, POINT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
                ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
            },
            Dxgi::IDXGIDevice,
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint},
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
        UI::WindowsAndMessaging::IsWindow,
    },
    core::{Error, HRESULT, IInspectable, Interface, Result, factory},
};

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
const LIMIT: Duration = Duration::from_secs(2);

// Keep WinRT initialized across both outputs in a single request. The
// apartment must be torn down on its initializing thread.
pub(crate) struct Apartment(std::marker::PhantomData<*mut ()>);

pub(crate) fn initialize() -> Result<Apartment> {
    // SAFETY: this process runs a single request on its main thread.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    Ok(Apartment(std::marker::PhantomData))
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: local guard exists only after successful RoInitialize. It is
        // dropped on the calling thread after all local WinRT objects.
        unsafe { RoUninitialize() };
    }
}

fn target(r: &Request) -> Result<GraphicsCaptureItem> {
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    if r.backend == "window" && r.hwnd != 0 {
        // SAFETY: the controller owns the fixture HWND. WGC validates this
        // borrowed handle. Never redirect a failed request to a display.
        return unsafe { interop.CreateForWindow(HWND(r.hwnd as _)) };
    }
    if r.backend != "wgc" {
        return Err(E_INVALIDARG.into());
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: look up a borrowed monitor using physical desktop coordinates,
    // then validate the exact bounds before creating the item. info is writable.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: r.x, y: r.y }, MONITOR_DEFAULTTONULL);
        if monitor.0.is_null() || !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return Err(E_INVALIDARG.into());
        }
        let b = info.rcMonitor;
        if b.left != r.x
            || b.top != r.y
            || b.right.checked_sub(b.left) != Some(r.w as i32)
            || b.bottom.checked_sub(b.top) != Some(r.h as i32)
        {
            return Err(E_INVALIDARG.into());
        }
        interop.CreateForMonitor(monitor)
    }
}

fn timeout() -> Error {
    HRESULT::from_win32(ERROR_TIMEOUT.0).into()
}

fn pixels(
    pool: &Direct3D11CaptureFramePool,
    events: &Receiver<()>,
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    size: SizeInt32,
    log: &mut Value,
) -> Result<Vec<u8>> {
    let deadline = Instant::now() + LIMIT;
    log["acquire_start"] = json!(tick());
    loop {
        let left = deadline
            .checked_duration_since(Instant::now())
            .ok_or_else(timeout)?;
        events.recv_timeout(left).map_err(|_| timeout())?;
        let frame = match pool.TryGetNextFrame() {
            // A notification queued before Recreate can outlive the old pool
            // contents. windows-core projects a successful null as Error::empty.
            Err(e) if e.code().is_ok() => continue,
            result => result?,
        };
        log["available"] = json!(tick());
        let result = (|| {
            let actual = frame.ContentSize()?;
            log["content"] = json!([actual.Width, actual.Height]);
            if actual != size {
                return Err(E_INVALIDARG.into());
            }
            log["frame_100ns"] = json!(frame.SystemRelativeTime()?.Duration);
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            // SAFETY: query the D3D11 texture interface from this live frame.
            // Its COM references and GPU readback finish before frame.Close().
            let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
            log["native"] = json!(tick());
            readback(
                device,
                context,
                &texture,
                size.Width as u32,
                size.Height as u32,
                log,
            )
        })();
        let closed = frame.Close();
        log["frame_released"] = json!(tick());
        let bytes = result?;
        closed?;
        return Ok(bytes);
    }
}

fn resized(size: SizeInt32) -> Result<SizeInt32> {
    if size.Width <= 64 || size.Height <= 64 {
        return Err(E_INVALIDARG.into());
    }
    Ok(SizeInt32 {
        Width: size.Width - 64,
        Height: size.Height - 64,
    })
}

pub fn run(r: &Request, log: &mut Value) -> Result<Vec<u8>> {
    let supported = GraphicsCaptureSession::IsSupported()?;
    log["supported"] = json!(supported);
    if !supported {
        return Err(E_NOTIMPL.into());
    }
    log["item_start"] = json!(tick());
    let item = target(r)?;
    let size = item.Size()?;
    log["item_end"] = json!(tick());
    log["item_size"] = json!([size.Width, size.Height]);
    if size.Width <= 0 || size.Height <= 0 || size.Width as u32 != r.w || size.Height as u32 != r.h
    {
        return Err(E_INVALIDARG.into());
    }

    log["device_start"] = json!(tick());
    let (mut device, mut context) = (None, None);
    // SAFETY: default hardware adapter, no software module. The output slots
    // are distinct, writable and take ownership of the returned COM references.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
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
    let mt: ID3D11Multithread = context.cast()?;
    // SAFETY: enable serialization on the live immediate context before
    // sharing its device with the free-threaded capture pool. The setter
    // returns the previous state. Query the effective setting separately.
    unsafe {
        log["mt_before"] = json!(mt.SetMultithreadProtected(true).as_bool());
        let enabled = mt.GetMultithreadProtected().as_bool();
        log["mt_enabled"] = json!(enabled);
        if !enabled {
            return Err(E_FAIL.into());
        }
    }
    let dxgi: IDXGIDevice = device.cast()?;
    // SAFETY: the live device is borrowed by the WinRT conversion. The
    // captured surface and staging texture use this same D3D device.
    let direct: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
    log["device_end"] = json!(tick());
    // SAFETY: inspect the actual adapter through the live DXGI device.
    let id = unsafe { dxgi.GetAdapter()?.GetDesc()?.AdapterLuid };
    log["adapter_luid"] = json!([id.HighPart, id.LowPart]);

    log["pool_start"] = json!(tick());
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&direct, FORMAT, 2, size)?;
    log["pool_end"] = json!(tick());
    // Keep callbacks and receivers alive until after revocation and closure.
    // The callbacks own only bounded senders. A late invocation cannot touch
    // the D3D context, frame pool, log or stack, even on partial startup.
    let (notify, events) = sync_channel(1);
    let frame_handler =
        TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |_, _| {
            let _ = notify.try_send(());
            Ok(())
        });
    let (on_close, closed) = sync_channel(1);
    let close_handler = TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
        let _ = on_close.try_send(());
        Ok(())
    });
    let mut session = None;
    let mut frame_token = None;
    let mut close_token = None;
    let result: Result<Vec<u8>> = (|| {
        frame_token = Some(pool.FrameArrived(&frame_handler)?);
        close_token = Some(item.Closed(&close_handler)?);
        log["session_start"] = json!(tick());
        let active = session.insert(pool.CreateCaptureSession(&item)?);
        active.SetIsCursorCaptureEnabled(false)?;
        let cursor = active.IsCursorCaptureEnabled()?;
        log["cursor"] = json!(cursor);
        if cursor {
            return Err(E_FAIL.into());
        }
        log["border_required"] = json!(active.IsBorderRequired()?);
        if r.scenario == "popup_include" {
            active.SetIncludeSecondaryWindows(true)?;
        }
        if r.backend == "window" {
            log["include_secondary"] = json!(active.IncludeSecondaryWindows().ok());
        }
        log["session_configured"] = json!(tick());
        if r.scenario == "change" {
            transition();
        }
        log["start_capture"] = json!(tick());
        active.StartCapture()?;
        log["session_end"] = json!(tick());
        let mut bytes = pixels(&pool, &events, &device, &context, size, log)?;
        if r.backend == "window" && r.scenario == "resize" {
            crate::check_initial(&bytes, r, log);
            if log["initial_bad"].as_u64() != Some(0) {
                return Err(E_FAIL.into());
            }
            let next = resized(size)?;
            transition();
            log["recreate_start"] = json!(tick());
            pool.Recreate(&direct, FORMAT, 2, next)?;
            log["recreate_end"] = json!(tick());
            bytes = pixels(&pool, &events, &device, &context, next, &mut log["resized"])?;
        } else if r.backend == "window" && r.scenario == "close" {
            transition();
            log["close_ack"] = json!(tick());
            let delivered = closed.recv_timeout(LIMIT).is_ok();
            log["closed_event"] = json!(delivered);
            if !delivered {
                log["close_timeout"] = json!(true);
                // SAFETY: the owner has acknowledged DestroyWindow. Only
                // check the borrowed handle once. A reused HWND fails this
                // conservative check. Never acquire a replacement target.
                let gone = !unsafe { IsWindow(Some(HWND(r.hwnd as _))) }.as_bool();
                log["hwnd_destroyed"] = json!(gone);
                if !gone {
                    return Err(timeout());
                }
            }
            log["closed"] = json!(true);
            log["closed_observed"] = json!(tick());
        }
        hold();
        Ok(bytes)
    })();

    // Attempt every release even on partial initialization and failed readback.
    // Preserve the original failure and expose cleanup errors separately.
    log["cleanup_start"] = json!(tick());
    let unframe = frame_token.map_or(Ok(()), |token| pool.RemoveFrameArrived(token));
    let unclose = close_token.map_or(Ok(()), |token| item.RemoveClosed(token));
    let stop = session.map_or(Ok(()), |s| s.Close());
    log["session_closed"] = json!(tick());
    let finish = pool.Close();
    log["pool_closed"] = json!(tick());
    drop(pool);
    drop(item);
    // SAFETY: all frame borrows have ended. Submit deferred releases while
    // the protected immediate context is still live. Flush is not a GPU fence.
    unsafe { context.Flush() };
    let release = direct.Close();
    let cleanup = unframe.and(unclose).and(stop).and(finish).and(release);
    if let Err(e) = &cleanup {
        log["cleanup_error"] = json!(e.code().0);
    }
    let bytes = result?;
    cleanup?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_fixture_keeps_positive_dimensions() {
        let initial = SizeInt32 {
            Width: 640,
            Height: 480,
        };
        assert_eq!(
            resized(initial).unwrap(),
            SizeInt32 {
                Width: 576,
                Height: 416
            }
        );
        assert!(
            resized(SizeInt32 {
                Width: 64,
                ..initial
            })
            .is_err()
        );
        assert!(
            resized(SizeInt32 {
                Height: 42,
                ..initial
            })
            .is_err()
        );
    }
}
