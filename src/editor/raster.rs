//! Deterministic image-space compositing. All coordinates represent pixel centers.
//! Each stroke contributes opacity once, even at joins and self-intersections.

use super::{Mark, Tool};
use kirizen::image::Rect;

const EDGE: u32 = 16384;
const PIXELS: u32 = 16 * 1024 * 1024;
type Point = (i32, i32);

/// Conservative damage rectangle, including round ends and arrow wings.
pub(super) fn bounds(w: u32, h: u32, mark: &Mark) -> Result<Rect, ()> {
    if !(1..=EDGE).contains(&w)
        || !(1..=EDGE).contains(&h)
        || w * h > PIXELS
        || !(1..=64).contains(&mark.width)
        || mark.opacity == 0
        || mark.color > 0xffffff
        || !(1..=8192).contains(&mark.points.len())
        || mark.points.iter().any(|&(x, y)| x >= w || y >= h)
    {
        return Err(());
    }
    let (x, y) = mark.points[0];
    if mark.tool == Tool::Text {
        let m = mark.mask.as_ref().ok_or(())?;
        if !(1..=EDGE).contains(&m.width)
            || !(1..=EDGE).contains(&m.height)
            || m.width * m.height > PIXELS
            || (m.width * m.height) as usize != m.coverage.len()
        {
            return Err(());
        }
        return Rect::new(x, y, w.min(x + m.width), h.min(y + m.height)).map_err(|_| ());
    }
    if mark.mask.is_some() {
        return Err(());
    }
    let end = *mark.points.last().ok_or(())?;
    let mut left = x.min(end.0);
    let mut right = x.max(end.0);
    let mut top = y.min(end.1);
    let mut bottom = y.max(end.1);
    let pad = match mark.tool {
        Tool::Pen | Tool::Highlight | Tool::Erase => {
            // Bound work independently from allocation size for very long zigzags.
            let mut steps = 1u64;
            let mut prev = (x, y);
            for &(a, b) in &mark.points {
                steps += a.abs_diff(prev.0).max(b.abs_diff(prev.1)) as u64;
                prev = (a, b);
                left = left.min(a);
                right = right.max(a);
                top = top.min(b);
                bottom = bottom.max(b);
            }
            if steps * mark.width as u64 > 4_194_304 {
                return Err(());
            }
            mark.width / 2
        }
        Tool::Arrow => 2 * head_length(mark) + mark.width,
        Tool::Line => mark.width / 2,
        Tool::Ellipse | Tool::Rectangle => 0,
        _ => return Err(()),
    };
    Rect::new(
        left.saturating_sub(pad),
        top.saturating_sub(pad),
        w.min(right + 1 + pad),
        h.min(bottom + 1 + pad),
    )
    .map_err(|_| ())
}

fn head_length(mark: &Mark) -> u32 {
    8 + mark.width * 3
}

/// For each scanline of a round brush, stamp a run of at most 64 bits.
/// Even diameters center half a pixel to the right and below the anchor.
struct Stroke {
    bits: Vec<u64>,
    rect: Rect,
    spans: [(i32, i32, i32); 64],
    diameter: usize,
}

impl Stroke {
    fn new(rect: Rect, diameter: i32) -> Result<Self, ()> {
        let [l, t, r, b] = rect.bounds();
        let words = (((r - l) * (b - t)) as usize).div_ceil(64);
        let mut bits = Vec::new();
        bits.try_reserve_exact(words).map_err(|_| ())?;
        bits.resize(words, 0);
        let mut spans = [(0, 0, 0); 64];
        let origin = (diameter - 1) / 2;
        for i in 0..diameter {
            let dy = i * 2 + 1 - diameter;
            let radius = (diameter * diameter - dy * dy).isqrt();
            let margin = (diameter - radius) / 2;
            spans[i as usize] = (i - origin, margin - origin, diameter - margin - origin);
        }
        Ok(Self {
            bits,
            rect,
            spans,
            diameter: diameter as usize,
        })
    }

    fn stamp(&mut self, x: i32, y: i32) {
        let [l, t, r, b] = self.rect.bounds().map(|n| n as i32);
        for &(dy, dx, end) in &self.spans[..self.diameter] {
            let row = y + dy;
            let a = l.max(x + dx);
            let z = r.min(x + end);
            if row < t || row >= b || z <= a {
                continue;
            }
            let start = ((row - t) * (r - l) + a - l) as usize;
            let word = start / 64;
            let shift = start % 64;
            let len = (z - a) as usize;
            let mask = u64::MAX >> (64 - len);
            self.bits[word] |= mask << shift;
            if shift + len > 64 {
                self.bits[word + 1] |= mask >> (64 - shift);
            }
        }
    }

