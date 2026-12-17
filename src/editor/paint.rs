//! One paint-only DIB per editor. No selection, pointer or preview graphics
//! ever enter the document. Reuse the native storage until the client resizes.
use super::{Mark, Tool, raster, viewport::View};
use kirizen::{
    image::{ImageView, Layout},
    theme::Palette,
};
use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};

fn checker(pixel: [u8; 4], x: i32, y: i32) -> [u8; 3] {
    let matte = if (x ^ y) & 8 == 0 { 220 } else { 170 };
    let [b, g, r, a] = pixel.map(u32::from);
    [b, g, r].map(|c| ((c * a + matte * (255 - a) + 127) / 255) as u8)
}

#[derive(Default)]
pub(super) struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    width: i32,
    height: i32,
    axes: Option<View>,
    x: Vec<i32>,
    y: Vec<i32>,
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: this private UI-thread DC never escapes. Deleting the DC
        // first deselects its bitmap, including after partial setup failure.
        unsafe {
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}

fn header(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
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
    }
}

impl Surface {
    fn prepare(&mut self, w: i32, h: i32) -> Result<(), ()> {
        if self.width == w && self.height == h {
            return Ok(());
        }
        if !(1..=32767).contains(&w) || !(1..=32767).contains(&h) || w * h > 16 * 1024 * 1024 {
            return Err(());
        }
        // Dispose of any old buffer before allocating a replacement. Size
        // stays zero on failure so a later valid paint can retry.
        *self = Self::default();
        // SAFETY: same-thread, top-down 32-bit DIB with exactly w*h*4 bytes
        // and no row padding. Initialize X as well. GDI keeps no header pointer.
        unsafe {
            self.dc = CreateCompatibleDC(null_mut());
            if self.dc.is_null() {
                return Err(());
            }
            let mut raw = null_mut();
            self.bitmap = CreateDIBSection(
                self.dc,
                &header(w, h),
                DIB_RGB_COLORS,
                &mut raw,
                null_mut(),
                0,
            );
            if self.bitmap.is_null() || raw.is_null() {
                return Err(());
            }
            self.bits = raw.cast();
            self.bits.write_bytes(0, (w * h * 4) as usize);
            if SelectObject(self.dc, self.bitmap).is_null() {
                return Err(());
            }
            self.width = w;
            self.height = h;
        }
        Ok(())
    }

