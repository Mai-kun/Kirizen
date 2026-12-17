//! Checked, top-down BGRX8 or straight (unassociated) BGRA8 images. Byte
//! three is reserved unless the view explicitly reports an alpha channel.

use std::fmt;

/// Per operation, including the source's row padding and one simultaneous crop.
/// A caller retaining other results must account for those separately.
pub const MAX_LIVE_BYTES: usize = 256 * 1024 * 1024;
const PIXEL_BYTES: usize = 4;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ImageError {
    EmptyImage,
    InvalidStride,
    StorageMismatch,
    LayoutMismatch,
    InvalidRect,
    OutOfBounds,
    Overflow,
    BudgetExceeded,
    AllocationFailed,
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmptyImage => "image dimensions must be positive",
            Self::InvalidStride => "stride is shorter than a pixel row",
            Self::StorageMismatch => "storage extent does not match the layout",
            Self::LayoutMismatch => "image layout differs from the expected source",
            Self::InvalidRect => "empty or inverted selection",
            Self::OutOfBounds => "coordinate outside image",
            Self::Overflow => "image arithmetic overflow",
            Self::BudgetExceeded => "live image byte budget exceeded",
            Self::AllocationFailed => "could not allocate crop",
        })
    }
}

impl std::error::Error for ImageError {}

fn row_bytes(width: u32) -> Result<usize, ImageError> {
    (width as usize)
        .checked_mul(PIXEL_BYTES)
        .ok_or(ImageError::Overflow)
}

/// A four-byte layout with an exact stride for every row, including the last.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Layout {
    width: u32,
    height: u32,
    stride: usize,
    byte_len: usize,
}

impl Layout {
    pub fn new(width: u32, height: u32, stride: usize) -> Result<Self, ImageError> {
        if width == 0 || height == 0 {
            return Err(ImageError::EmptyImage);
        }
        if stride < row_bytes(width)? {
            return Err(ImageError::InvalidStride);
        }
        let byte_len = stride
            .checked_mul(height as usize)
            .ok_or(ImageError::Overflow)?;
        if byte_len > MAX_LIVE_BYTES {
            return Err(ImageError::BudgetExceeded);
        }
        Ok(Self {
            width,
            height,
            stride,
            byte_len,
        })
    }

    pub fn packed(width: u32, height: u32) -> Result<Self, ImageError> {
        Self::new(width, height, row_bytes(width)?)
    }

    pub fn width(self) -> u32 {
        self.width
    }
    pub fn height(self) -> u32 {
        self.height
    }
    pub fn stride(self) -> usize {
        self.stride
    }
    pub fn byte_len(self) -> usize {
        self.byte_len
    }

    /// Convert a physical desktop pixel to an image-local pixel. The origin
    /// belongs to the source rather than to images in general.
    pub fn local_pixel(
        self,
        origin: (i32, i32),
        point: (i32, i32),
    ) -> Result<(u32, u32), ImageError> {
        let axis = |start: i32, pos: i32, extent: u32| {
            pos.checked_sub(start)
                .and_then(|d| u32::try_from(d).ok())
                .filter(|&d| d < extent)
                .ok_or(ImageError::OutOfBounds)
        };
        Ok((
            axis(origin.0, point.0, self.width)?,
            axis(origin.1, point.1, self.height)?,
        ))
    }

    fn crop_layout(self, rect: Rect) -> Result<Self, ImageError> {
        let [l, t, r, b] = rect.bounds();
        if r > self.width || b > self.height {
            return Err(ImageError::OutOfBounds);
        }
        // Rect construction guarantees strictly ordered endpoints.
        let output = Self::packed(r - l, b - t)?;
        let live = self
            .byte_len
            .checked_add(output.byte_len)
            .ok_or(ImageError::Overflow)?;
        if live > MAX_LIVE_BYTES {
            return Err(ImageError::BudgetExceeded);
        }
        Ok(output)
    }
}

/// Image-local half-open rectangle. Bounds are checked against the source at crop time.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Rect([u32; 4]);

impl Rect {
    pub fn new(left: u32, top: u32, right: u32, bottom: u32) -> Result<Self, ImageError> {
        if left >= right || top >= bottom {
            return Err(ImageError::InvalidRect);
        }
        Ok(Self([left, top, right, bottom]))
    }

    /// Both drag endpoints are included, so a click selects one pixel.
    pub fn from_drag((x, y): (u32, u32), (u, v): (u32, u32)) -> Result<Self, ImageError> {
        Self::new(
            x.min(u),
            y.min(v),
            x.max(u).checked_add(1).ok_or(ImageError::Overflow)?,
            y.max(v).checked_add(1).ok_or(ImageError::Overflow)?,
        )
    }

