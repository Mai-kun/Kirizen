//! Rasterize once at document resolution. Undo, zoom and export all reuse
//! the same coverage values, independent of subsequent font or DPI changes.
use super::Mask;
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{Foundation::SIZE, Graphics::Gdi::*},
    core::w,
};

#[derive(Default)]
struct Surface {
    dc: HDC,
    font: HFONT,
    bitmap: HBITMAP,
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: private thread-local memory DC. Deleting it first deselects
        // our objects, including on partial initialization. Never delete stock
        // objects returned by SelectObject.
        unsafe {
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}

/// The anchor is the upper-left of the line box, including leading spaces.
/// Segoe UI is requested at a negative MM_TEXT height in image pixels.
pub(super) fn render(text: &str, size: u32) -> Result<Mask, ()> {
    if !(8..=128).contains(&size)
        || text.len() > 4096
        || text.trim().is_empty()
        || text
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}'))
    {
        return Err(());
    }
    let units: Vec<_> = text.encode_utf16().collect();
    let mut surface = Surface::default();
    // SAFETY: this private memory DC and the selected HFONT never leave this
    // thread. Both text calls use explicit counts bounded by 4096 UTF-16
    // units. The DIB is packed 32 bpp, top-down and at most 8 MiB.
    unsafe {
        surface.dc = CreateCompatibleDC(null_mut());
        if surface.dc.is_null() {
            return Err(());
        }
        surface.font = CreateFontW(
            -(size as i32),
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            OUT_TT_PRECIS.into(),
            0,
            ANTIALIASED_QUALITY.into(),
            0,
            w!("Segoe UI"),
        );
        let mut extent = SIZE::default();
        if surface.font.is_null()
            || SelectObject(surface.dc, surface.font).is_null()
            || GetTextExtentPoint32W(surface.dc, units.as_ptr(), units.len() as i32, &mut extent)
                == 0
            || !(1..=16_384).contains(&extent.cx)
            || !(1..=16_384).contains(&extent.cy)
        {
            return Err(());
        }
        // Keep a small right bearing for overhanging glyphs.
        let width = (extent.cx as u32 + size / 4).min(16_384);
        let height = extent.cy as u32;
        let count = (width * height) as usize;
        if count > 2 << 20 {
            return Err(());
        }
        let mut coverage = Vec::new();
        coverage.try_reserve_exact(count).map_err(|_| ())?;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -extent.cy,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        surface.bitmap =
            CreateDIBSection(surface.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if surface.bitmap.is_null() || bits.is_null() {
            return Err(());
        }
        let bits = bits.cast::<u8>();
        bits.write_bytes(0, count * 4);
        if SelectObject(surface.dc, surface.bitmap).is_null()
            || SetTextColor(surface.dc, 0xffffff) == CLR_INVALID
            || SetBkColor(surface.dc, 0) == CLR_INVALID
            || ExtTextOutW(
                surface.dc,
                0,
                0,
                0,
                null(),
                units.as_ptr(),
                units.len() as u32,
                null(),
            ) == 0
            || GdiFlush() == 0
        {
            return Err(());
        }
        // The entire buffer was initialized before selection. GDI has flushed
        // and no further drawing or deletion occurs during this borrow.
        // Collapse RGB to grayscale, excluding the reserved X byte.
        let pixels = std::slice::from_raw_parts(bits, count * 4);
        coverage.extend(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| ((u16::from(p[0]) + u16::from(p[1]) + u16::from(p[2]) + 1) / 3) as u8),
        );
        if coverage.iter().all(|&v| v == 0) {
            return Err(());
        }
        Ok(Mask {
            width,
            height,
            coverage,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyrillic_annotation_has_ink_and_background() {
        let mask = render("Снимок Ёж 42", 32).unwrap();
        assert_eq!(mask.coverage.len(), (mask.width * mask.height) as usize);
        assert!(mask.coverage.contains(&0));
        assert!(mask.coverage.iter().any(|&v| v > 127));
        assert!(mask.width > render("Ё", 32).unwrap().width);
    }

    #[test]
    fn reject_empty_multiline_and_excessive_text() {
        for text in ["", "  ", "x\r\ny", "a\0b"] {
            assert!(render(text, 16).is_err());
        }
        assert!(render("a", 129).is_err());
        assert!(render(&"a".repeat(4097), 16).is_err());
    }
}
