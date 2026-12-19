//! Antialiased control artwork in physical pixels. Build only the shape's
//! premultiplied BGRA source. GDI composites it through the caller's clip.

use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};

fn extent(r: RECT) -> Option<(i32, i32)> {
    let w = r.right.checked_sub(r.left)?;
    let h = r.bottom.checked_sub(r.top)?;
    // At most 8 MiB of temporary pixels, including high DPI controls.
    (w > 0 && h > 0 && i64::from(w) * i64::from(h) <= 2 * 1024 * 1024).then_some((w, h))
}

unsafe fn paint(dc: HDC, r: RECT, pixel: impl Fn(i32, i32) -> u32) {
    let Some((w, h)) = extent(r) else { return };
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
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: the UI thread lends dc for this call. The private top-down
    // 32-bit DIB has exactly w*h DWORDs with no padding. Initialize them
    // before selection and never access them while GDI uses the bitmap.
    // Only the temporary DC changes selections. Destroy it before freeing
    // the bitmap, including on failure to restore the stock selection.
    unsafe {
        let src = CreateCompatibleDC(dc);
        if src.is_null() {
            return;
        }
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bitmap.is_null() && !bits.is_null() {
            for y in 0..h {
                for x in 0..w {
                    bits.cast::<u32>()
                        .add((y * w + x) as usize)
                        .write(pixel(x, y));
                }
            }
            let old = SelectObject(src, bitmap);
            if !old.is_null() {
                GdiAlphaBlend(dc, r.left, r.top, w, h, src, 0, 0, w, h, blend);
                SelectObject(src, old);
            }
        }
        DeleteDC(src);
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
    }
}