    fn segment(&mut self, a: Point, b: Point) {
        // Canonical direction fixes ties in the integer line walk.
        let (mut x, mut y) = a.min(b);
        let (end_x, end_y) = a.max(b);
        let dx = end_x - x;
        let dy = -(end_y - y).abs();
        let sy = (end_y - y).signum();
        let mut error = dx + dy;
        loop {
            self.stamp(x, y);
            if (x, y) == (end_x, end_y) {
                break;
            }
            let twice = 2 * error;
            if twice >= dy {
                error += dy;
                x += 1;
            }
            if twice <= dx {
                error += dx;
                y += sy;
            }
        }
    }

    fn trace(&mut self, mark: &Mark) {
        let point = |&(x, y): &(u32, u32)| (x as i32, y as i32);
        let a = point(&mark.points[0]);
        let b = point(&mark.points[mark.points.len() - 1]);
        if !matches!(mark.tool, Tool::Arrow | Tool::Line) {
            self.stamp(a.0, a.1);
            for pair in mark.points.windows(2) {
                self.segment(point(&pair[0]), point(&pair[1]));
            }
            return;
        }
        self.segment(a, b);
        if mark.tool == Tool::Arrow && a != b {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let length = (dx * dx + dy * dy).isqrt();
            let head = (head_length(mark) as i32).min(length / 2);
            for sign in [-1, 1] {
                let x = b.0 - (2 * dx + sign * dy) * head / (2 * length);
                let y = b.1 - (2 * dy - sign * dx) * head / (2 * length);
                self.segment(b, (x, y));
            }
        }
    }
}

/// Doubled coordinates preserve the half-pixel center of even extents.
/// EDGE bounds the largest fourth-order expression below 2^58.
fn ellipse(x: i64, y: i64, w: i64, h: i64) -> bool {
    w > 0 && h > 0 && x * x * h * h + y * y * w * w <= w * w * h * h
}

/// Validation and scratch allocation finish before any destination write.
/// Only Erase requires the original, transformed background. X remains untouched.
pub(super) fn draw(dst: &mut [u8], base: &[u8], w: u32, h: u32, mark: &Mark) -> Result<(), ()> {
    if Some(dst.len())
        != (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(4))
        || (mark.tool == Tool::Erase && base.len() != dst.len())
    {
        return Err(());
    }
    visit(w, h, mark, |x, y, coverage| {
        let offset = ((y * w + x) * 4) as usize;
        let rgb = &mut dst[offset..offset + 3];
        if mark.tool == Tool::Erase {
            rgb.copy_from_slice(&base[offset..offset + 3]);
            return;
        }
        blend(rgb, mark, coverage);
    })
}

pub(super) fn blend(rgb: &mut [u8], mark: &Mark, coverage: u8) {
    let alpha = (u32::from(mark.opacity) * u32::from(coverage) + 127) / 255;
    for (c, ink) in rgb.iter_mut().zip(mark.color.to_le_bytes()) {
        *c = ((u32::from(*c) * (255 - alpha) + u32::from(ink) * alpha + 127) / 255) as u8;
    }
}

