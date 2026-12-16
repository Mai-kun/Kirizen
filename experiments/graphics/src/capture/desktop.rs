//! P1-C. Visible SDR desktop control and single-output Desktop Duplication.

use crate::{Request, hold, readback, tick};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::{E_ACCESSDENIED, E_FAIL, E_INVALIDARG, HMODULE, RECT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::*,
            Dxgi::{Common::DXGI_MODE_ROTATION_IDENTITY, *},
            Gdi::*,
        },
    },
    core::{Interface, Result},
};

fn bounds(x: i32, y: i32, w: u32, h: u32) -> Result<RECT> {
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 64 * 1024 * 1024 {
        return Err(E_INVALIDARG.into());
    }
    Ok(RECT {
        left: x,
        top: y,
        right: x.checked_add(w as i32).ok_or(E_INVALIDARG)?,
        bottom: y.checked_add(h as i32).ok_or(E_INVALIDARG)?,
    })
}

pub fn run(r: &Request, log: &mut Value) -> Result<Vec<u8>> {
    let rect = bounds(r.x, r.y, r.w, r.h)?;
    match r.backend.as_str() {
        "gdi" => gdi(r, log),
        "dxgi" => duplicate(r, rect, log),
        _ => Err(E_INVALIDARG.into()),
    }
}

#[derive(Default)]
struct Dib {
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}

impl Dib {
    fn close(&mut self) -> bool {
        let mut ok = true;
        // SAFETY: this thread alone acquired and used the DCs. Deselect before
        // destroying the memory DC. Only the newly allocated bitmap is owned.
        unsafe {
            if !self.previous.is_invalid() {
                ok &= !SelectObject(self.memory, self.previous).is_invalid();
            }
            if !self.memory.is_invalid() {
                ok &= DeleteDC(self.memory).as_bool();
            }
            if !self.bitmap.is_invalid() {
                ok &= DeleteObject(HGDIOBJ(self.bitmap.0)).as_bool();
            }
            if !self.screen.is_invalid() {
                ok &= ReleaseDC(None, self.screen) == 1;
            }
        }
        self.previous = HGDIOBJ::default();
        self.memory = HDC::default();
        self.bitmap = HBITMAP::default();
        self.screen = HDC::default();
        ok
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        self.close();
    }
}

