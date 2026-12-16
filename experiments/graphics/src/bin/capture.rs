#![windows_subsystem = "windows"]
//! Driver-only P1-C. No pixel buffers leave this process.
#[path = "../capture/desktop.rs"]
mod desktop;
#[path = "../capture/wgc.rs"]
mod wgc;

use kirizen_graphics::{pixel, tick};
use serde_json::{Value, json};
use windows::{
    Win32::{
        Foundation::{E_FAIL, E_INVALIDARG, HWND, RECT},
        Graphics::{Direct3D11::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM},
        UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
        UI::WindowsAndMessaging::{GetClassNameW, GetWindowRect, IsWindowVisible},
    },
    core::Result,
};

#[derive(Clone)]
struct Request {
    backend: String,
    scenario: String,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    hwnd: isize,
    index: u32,
}

fn request() -> Result<Request> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    if a.len() != 8 {
        return Err(E_INVALIDARG.into());
    }
    let r = Request {
        backend: a[0].clone(),
        scenario: a[1].clone(),
        x: a[2].parse().map_err(|_| E_INVALIDARG)?,
        y: a[3].parse().map_err(|_| E_INVALIDARG)?,
        w: a[4].parse().map_err(|_| E_INVALIDARG)?,
        h: a[5].parse().map_err(|_| E_INVALIDARG)?,
        hwnd: a[6].parse().map_err(|_| E_INVALIDARG)?,
        index: a[7].parse().map_err(|_| E_INVALIDARG)?,
    };
    if !(65..=8192).contains(&r.w) || !(65..=4320).contains(&r.h) || r.hwnd == 0 || r.index > 255 {
        return Err(E_INVALIDARG.into());
    }
    Ok(r)
}

// Driver uses a hard watchdog on all exchanges and retains the process handle.
fn barrier(event: &str) -> i64 {
    println!("{}", json!({"event":event,"tick":tick()}));
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        std::process::exit(5)
    }
    line.trim()
        .parse()
        .unwrap_or_else(|_| std::process::exit(5))
}
fn transition() -> i64 {
    barrier("transition")
}
fn hold() {
    if std::env::var_os("KIRIZEN_SAMPLE").is_some() {
        barrier("sample");
    }
}

fn readback(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    texture: &ID3D11Texture2D,
    w: u32,
    h: u32,
    log: &mut Value,
) -> Result<Vec<u8>> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: texture is a live acquired frame and desc is writable on this thread.
    unsafe { texture.GetDesc(&mut desc) };
    log["size"] = json!([desc.Width, desc.Height]);
    log["format"] = json!(desc.Format.0);
    // A WGC frame can carry a smaller ContentSize than the pool allocation
    // during shrink. Only its top-left, validated content rectangle is usable.
    let content = log.get("content") == Some(&json!([w, h]));
    if desc.Width < w
        || desc.Height < h
        || (!content && (desc.Width != w || desc.Height != h))
        || desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
        || desc.MipLevels != 1
        || desc.ArraySize != 1
        || desc.SampleDesc.Count != 1
    {
        return Err(E_INVALIDARG.into());
    }
    let stage = D3D11_TEXTURE2D_DESC {
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
        ..desc
    };
    let mut resource = None;
    log["stage_start"] = json!(tick());
    // SAFETY: live device, output slot owned here. No initial data required.
    unsafe { device.CreateTexture2D(&stage, None, Some(&mut resource))? };
    let dst = resource.ok_or(E_FAIL)?;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    log["copy_start"] = json!(tick());
    // SAFETY: same device, format, dimensions and subresources. Immediate
    // context is confined to this thread. Map waits for the GPU copy.
    unsafe { context.CopyResource(&dst, texture) };
    log["copy_submitted"] = json!(tick());
    // SAFETY: read-only staging resource, writable result, one map at a time.
    unsafe { context.Map(&dst, 0, D3D11_MAP_READ, 0, Some(&mut mapped))? };
    log["mapped"] = json!(tick());
    let stride = mapped.RowPitch as usize;
    log["pitch"] = json!(stride);
    let len = w as usize * 4;
    let valid = !mapped.pData.is_null() && stride >= desc.Width as usize * 4;
    let mut data = Vec::with_capacity(len * h as usize);
    if valid {
        for y in 0..h as usize {
            // SAFETY: Map guarantees h rows for this descriptor. Only the w
            // initialized pixels in each row are read. No padding or aliasing.
            let row = unsafe {
                std::slice::from_raw_parts(mapped.pData.cast::<u8>().add(stride * y), len)
            };
            data.extend_from_slice(row);
        }
    }
    log["cpu"] = json!(tick());
    // SAFETY: exactly one successful map and no outstanding borrowed rows.
    unsafe { context.Unmap(&dst, 0) };
    log["unmapped"] = json!(tick());
    if !valid {
        return Err(E_FAIL.into());
    }
    Ok(data)
}

fn mismatch(bytes: &[u8], w: u32, h: u32, index: u32) -> usize {
    if bytes.len() != w as usize * h as usize * 4 {
        return usize::MAX;
    }
    let mut bad = 0;
    for (y, row) in bytes.chunks_exact(w as usize * 4).enumerate() {
        for (x, p) in row.as_chunks::<4>().0.iter().enumerate() {
            bad += usize::from(p[..3] != pixel(x as u32, y as u32, index)[..3]);
        }
    }
    bad
}
fn check_initial(bytes: &[u8], r: &Request, log: &mut Value) {
    log["initial_bad"] = json!(mismatch(bytes, r.w, r.h, r.index));
}