    pub fn bounds(self) -> [u32; 4] {
        self.0
    }
}

/// An immutable borrow of fully initialized bytes. Never infer shape from length.
#[derive(Copy, Clone)]
pub struct ImageView<'a> {
    layout: Layout,
    bytes: &'a [u8],
    alpha: bool,
}

impl<'a> ImageView<'a> {
    /// The caller supplies the actual storage layout. Use `validate_layout`
    /// when binding this view to independently supplied source metadata.
    pub fn new(layout: Layout, bytes: &'a [u8]) -> Result<Self, ImageError> {
        if bytes.len() != layout.byte_len {
            return Err(ImageError::StorageMismatch);
        }
        Ok(Self {
            layout,
            bytes,
            alpha: false,
        })
    }

    /// Borrow straight BGRA8 samples. Never call this on a native BGRX DIB.
    pub fn bgra(layout: Layout, bytes: &'a [u8]) -> Result<Self, ImageError> {
        let mut view = Self::new(layout, bytes)?;
        view.alpha = true;
        Ok(view)
    }

    pub fn has_alpha(self) -> bool {
        self.alpha
    }

    pub fn validate_layout(self, expected: Layout) -> Result<(), ImageError> {
        if self.layout != expected {
            return Err(ImageError::LayoutMismatch);
        }
        Ok(())
    }

    pub fn layout(self) -> Layout {
        self.layout
    }

    /// Full underlying extent, including any padding.
    pub fn bytes(self) -> &'a [u8] {
        self.bytes
    }

    /// Copy only the requested pixels into an independent packed image.
    pub fn crop(self, rect: Rect) -> Result<OwnedImage, ImageError> {
        let layout = self.layout.crop_layout(rect)?;
        let [left, top, right, _] = rect.bounds();
        let range = row_bytes(left)?..row_bytes(right)?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(layout.byte_len)
            .map_err(|_| ImageError::AllocationFailed)?;
        // The layout validates a nonzero stride and complete rows. crop_layout
        // proves right * 4 <= source stride and that all selected rows exist.
        for row in self
            .bytes
            .chunks_exact(self.layout.stride)
            .skip(top as usize)
            .take(layout.height as usize)
        {
            bytes.extend_from_slice(&row[range.clone()]);
        }
        Ok(OwnedImage {
            layout,
            bytes,
            alpha: self.alpha,
        })
    }

    /// Explicit conversion to opaque BGRX on white, in sample space.
    /// Retaining both images must fit the normal crop budget.
    pub fn on_white(self) -> Result<OwnedImage, ImageError> {
        let mut image = self.crop(Rect::new(0, 0, self.layout.width, self.layout.height)?)?;
        if self.alpha {
            for px in image.bytes.as_chunks_mut::<4>().0 {
                let a = u16::from(px[3]);
                for v in &mut px[..3] {
                    *v = 255 - ((u16::from(255 - *v) * a + 127) / 255) as u8;
                }
                px[3] = 0;
            }
            image.alpha = false;
        }
        Ok(image)
    }
}

/// A packed crop, independent of the source buffer and native capture handles.
pub struct OwnedImage {
    layout: Layout,
    bytes: Vec<u8>,
    alpha: bool,
}