/// Visit each covered pixel once. The live preview and commit share the
/// same geometry, including arrowheads, inward outlines and brush joins.
pub(super) fn visit(
    w: u32,
    h: u32,
    mark: &Mark,
    mut paint: impl FnMut(u32, u32, u8),
) -> Result<(), ()> {
    let rect = bounds(w, h, mark)?;
    let [l, t, r, b] = rect.bounds();
    if let Some(mask) = &mark.mask {
        for y in t..b {
            for x in l..r {
                paint(x, y, mask.coverage[((y - t) * mask.width + x - l) as usize]);
            }
        }
    } else if matches!(mark.tool, Tool::Rectangle | Tool::Ellipse) {
        let (width, height) = (i64::from(r - l), i64::from(b - t));
        let inset = i64::from(mark.width) * 2;
        for y in t..b {
            let dy = 2 * i64::from(y - t) + 1 - height;
            for x in l..r {
                let dx = 2 * i64::from(x - l) + 1 - width;
                let inside = if mark.tool == Tool::Rectangle {
                    mark.fill || dx.abs() >= width - inset || dy.abs() >= height - inset
                } else {
                    ellipse(dx, dy, width, height)
                        && (mark.fill || !ellipse(dx, dy, width - inset, height - inset))
                };
                if inside {
                    paint(x, y, 255);
                }
            }
        }
    } else {
        let mut stroke = Stroke::new(rect, mark.width as i32)?;
        stroke.trace(mark);
        for (i, mut bits) in stroke.bits.into_iter().enumerate() {
            while bits != 0 {
                let p = i as u32 * 64 + bits.trailing_zeros();
                paint(l + p % (r - l), t + p / (r - l), 255);
                bits &= bits - 1;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Mask;

    fn mark(tool: Tool, points: &[(u32, u32)]) -> Mark {
        Mark {
            tool,
            points: points.to_vec(),
            color: 0xff8040,
            opacity: 255,
            width: 1,
            fill: false,
            mask: None,
        }
    }

    #[test]
    fn crossing_highlighter_blends_once_and_erase_restores_source() {
        let mut pixels = [0, 0, 0, 17].repeat(5);
        let mut stroke = mark(Tool::Highlight, &[(0, 0), (4, 0), (1, 0)]);
        stroke.opacity = 128;
        draw(&mut pixels, &[], 5, 1, &stroke).unwrap();
        assert_eq!(pixels, [32, 64, 128, 17].repeat(5));
        stroke.tool = Tool::Erase;
        stroke.points = vec![(3, 0)];
        draw(&mut pixels, &[2, 4, 8, 90].repeat(5), 5, 1, &stroke).unwrap();
        assert_eq!(&pixels[12..16], &[2, 4, 8, 17]);
        assert_eq!(&pixels[16..], &[32, 64, 128, 17]);
    }

    #[test]
    fn brush_crossing_words_clips_and_is_direction_independent() {
        let mut stroke = mark(Tool::Pen, &[(0, 0), (128, 4)]);
        stroke.width = 64;
        let mut a = vec![0; 129 * 5 * 4];
        let mut b = a.clone();
        draw(&mut a, &[], 129, 5, &stroke).unwrap();
        stroke.points.reverse();
        draw(&mut b, &[], 129, 5, &stroke).unwrap();
        assert_eq!(a, b);
        assert_eq!(a, [64, 128, 255, 0].repeat(129 * 5));
    }

    #[test]
    fn arrow_adds_wings_and_preserves_line() {
        let mut line = mark(Tool::Line, &[(1, 12), (23, 12)]);
        let mut pixels = [0; 25 * 25 * 4];
        draw(&mut pixels, &[], 25, 25, &line).unwrap();
        assert_eq!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] != 0)
                .count(),
            23
        );
        line.tool = Tool::Arrow;
        pixels.fill(0);
        draw(&mut pixels, &[], 25, 25, &line).unwrap();
        for y in [7, 12, 17] {
            assert_eq!(pixels[(25 * y + 12) * 4], 64);
        }
    }

    #[test]
    fn shapes_follow_inclusive_endpoints_and_inward_stroke() {
        for tool in [Tool::Rectangle, Tool::Ellipse] {
            let mut shape = mark(tool, &[(5, 5), (1, 1)]);
            for filled in [false, true] {
                shape.fill = filled;
                let mut pixels = [0; 7 * 7 * 4];
                draw(&mut pixels, &[], 7, 7, &shape).unwrap();
                let hit = |x: usize, y: usize| pixels[4 * (7 * y + x)] != 0;
                assert_eq!(hit(1, 1), tool == Tool::Rectangle);
                assert!(hit(1, 3) && hit(3, 5) && !hit(3, 6));
                assert_eq!(hit(3, 3), filled);
            }
        }
    }

    #[test]
    fn mask_clips_to_image_without_changing_row_pitch() {
        let mut glyph = mark(Tool::Text, &[(1, 0)]);
        glyph.mask = Some(Mask {
            width: 2,
            height: 3,
            coverage: vec![255, 0, 128, 0, 0, 0],
        });
        let mut pixels = [0; 16];
        draw(&mut pixels, &[], 2, 2, &glyph).unwrap();
        assert_eq!(
            pixels,
            [0, 0, 0, 0, 64, 128, 255, 0, 0, 0, 0, 0, 32, 64, 128, 0]
        );
    }

    #[test]
    fn invalid_commands_leave_destination_untouched() {
        let mut pixels = [51; 16];
        let mut glyph = mark(Tool::Text, &[(0, 0)]);
        glyph.mask = Some(Mask {
            width: 2,
            height: 2,
            coverage: vec![255; 3],
        });
        for invalid in [
            glyph,
            mark(Tool::Pen, &[]),
            mark(Tool::Erase, &[(0, 0)]),
            mark(Tool::Line, &[(0, 0), (2, 0)]),
        ] {
            assert!(draw(&mut pixels, &[], 2, 2, &invalid).is_err());
            assert_eq!(pixels, [51; 16]);
        }
    }
}