// The signed distance to the edge runs from -0.5 to 0.5 across one pixel.
fn coverage(inside: f32) -> u32 {
    ((inside + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u32
}

// COLORREF to premultiplied BGRA, with disjoint fill and border coverage.
fn pixel(fill: u32, a: u32, edge: u32, b: u32) -> u32 {
    let channel =
        |shift: u32| (((fill >> shift) & 255) * a + ((edge >> shift) & 255) * b + 127) / 255;
    ((a + b) << 24) | (channel(0) << 16) | (channel(8) << 8) | channel(16)
}

/// Fill a rounded rectangle with an optional inward stroke. Radius is in
/// pixels and clamps to half the short side. Colors are COLORREF values.
///
/// # Safety
/// Lend a live UI or memory DC on its owning thread for this call, with
/// physical pixel coordinates and no concurrent access to its bitmap.
pub unsafe fn round(dc: HDC, r: RECT, radius: i32, fill: u32, stroke: u32, width: i32) {
    let (Some(w), Some(h)) = (r.right.checked_sub(r.left), r.bottom.checked_sub(r.top)) else {
        return;
    };
    if w <= 0 || h <= 0 || w > 32768 || h > 32768 {
        return;
    }
    let radius = (radius.max(0) as f32).min(w.min(h) as f32 * 0.5);
    let width = width.max(0) as f32;
    let shade = |x: i32, y: i32| {
        let dx = x.min(w - x - 1) as f32 + 0.5;
        let dy = y.min(h - y - 1) as f32 + 0.5;
        let inside = if dx < radius && dy < radius {
            let u = radius - dx;
            let v = radius - dy;
            radius - (u * u + v * v).sqrt()
        } else {
            dx.min(dy)
        };
        let inner = coverage(inside - width);
        pixel(fill, inner, stroke, coverage(inside) - inner)
    };
    // Tile large dialog surfaces rather than dropping the keyboard focus cue.
    let rows = (2 * 1024 * 1024 / w).min(h);
    for y in (0..h).step_by(rows as usize) {
        let tile = RECT {
            top: r.top + y,
            bottom: r.top + (y + rows).min(h),
            ..r
        };
        // SAFETY: same thread-local DC borrow, tiles fit the checked budget.
        unsafe { paint(dc, tile, |x, dy| shade(x, y + dy)) }
    }
}

/// Stroke an icon path of 2–64 points with round caps and joins. Colors
/// are COLORREF values. Duplicate vertices contribute a single round cap.
///
/// # Safety
/// Lend a live UI or memory DC on its owning thread for this call, with
/// physical pixel coordinates and no concurrent access to its bitmap.
pub unsafe fn line(dc: HDC, points: &[(i32, i32)], color: u32, width: i32) {
    if !(2..=64).contains(&points.len()) || width <= 0 {
        return;
    }
    let pad = width / 2 + 1;
    let mut r = RECT {
        left: i32::MAX,
        top: i32::MAX,
        right: i32::MIN,
        bottom: i32::MIN,
    };
    for &(x, y) in points {
        r.left = r.left.min(x.saturating_sub(pad));
        r.top = r.top.min(y.saturating_sub(pad));
        r.right = r.right.max(x.saturating_add(pad));
        r.bottom = r.bottom.max(y.saturating_add(pad));
    }
    if extent(r).is_none() {
        return;
    }
    // Align odd widths to pixel centers, even widths to pixel boundaries.
    let offset = if width % 2 == 0 { 0.5 } else { 0.0 };
    let shade = |x: i32, y: i32| {
        let mut nearest = f32::INFINITY;
        for pair in points.windows(2) {
            let (ax, ay) = pair[0];
            let vx = (pair[1].0 - ax) as f32;
            let vy = (pair[1].1 - ay) as f32;
            let dx = (r.left + x - ax) as f32 + offset;
            let dy = (r.top + y - ay) as f32 + offset;
            let t = ((dx * vx + dy * vy) / (vx * vx + vy * vy).max(1.0)).clamp(0.0, 1.0);
            let u = dx - t * vx;
            let v = dy - t * vy;
            nearest = nearest.min(u * u + v * v);
        }
        pixel(color, coverage(width as f32 * 0.5 - nearest.sqrt()), 0, 0)
    };
    // SAFETY: forward the same thread-local DC borrow and checked bounds.
    unsafe { paint(dc, r, shade) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_converts_colorref_and_preserves_partial_alpha() {
        assert_eq!(pixel(0x0000ff, coverage(0.0), 0, 0), 0x80800000);
        assert_eq!(pixel(0xff0000, 128, 0x00ff00, 127), 0xff007f80);
        assert_eq!(pixel(0xffffff, coverage(-0.5), 0, 0), 0);
    }

    #[test]
    fn reject_empty_overflowing_and_excessive_surfaces() {
        let mut r = RECT::default();
        assert!(extent(r).is_none());
        r.bottom = 1;
        r.left = i32::MIN;
        assert!(extent(r).is_none());
        r.left = -2048;
        r.bottom = 1024;
        assert_eq!(extent(r), Some((2048, 1024)));
        r.bottom += 1;
        assert!(extent(r).is_none());
    }

    #[test]
    fn synthetic_dpi_edge_coverage() {
        for dpi in [96, 120, 144, 192] {
            let px = |v: i32| (v * dpi + 48) / 96;
            // SAFETY: private compatible bitmap, only synthetic geometry, no screen read.
            let (edges, center) = unsafe {
                let dc = CreateCompatibleDC(null_mut());
                assert!(!dc.is_null());
                let (w, h) = (px(40), px(20));
                let info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits = null_mut();
                let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                let old = SelectObject(dc, dib);
                assert!(!old.is_null());
                PatBlt(dc, 0, 0, w, h, BLACKNESS);
                round(
                    dc,
                    RECT {
                        left: 0,
                        top: 0,
                        right: w,
                        bottom: h,
                    },
                    px(10),
                    0xffffff,
                    0,
                    0,
                );
                let mut edges = 0;
                for y in 0..h {
                    for x in 0..w {
                        if (1..255).contains(&(GetPixel(dc, x, y) & 255)) {
                            edges += 1;
                        }
                    }
                }
                let center = GetPixel(dc, w / 2, h / 2);
                SelectObject(dc, old);
                DeleteDC(dc);
                DeleteObject(dib);
                (edges, center)
            };
            assert!(edges >= px(8));
            assert_eq!(center, 0xffffff);
        }
    }

    #[test]
    fn curves_and_round_joins_over_synthetic_pixels() {
        // SAFETY: this test owns a private memory DC and DIB on one thread.
        // The DIB only receives synthetic drawing. Read pixels through GDI,
        // restore the stock selection and free both handles before asserting.
        let samples = unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 16,
                    biHeight: -16,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = null_mut();
            let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = SelectObject(dc, dib);
            if old.is_null() {
                DeleteDC(dc);
                if !dib.is_null() {
                    DeleteObject(dib);
                }
                panic!("could not select test DIB");
            }
            PatBlt(dc, 0, 0, 16, 16, BLACKNESS);
            let r = RECT {
                left: 0,
                top: 0,
                right: 16,
                bottom: 16,
            };
            round(dc, r, 5, 0xff0000, 0xff, 1);
            let face = [
                GetPixel(dc, 0, 0),
                GetPixel(dc, 2, 0),
                GetPixel(dc, 8, 0),
                GetPixel(dc, 8, 8),
            ];
            line(dc, &[(5, 5), (8, 8), (8, 8), (11, 5)], 0xff00, 1);
            let join = GetPixel(dc, 8, 8);
            let edge = GetPixel(dc, 6, 5);
            SelectObject(dc, old);
            DeleteDC(dc);
            DeleteObject(dib);
            (face, join, edge)
        };
        let ([corner, curve, stroke, fill], join, edge) = samples;
        assert_eq!((corner, stroke, fill, join), (0, 0xff, 0xff0000, 0xff00));
        assert!((1..255).contains(&curve));
        assert!((1..255).contains(&((edge >> 8) & 255)));
        assert!((1..255).contains(&(edge >> 16)));
    }
}
