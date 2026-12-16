//! One top-down, tightly packed 32-bit BGRX desktop per request.

use crate::{Fail, tick};
use serde_json::{Value, json};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};

type Output = ([i32; 4], usize);
const MAX_DISPLAYS: usize = 32;

#[derive(Debug, PartialEq, Eq)]
pub struct Desktop {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    outputs: Vec<Output>,
}

fn bytes(w: i32, h: i32) -> Result<usize, Fail> {
    // Mouse messages encode signed 16-bit client positions. Cap each
    // full-size buffer at 256 MiB even if both dimensions fit.
    if !(1..=32767).contains(&w) || !(1..=32767).contains(&h) || w * h > 64 * 1024 * 1024 {
        return Err("unsupported extent");
    }
    Ok((4 * w * h) as usize)
}

fn layout(mut outputs: Vec<Output>) -> Result<Desktop, Fail> {
    outputs.sort_unstable();
    let &([mut x, mut y, mut right, mut bottom], _) = outputs.first().ok_or("no display")?;
    let mut total = 0;
    for (i, &([l, t, r, b], _)) in outputs.iter().enumerate() {
        total += bytes(
            r.checked_sub(l).ok_or("monitor width")?,
            b.checked_sub(t).ok_or("monitor height")?,
        )?;
        if outputs[..i]
            .iter()
            .any(|&([a, c, u, v], _)| l < u && a < r && t < v && c < b)
        {
            return Err("invalid or overlapping outputs");
        }
        x = x.min(l);
        y = y.min(t);
        right = right.max(r);
        bottom = bottom.max(b);
    }
    let w = right.checked_sub(x).ok_or("display width")?;
    let h = bottom.checked_sub(y).ok_or("display height")?;
    if bytes(w, h)? != total {
        return Err("display gap");
    }
    Ok(Desktop {
        x,
        y,
        w,
        h,
        outputs,
    })
}

pub fn discover() -> Result<Desktop, Fail> {
    unsafe extern "system" fn collect(mon: HMONITOR, _: HDC, area: *mut RECT, data: isize) -> i32 {
        if area.is_null() || mon.is_null() {
            return 0;
        }
        // SAFETY: EnumDisplayMonitors calls synchronously, with a temporary
        // RECT and our exclusive, preallocated vector. No allocation or
        // panicking operation in this callback.
        let (outputs, r) = unsafe { (&mut *(data as *mut Vec<Output>), *area) };
        if outputs.len() == MAX_DISPLAYS {
            return 0;
        }
        outputs.push(([r.left, r.top, r.right, r.bottom], mon as usize));
        1
    }
    let mut outputs = Vec::<Output>::with_capacity(MAX_DISPLAYS);
    let data = std::ptr::from_mut(&mut outputs) as isize;
    // SAFETY: no clipping or HDC, and data remains valid until return.
    if unsafe { EnumDisplayMonitors(null_mut(), null(), Some(collect), data) } == 0 {
        return Err("enumerate displays");
    }
    layout(outputs)
}

struct Dib {
    bitmap: HBITMAP,
    bits: *mut u8,
    len: usize,
}

impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: uniquely owned. The DC guard is dropped first, including
        // on early returns. The pointer belongs to this bitmap.
        unsafe { DeleteObject(self.bitmap) };
    }
}

enum Storage {
    Copy(Vec<u8>),
    Direct(Dib),
}

pub struct Frozen(Storage);

impl Frozen {
    pub fn pixels(&self) -> &[u8] {
        match &self.0 {
            Storage::Copy(v) => v,
            Storage::Direct(dib) => {
                // SAFETY: capture initialized every byte, flushed GDI and
                // detached the bitmap. No writable handle escapes. The
                // slice expires before the sole owner deletes the bitmap.
                unsafe { std::slice::from_raw_parts(dib.bits, dib.len) }
            }
        }
    }
}

struct Context {
    screen: HDC,
    memory: HDC,
    previous: HGDIOBJ,
}

impl Context {
    fn close(&mut self) -> bool {
        let mut ok = true;
        // SAFETY: DCs belong to this capture thread. Restore the borrowed
        // stock object, dispose of the memory DC and release the screen DC.
        unsafe {
            if !self.previous.is_null() {
                ok &= !SelectObject(self.memory, self.previous).is_null();
                self.previous = null_mut();
            }
            if !self.memory.is_null() {
                ok &= DeleteDC(self.memory) != 0;
                self.memory = null_mut();
            }
            if !self.screen.is_null() {
                ok &= ReleaseDC(null_mut(), self.screen) == 1;
                self.screen = null_mut();
            }
        }
        ok
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        self.close();
    }
}