impl OwnedImage {
    /// Mutable pixel content, without authority to resize or alter the layout.
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.bytes
    }

    /// Take ownership of exactly one packed, top-down BGRX image.
    pub fn from_packed(width: u32, height: u32, bytes: Vec<u8>) -> Result<Self, ImageError> {
        let layout = Layout::packed(width, height)?;
        ImageView::new(layout, &bytes)?;
        Ok(Self {
            layout,
            bytes,
            alpha: false,
        })
    }

    /// Take ownership of packed straight BGRA8. Ignore fully transparent
    /// colors when displaying or publishing untrusted pixel buffers.
    pub fn from_bgra(width: u32, height: u32, bytes: Vec<u8>) -> Result<Self, ImageError> {
        let mut image = Self::from_packed(width, height, bytes)?;
        image.alpha = true;
        Ok(image)
    }

    pub fn has_alpha(&self) -> bool {
        self.alpha
    }

    /// Initialize coverage before masking an opaque desktop selection.
    pub fn make_opaque_bgra(&mut self) {
        for pixel in self.bytes.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        self.alpha = true;
    }

    pub fn view(&self) -> ImageView<'_> {
        ImageView {
            layout: self.layout,
            bytes: &self.bytes,
            alpha: self.alpha,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_is_explicit_and_survives_cropping() {
        let source = [0, 0, 0, 128, 9, 8, 7, 0, 22];
        let layout = Layout::new(2, 1, 9).unwrap();
        let raw = ImageView::new(layout, &source).unwrap();
        let alpha = ImageView::bgra(layout, &source).unwrap();
        assert!(!raw.has_alpha());
        assert_eq!(raw.on_white().unwrap().view().bytes(), &source[..8]);
        let crop = alpha.crop(Rect::new(0, 0, 2, 1).unwrap()).unwrap();
        assert!(crop.has_alpha() && crop.view().has_alpha());
        let white = crop.view().on_white().unwrap();
        assert!(!white.has_alpha());
        assert_eq!(white.view().bytes(), &[127, 127, 127, 0, 255, 255, 255, 0]);
    }

    #[test]
    fn single_pixel_preserves_bgr_and_reserved_byte() {
        for x in [0, 7, 255] {
            let pixel = [10, 23, 35, x];
            let view = ImageView::new(Layout::packed(1, 1).unwrap(), &pixel).unwrap();
            let rect = Rect::from_drag((0, 0), (0, 0)).unwrap();
            assert_eq!(rect.bounds(), [0, 0, 1, 1]);
            assert_eq!(view.crop(rect).unwrap().view().bytes(), pixel);
        }
    }

    #[test]
    fn reverse_seam_crop_outlives_padded_source() {
        let layout = Layout::new(4, 3, 20).unwrap();
        let origin = (-2, -1);
        let start = layout.local_pixel(origin, (0, 1)).unwrap();
        let end = layout.local_pixel(origin, (-1, 0)).unwrap();
        let rect = Rect::from_drag(start, end).unwrap();
        assert_eq!(rect.bounds(), [1, 1, 3, 3]);
        let crop = {
            let data: Vec<u8> = (0..60).collect();
            ImageView::new(layout, &data).unwrap().crop(rect).unwrap()
        };
        assert_eq!(crop.view().layout(), Layout::packed(2, 2).unwrap());
        assert_eq!(
            crop.view().bytes(),
            (24..32).chain(44..52).collect::<Vec<u8>>()
        );
    }

    #[test]
    fn layout_is_more_than_byte_length() {
        let layout = Layout::packed(2, 2).unwrap();
        for len in [15, 17] {
            assert!(matches!(
                ImageView::new(layout, &[0; 17][..len]),
                Err(ImageError::StorageMismatch)
            ));
        }
        let view = ImageView::new(layout, &[0; 16]).unwrap();
        for wrong in [Layout::packed(4, 1).unwrap(), Layout::new(1, 2, 8).unwrap()] {
            assert_eq!(layout.byte_len(), wrong.byte_len());
            assert_eq!(view.validate_layout(wrong), Err(ImageError::LayoutMismatch));
        }
    }

    #[test]
    fn invalid_geometry_never_clamps() {
        let layout = Layout::packed(4, 2).unwrap();
        assert_eq!(Layout::packed(0, 1), Err(ImageError::EmptyImage));
        assert_eq!(Layout::packed(1, 0), Err(ImageError::EmptyImage));
        assert_eq!(Layout::new(4, 2, 15), Err(ImageError::InvalidStride));
        assert_eq!(Layout::new(1, 2, usize::MAX), Err(ImageError::Overflow));
        assert_eq!(
            Rect::from_drag((1, u32::MAX), (0, 0)),
            Err(ImageError::Overflow)
        );
        for [l, t, r, b] in [[0, 0, 0, 1], [0, 2, 1, 2], [2, 0, 1, 1], [0, 1, 1, 0]] {
            assert_eq!(Rect::new(l, t, r, b), Err(ImageError::InvalidRect));
        }
        for point in [(-3, 0), (2, 0), (-1, 2), (i32::MAX, 0)] {
            assert_eq!(
                layout.local_pixel((-2, 0), point),
                Err(ImageError::OutOfBounds)
            );
        }
        let view = ImageView::new(layout, &[0; 32]).unwrap();
        for [r, b] in [[5, 1], [1, 3], [u32::MAX, 2]] {
            assert!(matches!(
                view.crop(Rect::new(0, 0, r, b).unwrap()),
                Err(ImageError::OutOfBounds)
            ));
        }
    }

    #[test]
    fn budget_includes_source_padding_and_output_before_allocation() {
        assert_eq!(Layout::packed(8192, 8193), Err(ImageError::BudgetExceeded));
        let pixel = Rect::new(0, 0, 1, 1).unwrap();
        let full = Layout::new(1, 1, MAX_LIVE_BYTES).unwrap();
        assert_eq!(full.crop_layout(pixel), Err(ImageError::BudgetExceeded));
        let fits = Layout::new(1, 1, MAX_LIVE_BYTES - 4).unwrap();
        assert_eq!(fits.crop_layout(pixel), Layout::packed(1, 1));
    }
}