fn gdi(r: &Request, log: &mut Value) -> Result<Vec<u8>> {
    let mut dc = Dib::default();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: r.w as i32,
            biHeight: -(r.h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let len = (r.w * r.h * 4) as usize;
    let mut bits = std::ptr::null_mut();
    log["dc_start"] = json!(tick());
    // SAFETY: the desktop DC is borrowed on this thread. The memory DC is
    // private. DIB header and pointer slot live through synchronous creation.
    unsafe {
        dc.screen = GetDC(None);
        if dc.screen.is_invalid() {
            return Err(E_FAIL.into());
        }
        dc.memory = CreateCompatibleDC(Some(dc.screen));
        if dc.memory.is_invalid() {
            return Err(E_FAIL.into());
        }
        log["dc_end"] = json!(tick());
        log["dib_start"] = json!(tick());
        dc.bitmap = CreateDIBSection(Some(dc.screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        if bits.is_null() {
            return Err(E_FAIL.into());
        }
        // Top-down 32-bit rows have no padding. Bounds capped allocation at
        // 256 MiB. Initialize reserved X bytes before copying them into Rust.
        bits.cast::<u8>().write_bytes(0, len);
        dc.previous = SelectObject(dc.memory, HGDIOBJ(dc.bitmap.0));
        if dc.previous.is_invalid() {
            return Err(E_FAIL.into());
        }
    }
    log["dib_end"] = json!(tick());
    log["pitch"] = json!(r.w * 4);
    if r.scenario == "change" {
        crate::transition();
    }
    log["acquire_start"] = json!(tick());
    // SAFETY: destination is the live selected DIB, and coordinates have
    // checked signed extents. Flush all GDI writes before the first CPU read.
    let pixels = unsafe {
        BitBlt(
            dc.memory,
            0,
            0,
            r.w as i32,
            r.h as i32,
            Some(dc.screen),
            r.x,
            r.y,
            SRCCOPY,
        )?;
        log["blit_end"] = json!(tick());
        GdiFlush().ok()?;
        let available = tick();
        log["available"] = json!(available);
        log["native"] = json!(available);
        std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec()
    };
    log["cpu"] = json!(tick());
    hold();
    log["cleanup_start"] = json!(tick());
    if !dc.close() {
        return Err(E_FAIL.into());
    }
    Ok(pixels)
}

fn select_output(
    factory: &IDXGIFactory1,
    rect: RECT,
    log: &mut Value,
) -> Result<(IDXGIAdapter1, IDXGIOutput1)> {
    // SAFETY: the local factory and its COM references remain live throughout
    // enumeration. Every successful return retains its own adapter and output.
    unsafe {
        for a in 0.. {
            let adapter = factory.EnumAdapters1(a)?;
            for o in 0.. {
                let output = match adapter.EnumOutputs(o) {
                    Ok(output) => output,
                    Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                    Err(e) => return Err(e),
                };
                let desc = output.GetDesc()?;
                if desc.AttachedToDesktop.as_bool() && desc.DesktopCoordinates == rect {
                    let gpu = adapter.GetDesc1()?;
                    log["adapter_index"] = json!(a);
                    log["adapter_luid"] =
                        json!([gpu.AdapterLuid.HighPart, gpu.AdapterLuid.LowPart]);
                    log["output_index"] = json!(o);
                    log["gpu_ids"] = json!([gpu.VendorId, gpu.DeviceId]);
                    log["rotation"] = json!(desc.Rotation.0);
                    if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY {
                        return Err(DXGI_ERROR_UNSUPPORTED.into());
                    }
                    return Ok((adapter, output.cast()?));
                }
            }
        }
    }
    Err(DXGI_ERROR_NOT_FOUND.into())
}

fn duplicate(r: &Request, rect: RECT, log: &mut Value) -> Result<Vec<u8>> {
    log["select_start"] = json!(tick());
    // SAFETY: request the correct factory interface through the typed binding.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
    let (adapter, output) = select_output(&factory, rect, log)?;
    log["select_end"] = json!(tick());
    let (mut device, mut context) = (None, None);
    log["device_start"] = json!(tick());
    // SAFETY: explicit output adapter requires UNKNOWN driver type. Distinct,
    // initialized output slots transfer COM ownership on success.
    unsafe {
        D3D11CreateDevice(
            &adapter,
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
    log["device_end"] = json!(tick());
    log["session_start"] = json!(tick());
    // SAFETY: device and selected output share their adapter and owner thread.
    let duplication = unsafe { output.DuplicateOutput(&device)? };
    log["session_end"] = json!(tick());
    let change = if r.scenario == "change" {
        let start = crate::transition();
        log["change_start"] = json!(start);
        log["stale_skipped"] = json!(0);
        Some(start)
    } else {
        None
    };
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut skipped = 0;
    let mut stale = Vec::new();
    log["acquire_start"] = json!(tick());
    loop {
        let wait = deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u32;
        if wait == 0 {
            return Err(DXGI_ERROR_WAIT_TIMEOUT.into());
        }
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource = None;
        // SAFETY: both output slots are writable and no previous frame is held.
        unsafe { duplication.AcquireNextFrame(wait, &mut info, &mut resource)? };
        let acquired = tick();
        if skipped == 0 && stale.is_empty() {
            log["available"] = json!(acquired);
        }
        // Keep all fallible work inside this closure so even a failed cast or
        // map is followed by ReleaseFrame. No borrowed surface escapes.
        let result = (|| -> Result<Option<Vec<u8>>> {
            if r.scenario == "inject_loss" {
                log["injected_loss"] = json!(true);
                return Err(DXGI_ERROR_ACCESS_LOST.into());
            }
            log["masked"] = json!(info.ProtectedContentMaskedOut.as_bool());
            if info.ProtectedContentMaskedOut.as_bool() {
                return Err(E_ACCESSDENIED.into());
            }
            // Both timestamps use QPC. A present before the request cannot
            // contain the new index. Later frames still need the pixel oracle.
            if !eligible(info.LastPresentTime, change) {
                return Ok(None);
            }
            let texture: ID3D11Texture2D = resource.as_ref().ok_or(E_FAIL)?.cast()?;
            log["native"] = json!(tick());
            log["image_available"] = json!(acquired);
            log["last_present"] = json!(info.LastPresentTime);
            log["pointer_separate"] = json!(info.PointerPosition.Visible.as_bool());
            log["accumulated_frames"] = json!(info.AccumulatedFrames);
            // SAFETY: live references on the owner thread. Recheck the
            // desktop bounds before reading after a possibly blocking acquire.
            let desc = unsafe { output.GetDesc()? };
            if !unsafe { factory.IsCurrent() }.as_bool()
                || !desc.AttachedToDesktop.as_bool()
                || desc.DesktopCoordinates != rect
                || desc.Rotation != DXGI_MODE_ROTATION_IDENTITY
            {
                return Err(DXGI_ERROR_ACCESS_LOST.into());
            }
            readback(&device, &context, &texture, r.w, r.h, log).map(Some)
        })();
        drop(resource);
        log["release_start"] = json!(tick());
        // SAFETY: exactly one matching acquire succeeded. Readback completed
        // synchronously and the owned bytes do not refer to the acquired frame.
        let released = unsafe { duplication.ReleaseFrame() };
        log["release_end"] = json!(tick());
        log["released"] = json!(released.is_ok());
        released?;
        if let Some(pixels) = result? {
            hold();
            log["cleanup_start"] = json!(tick());
            return Ok(pixels);
        }
        if info.LastPresentTime == 0 {
            skipped += 1;
            log["pointer_only_skipped"] = json!(skipped);
        } else {
            stale.push([info.LastPresentTime, acquired, tick()]);
            log["stale_skipped"] = json!(stale.len());
            log["stale_present_acquire_release"] = json!(stale);
            if stale.len() >= 16 {
                return Err(DXGI_ERROR_WAIT_TIMEOUT.into());
            }
        }
    }
}

fn eligible(present: i64, change: Option<i64>) -> bool {
    present != 0 && change.is_none_or(|start| present >= start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changing_scene_requires_a_new_present() {
        assert!(!eligible(0, None));
        assert!(eligible(4, None));
        assert!(!eligible(4, Some(5)));
        assert!(eligible(5, Some(5)));
        assert!(eligible(6, Some(5)));
    }

    #[test]
    fn left_output_stops_at_seam() {
        let rect = bounds(-1920, 0, 1920, 1080).unwrap();
        assert_eq!((rect.left, rect.right, rect.bottom), (-1920, 0, 1080));
        let span = bounds(-1920, 0, 3840, 1080).unwrap();
        assert_eq!(span.right, 1920);
    }

    #[test]
    fn reject_empty_overflow_and_excessive_dib_sizes() {
        assert!(bounds(0, 0, 1, 0).is_err());
        assert!(bounds(i32::MAX, 0, 1, 1).is_err());
        assert!(bounds(0, 0, u32::MAX, u32::MAX).is_err());
        assert!(bounds(0, 0, 16384, 8192).is_err());
    }
}