pub fn capture(
    d: &Desktop,
    baseline: bool,
    layered: bool,
    log: &mut Value,
) -> Result<Frozen, Fail> {
    log["capture_start"] = json!(tick());
    let len = bytes(d.w, d.h)?;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: d.w,
            biHeight: -d.h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let dib;
    let mut dc = Context {
        screen: null_mut(),
        memory: null_mut(),
        previous: null_mut(),
    };
    let rop = if layered {
        SRCCOPY | CAPTUREBLT
    } else {
        SRCCOPY
    };
    // SAFETY: valid desktop DC and private compatible DC on this thread.
    // The DIB is allocated by GDI with DWORD-aligned rows of 4*w bytes.
    // Header and out pointer are valid throughout the synchronous call.
    unsafe {
        dc.screen = GetDC(null_mut());
        if dc.screen.is_null() {
            return Err("screen DC");
        }
        dc.memory = CreateCompatibleDC(dc.screen);
        if dc.memory.is_null() {
            return Err("memory DC");
        }
        let mut bits = null_mut();
        log["dib_start"] = json!(tick());
        let bitmap = CreateDIBSection(dc.screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            return Err("DIB allocation");
        }
        dib = Dib {
            bitmap,
            bits: bits.cast(),
            len,
        };
        log["dib"] = json!(tick());
        if bits.is_null() {
            return Err("DIB pointer");
        }
        // Initialize reserved X too. No Rust references during GDI writes.
        dib.bits.write_bytes(0, len);
        dc.previous = SelectObject(dc.memory, bitmap);
        if dc.previous.is_null() {
            return Err("select DIB");
        }
        log["blit_start"] = json!(tick());
        let blit = BitBlt(dc.memory, 0, 0, d.w, d.h, dc.screen, d.x, d.y, rop);
        log["blit_end"] = json!(tick());
        let flushed = GdiFlush();
        log["flush"] = json!(tick());
        if blit == 0 || flushed == 0 {
            return Err("desktop capture");
        }
    }
    if !dc.close() {
        return Err("DC cleanup");
    }
    if discover()? != *d {
        return Err("topology changed");
    }
    let mut frame = Frozen(Storage::Direct(dib));
    log["transfer_start"] = json!(tick());
    if baseline {
        let mut copy = Vec::new();
        copy.try_reserve_exact(len)
            .map_err(|_| "image allocation")?;
        copy.extend_from_slice(frame.pixels());
        frame = Frozen(Storage::Copy(copy));
    }
    log["frozen"] = json!(tick());
    Ok(frame)
}

pub fn crop(d: &Desktop, f: &Frozen, [l, t, r, b]: [i32; 4]) -> Result<Vec<u8>, Fail> {
    let source = f.pixels();
    if bytes(d.w, d.h)? != source.len() || l < 0 || t < 0 || l >= r || t >= b || r > d.w || b > d.h
    {
        return Err("invalid crop");
    }
    let stride = d.w as usize * 4;
    let width = (r - l) as usize * 4;
    let mut out = Vec::new();
    out.try_reserve_exact(width * (b - t) as usize)
        .map_err(|_| "crop allocation")?;
    for y in t..b {
        let start = y as usize * stride + l as usize * 4;
        out.extend_from_slice(&source[start..start + width]);
    }
    // Verify against the original rows, independent of the copy offset.
    for (i, row) in source
        .chunks_exact(stride)
        .enumerate()
        .take(b as usize)
        .skip(t as usize)
    {
        let start = (i - t as usize) * width;
        if row[l as usize * 4..r as usize * 4] != out[start..start + width] {
            return Err("crop mismatch");
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gap_overlap_and_excessive_extent_fail_closed() {
        for right in [-1, 1, i32::MIN] {
            assert!(layout(vec![([-2, 0, right, 2], 1), ([0, 0, 2, 2], 2)]).is_err());
        }
        assert!(layout(vec![([0, 0, 16384, 8192], 1)]).is_err());
        assert!(layout(vec![([0, 0, 32768, 1], 1)]).is_err());
        assert!(layout(vec![]).is_err());
    }

    #[test]
    fn exact_seam_and_corner() {
        let d = layout(vec![([0, 0, 2, 2], 1), ([-2, 0, 0, 2], 2)]).unwrap();
        assert_eq!((d.x, d.y, d.w, d.h), (-2, 0, 4, 2));
        let f = Frozen(Storage::Copy((0..32).collect()));
        assert_eq!(
            crop(&d, &f, [1, 0, 3, 2]).unwrap(),
            (4..12).chain(20..28).collect::<Vec<_>>()
        );
        assert_eq!(crop(&d, &f, [3, 1, 4, 2]).unwrap(), [28, 29, 30, 31]);
        for bad in [[-1, 0, 1, 1], [1, 1, 1, 2], [0, 1, 2, 3]] {
            assert!(crop(&d, &f, bad).is_err());
        }
    }
}