    fn preview(&mut self, view: View, image: ImageView<'_>, drag: Option<&Mark>) -> Result<(), ()> {
        let drag = drag.filter(|mark| {
            !matches!(
                mark.tool,
                Tool::Pan | Tool::Resize | Tool::Text | Tool::Sample
            ) && !mark.points.is_empty()
        });
        if drag.is_none() && !image.has_alpha() {
            return Ok(());
        }
        if self.axes != Some(view) {
            self.axes = None;
            edges(&mut self.x, view.iw, view.w, view.left, self.width)?;
            edges(&mut self.y, view.ih, view.h, view.top, self.height)?;
            self.axes = Some(view);
        }
        // SAFETY: prepare allocated exactly these initialized bytes. Flush
        // the calling thread before this exclusive, temporary borrow. The
        // renderer below never calls GDI. No slice escapes to the caller.
        let pixels = unsafe {
            if GdiFlush() == 0 {
                return Err(());
            }
            std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize)
        };
        let row = (self.width * 4) as usize;
        let w = view.iw as u32;
        let h = view.ih as u32;
        let sample = |x: usize, y: usize| {
            let i = (y * view.iw as usize + x) * 4;
            let bytes = image.bytes();
            [bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]
        };
        if image.has_alpha() {
            for j in self.y[0]..self.y[view.ih as usize] {
                for i in self.x[0]..self.x[view.iw as usize] {
                    let (x, y) = view.pixel((i, j));
                    let start = j as usize * row + i as usize * 4;
                    pixels[start..start + 3].copy_from_slice(&checker(
                        sample(x as usize, y as usize),
                        i,
                        j,
                    ));
                }
            }
        }
        let Some(mark) = drag else { return Ok(()) };
        if matches!(mark.tool, Tool::Crop | Tool::Redact) {
            let (x, y) = mark.points[0];
            let &(u, v) = mark.points.last().ok_or(())?;
            if x.max(u) >= view.iw as u32 || y.max(v) >= view.ih as u32 {
                return Err(());
            }
            let (left, right) = (self.x[x.min(u) as usize], self.x[x.max(u) as usize + 1]);
            let (top, bottom) = (self.y[y.min(v) as usize], self.y[y.max(v) as usize + 1]);
            for j in self.y[0]..self.y[view.ih as usize] {
                for i in self.x[0]..self.x[view.iw as usize] {
                    let start = j as usize * row + i as usize * 4;
                    let rgb = &mut pixels[start..start + 3];
                    let outside = i < left || i >= right || j < top || j >= bottom;
                    if mark.tool == Tool::Redact {
                        if !outside {
                            rgb.fill(0)
                        }
                    } else if outside {
                        for c in rgb {
                            *c >>= 1;
                        }
                    } else if i == left || i + 1 == right || j == top || j + 1 == bottom {
                        rgb.fill(if (i + j) & 4 == 0 { 255 } else { 0 });
                    }
                }
            }
            return Ok(());
        }
        if matches!(mark.tool, Tool::Blur | Tool::Pixelate) {
            return raster::filter(
                image.bytes(),
                w,
                h,
                mark,
                image.has_alpha(),
                |x, y, color| {
                    let (x, y) = (x as usize, y as usize);
                    for j in self.y[y]..self.y[y + 1] {
                        for i in self.x[x]..self.x[x + 1] {
                            let start = j as usize * row + i as usize * 4;
                            if image.has_alpha() {
                                pixels[start..start + 3].copy_from_slice(&checker(color, i, j));
                            } else {
                                pixels[start..start + 3].copy_from_slice(&color[..3]);
                            }
                        }
                    }
                },
            );
        }
        raster::visit(w, h, mark, |x, y, coverage| {
            let mut color = sample(x as usize, y as usize);
            let n = if image.has_alpha() { 4 } else { 3 };
            raster::blend(&mut color[..n], mark, coverage, x, y);
            let (x, y) = (x as usize, y as usize);
            for j in self.y[y]..self.y[y + 1] {
                for i in self.x[x]..self.x[x + 1] {
                    let start = j as usize * row + i as usize * 4;
                    let rgb = &mut pixels[start..start + 3];
                    if mark.tool == Tool::Erase {
                        // Restoration requires document history. Show its
                        // footprint until release without replaying on move.
                        rgb.fill(if (i ^ j) & 4 == 0 { 220 } else { 92 });
                    } else if image.has_alpha() {
                        rgb.copy_from_slice(&checker(color, i, j))
                    } else {
                        rgb.copy_from_slice(&color[..3]);
                    }
                }
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint(
        &mut self,
        dc: HDC,
        area: RECT,
        view: View,
        image: ImageView<'_>,
        drag: Option<&Mark>,
        cursor: Option<(u32, u32)>,
        colors: Palette,
    ) -> Result<(), ()> {
        let w = area.right - area.left;
        let h = area.bottom - area.top;
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        let layout = Layout::packed(view.iw as u32, view.ih as u32).map_err(|_| ())?;
        if view.iw > 16384 || view.ih > 16384 || dc.is_null() || image.layout() != layout {
            return Err(());
        }
        self.prepare(w, h)?;
        let canvas = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        // SAFETY: the source layout matches the packed header. GDI consumes
        // its immutable address synchronously. Destination clipping is set
        // by the memory bitmap. No Rust borrow of its bits is live here.
        unsafe {
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(self.dc, colors.surface);
            if FillRect(self.dc, &canvas, brush) == 0
                || (!image.has_alpha()
                    && StretchDIBits(
                        self.dc,
                        view.left,
                        view.top,
                        view.w,
                        view.h,
                        0,
                        0,
                        view.iw,
                        view.ih,
                        image.bytes().as_ptr().cast(),
                        &header(view.iw, view.ih),
                        DIB_RGB_COLORS,
                        SRCCOPY,
                    ) <= 0)
            {
                return Err(());
            }
        }
        self.preview(view, image, drag)?;
        // SAFETY: caller lends the current paint DC. Cursor coordinates
        // and rectangles are client-local. GDI never retains their pointers.
        // Subsequent CPU writes are preceded by GdiFlush in preview().
        unsafe {
            if let Some(point) = cursor {
                let (x, y) = view.center(point);
                let brush = GetStockObject(DC_BRUSH);
                for (color, k) in [(0, 1), (0xffffff, 0)] {
                    SetDCBrushColor(self.dc, color);
                    for (dx, dy) in [(9, 0), (0, 9)] {
                        let r = RECT {
                            left: x - dx - k,
                            top: y - dy - k,
                            right: x + dx + k + 1,
                            bottom: y + dy + k + 1,
                        };
                        FillRect(self.dc, &r, brush);
                    }
                }
                SetDCBrushColor(self.dc, colors.accent);
                FrameRect(self.dc, &canvas, brush);
            }
            if BitBlt(dc, area.left, area.top, w, h, self.dc, 0, 0, SRCCOPY) == 0 {
                return Err(());
            }
        }
        Ok(())
    }
}

/// Invert View::pixel's floor division. Each adjacent edge pair delimits
/// one image pixel's visible footprint. Repeated edges skip invisible pixels.
fn edges(out: &mut Vec<i32>, len: i32, scaled: i32, offset: i32, extent: i32) -> Result<(), ()> {
    out.clear();
    out.try_reserve_exact(len as usize + 1).map_err(|_| ())?;
    for i in 0..=len {
        let edge = (i64::from(i) * i64::from(scaled) + i64::from(len) - 1) / i64::from(len);
        out.push((i64::from(offset) + edge).clamp(0, i64::from(extent)) as i32);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checker_ignores_hidden_colors() {
        assert_eq!(checker([255, 0, 0, 0], 0, 0), [220; 3]);
        assert_eq!(checker([1, 2, 3, 255], 0, 0), [1, 2, 3]);
        assert_eq!(checker([0, 0, 0, 128], 8, 0), [85; 3]);
    }
    #[test]
    fn preview_projects_the_same_pixels_as_hit_testing() {
        let mut x = Vec::new();
        for (scaled, offset) in [(33, -9), (8, 3), (13, 0), (524288, -120000)] {
            edges(&mut x, 13, scaled, offset, 20).unwrap();
            for i in 0..13 {
                for p in x[i]..x[i + 1] {
                    assert_eq!((p - offset) * 13 / scaled, i as i32)
                }
            }
        }
    }
}
