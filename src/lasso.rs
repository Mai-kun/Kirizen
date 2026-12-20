//! A closed path in physical image coordinates. Polygon vertices are grid
//! corners. Fill samples are pixel centers, with half-open intervals on
//! ties. Sorting the intersections by (row, column) gives even-odd spans,
//! including for self-intersections. No pixel or GDI data lives in a mask.
use kirizen::image::{OwnedImage, Rect};

type Point = (u32, u32);
const MAX_POINTS: usize = 8192;
const MAX_CROSSINGS: usize = 131072;
#[cfg(windows)]
pub(crate) const SCRATCH: usize =
    MAX_POINTS * size_of::<Point>() + MAX_CROSSINGS * size_of::<[u16; 2]>();

#[derive(Default)]
pub(crate) struct Path {
    points: Vec<Point>,
    #[cfg(any(windows, test))]
    extent: Option<Rect>,
}

impl Path {
    #[cfg(any(windows, test))]
    pub fn clear(&mut self) -> Option<Rect> {
        self.points.clear();
        self.extent.take()
    }

    /// Append to the visible trace only. Publication remains disarmed until
    /// the mouse button is released and a non-empty polygon was rasterized.
    #[cfg(any(windows, test))]
    pub fn push(&mut self, p: Point, display: &mut [u8], width: u32) -> Result<(), ()> {
        if self.points.last() == Some(&p) {
            return Ok(());
        }
        if self.points.len() == MAX_POINTS || p.0 >= width || width > 32767 || p.1 >= 32767 {
            return Err(());
        }
        if self.points.capacity() == 0 {
            self.points.try_reserve_exact(MAX_POINTS).map_err(|_| ())?;
        }
        let [l, t, r, b] = self.extent.map_or([p.0, p.1, 0, 0], Rect::bounds);
        self.extent = Some(
            Rect::new(l.min(p.0), t.min(p.1), r.max(p.0 + 1), b.max(p.1 + 1)).map_err(|_| ())?,
        );
        let (x, y) = self.points.last().copied().unwrap_or(p);
        self.points.push(p);
        let steps = x.abs_diff(p.0).max(y.abs_diff(p.1)).max(1);
        for i in 0..=steps {
            let lerp = |a, b| (a * (steps - i) + b * i + steps / 2) / steps;
            let offset = ((lerp(y, p.1) * width + lerp(x, p.0)) as usize) * 4;
            let pixel = display.get_mut(offset..offset + 4).ok_or(())?;
            pixel.fill(255);
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    pub fn polygon(points: Vec<Point>) -> Result<Mask, ()> {
        if points.len() > MAX_POINTS || points.iter().any(|&(x, y)| x >= 32767 || y >= 32767) {
            return Err(());
        }
        Self {
            points,
            #[cfg(test)]
            extent: None,
        }
        .finish()
    }

    pub fn finish(&self) -> Result<Mask, ()> {
        if self.points.len() < 3 {
            return Err(());
        }
        let edges = || self.points.iter().zip(self.points.iter().cycle().skip(1));
        let count = edges()
            .map(|(a, b)| a.1.abs_diff(b.1) as usize)
            .sum::<usize>();
        if count == 0 || count > MAX_CROSSINGS {
            return Err(());
        }
        let mut crossings = Vec::new();
        crossings.try_reserve_exact(count).map_err(|_| ())?;
        for (&a, &b) in edges() {
            let ((x, y), (u, v)) = if a.1 <= b.1 { (a, b) } else { (b, a) };
            let dy = i64::from(v - y);
            let dx = i64::from(u) - i64::from(x);
            for row in y..v {
                // First pixel whose center lies at or to the right of this edge.
                // ceil(intersection - 0.5), with exact integer rounding.
                let numerator = 2 * i64::from(x) * dy + (2 * i64::from(row - y) + 1) * dx;
                let col = (numerator + dy - 1) / (2 * dy);
                crossings.push([row as u16, col as u16]);
            }
        }
        crossings.sort_unstable();
        // Drop zero-width pairs. Keep the remaining spans and crop only
        // to the bounding box of the pixels actually inside the polygon.
        let mut bounds = [u32::MAX, u32::MAX, 0, 0];
        let mut n = 0;
        if !crossings.len().is_multiple_of(2) {
            return Err(());
        }
        for i in (0..crossings.len()).step_by(2) {
            let [y, l] = crossings[i];
            let [row, r] = crossings[i + 1];
            if y != row {
                return Err(());
            }
            if l == r {
                continue;
            }
            crossings[n] = [y, l];
            crossings[n + 1] = [y, r];
            n += 2;
            bounds[0] = bounds[0].min(u32::from(l));
            bounds[1] = bounds[1].min(u32::from(y));
            bounds[2] = bounds[2].max(u32::from(r));
            bounds[3] = bounds[3].max(u32::from(y) + 1);
        }
        crossings.truncate(n);
        let [l, t, r, b] = bounds;
        let rect = Rect::new(l, t, r, b).map_err(|_| ())?;
        Ok(Mask { rect, crossings })
    }
}

pub(crate) struct Mask {
    pub rect: Rect,
    crossings: Vec<[u16; 2]>,
}

impl Mask {
    /// Preview on white. Output keeps straight alpha. Both use hard
    /// pixel-center coverage and the same packed crop-relative spans.
    fn spans(&self) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        let [l, t, _, _] = self.rect.bounds();
        self.crossings.as_chunks::<2>().0.iter().map(move |pair| {
            (
                (u32::from(pair[0][0]) - t) as usize,
                (u32::from(pair[0][1]) - l) as usize,
                (u32::from(pair[1][1]) - l) as usize,
            )
        })
    }

    #[cfg(any(windows, test))]
    pub fn preview(&self, source: &[u8], display: &mut [u8], stride: usize) {
        let [l, t, r, b] = self.rect.bounds().map(|v| v as usize);
        for y in t..b {
            display[y * stride + l * 4..y * stride + r * 4].fill(255);
        }
        for (row, left, right) in self.spans() {
            let start = (row + t) * stride + l * 4;
            let span = start + left * 4..start + right * 4;
            display[span.clone()].copy_from_slice(&source[span]);
        }
    }

    pub fn apply(self, image: &mut OwnedImage) -> Result<(), ()> {
        let [l, t, r, b] = self.rect.bounds();
        let layout = image.view().layout();
        if image.has_alpha() || layout.width() != r - l || layout.height() != b - t {
            return Err(());
        }
        image.make_opaque_bgra();
        let pixels = image.pixels_mut();
        let mut pos = 0;
        for (row, left, right) in self.spans() {
            let offset = row * layout.stride();
            pixels[pos..offset + left * 4].fill(0);
            pos = offset + right * 4;
        }
        pixels[pos..].fill(0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concave_shape_matches_preview_and_excludes_all_channels() {
        let source: Vec<_> = (0..100u8).collect();
        let mut display = vec![0; 100];
        let mut path = Path::default();
        for p in [(1, 1), (4, 1), (4, 2), (2, 2), (2, 4), (1, 4)] {
            path.push(p, &mut display, 5).unwrap();
        }
        let mask = path.finish().unwrap();
        assert_eq!(mask.rect.bounds(), [1, 1, 4, 4]);
        mask.preview(&source, &mut display, 20);
        let mut image = OwnedImage::from_packed(5, 5, source)
            .unwrap()
            .view()
            .crop(mask.rect)
            .unwrap();
        mask.apply(&mut image).unwrap();
        assert!(image.has_alpha());
        let preview = image.view().on_white().unwrap();
        for y in 0..3 {
            let dest = &image.view().bytes()[12 * y..12 * y + 12];
            for x in 0..3 {
                let i = 12 * y + 4 * x;
                let j = 24 + 20 * y + 4 * x;
                assert_eq!(&preview.view().bytes()[i..i + 3], &display[j..j + 3]);
                assert_eq!(dest[4 * x + 3], if x == 0 || y == 0 { 255 } else { 0 });
            }
            if y != 0 {
                assert_eq!(dest[4..], [0; 8]);
            }
        }
    }

    #[test]
    fn rejects_empty_and_limits_and_wrong_shape() {
        let mut path = Path::default();
        let mut pixels = [0; 64];
        for i in 0..3 {
            path.push((i, 1), &mut pixels, 4).unwrap();
        }
        assert!(path.finish().is_err());
        assert!(path.push((4, 1), &mut pixels, 4).is_err());
        path.clear();
        for p in [(0, 0), (2, 0), (2, 1), (0, 1)] {
            path.push(p, &mut pixels, 4).unwrap();
        }
        let mut wrong = OwnedImage::from_packed(1, 2, vec![0; 8]).unwrap();
        assert!(path.finish().unwrap().apply(&mut wrong).is_err());
        assert_eq!(wrong.view().bytes(), &[0; 8]);
    }
}