// Two independent calls, deliberately sequential. Retain the left CPU buffer
// while reading the right. Do not interpret equal indices as atomic capture.
fn pair(r: &Request, log: &mut Value) -> Result<Vec<u8>> {
    if r.w != 3840 || r.h != 1080 || r.x != -1920 || r.y != 0 {
        return Err(E_INVALIDARG.into());
    }
    let mut half = r.clone();
    half.w = 1920;
    let mut capture = |x, side: &str| {
        half.x = x;
        let part = &mut log[side];
        *part = json!({"init": tick()});
        let data = match r.backend.as_str() {
            "dxgi" => desktop::run(&half, part),
            "wgc" => wgc::run(&half, part),
            _ => Err(E_INVALIDARG.into()),
        };
        part["cleanup_end"] = json!(tick());
        data
    };
    let left = capture(-1920, "left")?;
    let right = capture(0, "right")?;
    let mut bytes = Vec::with_capacity(left.len() + right.len());
    for (a, b) in left
        .as_chunks::<{ 1920 * 4 }>()
        .0
        .iter()
        .zip(right.as_chunks::<{ 1920 * 4 }>().0.iter())
    {
        bytes.extend_from_slice(a);
        bytes.extend_from_slice(b);
    }
    log["cpu"] = json!(tick());
    Ok(bytes)
}

fn popup_mismatch(bytes: &[u8], r: &Request) -> usize {
    // The test popup starts 80 pixels from the right and extends 80 beyond.
    let mut wanted = kirizen_graphics::scene(r.w, r.h, r.index);
    for y in 90..210.min(r.h) {
        for x in r.w.saturating_sub(80)..r.w {
            let i = ((y * r.w + x) * 4) as usize;
            wanted[i..i + 4].copy_from_slice(&pixel(x + 80 - r.w, y - 90, r.index + 47));
        }
    }
    if bytes.len() != wanted.len() {
        return usize::MAX;
    }
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .zip(wanted.as_chunks::<4>().0.iter())
        .filter(|(p, q)| p[..3] != q[..3])
        .count()
}

fn execute(log: &mut Value) -> Result<()> {
    let r = request()?;
    // SAFETY: establish process DPI awareness before creating any UI resources.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    // Refuse accidental direct launches. This guard checks fixture identity
    // and geometry after startup, not authorization or freedom from occlusion.
    let hwnd = HWND(r.hwnd as _);
    let mut name = [0u16; 64];
    let mut rect = RECT::default();
    // SAFETY: this is a borrowed controller HWND. The OS validates it.
    // Both output buffers are writable for their synchronous calls.
    let len = unsafe {
        GetWindowRect(hwnd, &mut rect)?;
        if !IsWindowVisible(hwnd).as_bool() {
            return Err(E_INVALIDARG.into());
        }
        GetClassNameW(hwnd, &mut name)
    };
    if len <= 0
        || !String::from_utf16_lossy(&name[..len as usize]).starts_with("KirizenFixture")
        || rect.left != r.x
        || rect.top != r.y
        || rect.right.checked_sub(r.x) != Some(r.w as i32)
        || rect.bottom.checked_sub(r.y) != Some(r.h as i32)
    {
        return Err(E_INVALIDARG.into());
    }
    log["init"] = json!(tick());
    let apartment = matches!(r.backend.as_str(), "window" | "wgc")
        .then(wgc::initialize)
        .transpose()?;
    let result = if r.scenario == "pair" {
        pair(&r, log)
    } else {
        match r.backend.as_str() {
            "gdi" | "dxgi" => desktop::run(&r, log),
            "wgc" | "window" => wgc::run(&r, log),
            _ => Err(E_INVALIDARG.into()),
        }
    };
    drop(apartment);
    log["cleanup_end"] = json!(tick());
    let bytes = result?;
    let (w, h) = if r.scenario == "resize" {
        (r.w - 64, r.h - 64)
    } else {
        (r.w, r.h)
    };
    let index = if r.scenario == "change" {
        (r.index + 1) % 256
    } else {
        r.index
    };
    log["bytes"] = json!(bytes.len());
    log["bad"] = json!(if r.scenario == "popup_include" {
        popup_mismatch(&bytes, &r)
    } else {
        mismatch(&bytes, w, h, index)
    });
    if r.scenario == "change" && log["bad"] != 0 {
        log["previous_bad"] = json!(mismatch(&bytes, w, h, r.index));
    }
    drop(bytes);
    log["verified"] = json!(tick());
    Ok(())
}
fn main() {
    let main = tick();
    let mut log = json!({"event":"result","main":main,"pid":std::process::id()});
    if let Err(e) = execute(&mut log) {
        log["hr"] = json!(format!("{:08X}", e.code().0));
    }
    println!("{log}");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_geometry_and_freshness() {
        let mut b = kirizen_graphics::scene(3840, 300, 247);
        assert_eq!(mismatch(&b, 3840, 300, 247), 0);
        assert_eq!(mismatch(&b, 3840, 300, 248), 3840 * 300);
        b.swap(0, 2);
        assert_eq!(mismatch(&b, 3840, 300, 247), 1);
        assert_ne!(mismatch(&b, 1920, 600, 247), 0);
        assert_eq!(mismatch(&b[4..], 3840, 300, 247), usize::MAX);
    }
}
