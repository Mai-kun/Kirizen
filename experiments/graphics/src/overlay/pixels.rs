//! Both presenters consume identical BGRA8 buffers and half-open physical rectangles.

use windows::Win32::Foundation::RECT;

pub type Bounds = [u32; 4];
pub const LABEL: Bounds = [8, 8, 304, 32];
pub const LABEL_W: u32 = LABEL[2] - LABEL[0];

pub fn selection(a: (u32, u32), b: (u32, u32)) -> Bounds {
    [
        a.0.min(b.0),
        a.1.min(b.1),
        a.0.max(b.0) + 1,
        a.1.max(b.1) + 1,
    ]
}

pub fn move_right(r: Bounds, width: u32) -> Bounds {
    let [l, t, right, b] = r;
    if right == 0 || right == width {
        r
    } else {
        [l + 1, t, right + 1, b]
    }
}

pub fn edges([l, t, r, b]: Bounds) -> [RECT; 4] {
    debug_assert!(l < r && t < b);
    let rect = |left, top, right, bottom| RECT {
        left: left as i32,
        top: top as i32,
        right: right as i32,
        bottom: bottom as i32,
    };
    [
        rect(l, t, r, t + 1),
        rect(l, b - 1, r, b),
        rect(l, t, l + 1, b),
        rect(r - 1, t, r, b),
    ]
}

pub fn dim(source: &[u8]) -> Vec<u8> {
    let mut buffer = source.to_vec();
    for bgra in buffer.as_chunks_mut::<4>().0 {
        bgra[0] >>= 1;
        bgra[1] >>= 1;
        bgra[2] >>= 1;
    }
    buffer
}

// A fixed bilingual pixel fixture keeps font substitution and shaping out of P1-D.
fn glyph(c: char) -> [u8; 7] {
    match c {
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'I' => [31, 4, 4, 4, 4, 4, 31],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        'E' | 'Е' => [31, 16, 16, 30, 16, 16, 31],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        'Р' => [30, 17, 17, 30, 16, 16, 16],
        'А' => [14, 17, 17, 31, 17, 17, 17],
        'З' => [30, 1, 1, 14, 1, 1, 30],
        'М' => [17, 27, 21, 21, 17, 17, 17],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [31, 2, 4, 2, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        'x' => [0, 0, 17, 10, 4, 10, 17],
        _ => [0; 7],
    }
}

pub fn label([l, t, r, b]: Bounds) -> Vec<u8> {
    let mut image = vec![0; (LABEL_W * (LABEL[3] - LABEL[1]) * 4) as usize];
    for alpha in image.iter_mut().skip(3).step_by(4) {
        *alpha = 255;
    }
    let text = format!("SIZE/РАЗМЕР {}x{}", r - l, b - t);
    for (i, c) in text.chars().enumerate() {
        for (row, mask) in glyph(c).iter().enumerate() {
            for col in 0..5 {
                if mask & (16 >> col) != 0 {
                    for dy in 0..2 {
                        let x = 4 + 12 * i + 2 * col;
                        let y = 5 + 2 * row + dy;
                        let start = 4 * (y * LABEL_W as usize + x);
                        image[start..start + 8].fill(255);
                    }
                }
            }
        }
    }
    image
}

pub struct Dib {
    pub width: u32,
    pub height: u32,
    pub source: Vec<u8>,
    pub dimmed: Vec<u8>,
    pub buffer: Vec<u8>,
}

impl Dib {
    pub fn compose(&mut self, r: Bounds, text: &[u8]) {
        self.buffer.copy_from_slice(&self.dimmed);
        let offset = |x, y| ((y * self.width + x) * 4) as usize;
        let [left, top, right, bottom] = r;
        if left < right {
            for y in top..bottom {
                let row = offset(left, y)..offset(right, y);
                self.buffer[row.clone()].copy_from_slice(&self.source[row]);
            }
            for edge in edges(r) {
                for y in edge.top..edge.bottom {
                    let start = offset(edge.left as u32, y as u32);
                    let end = offset(edge.right as u32, y as u32);
                    self.buffer[start..end].fill(255);
                }
            }
        }
        let [x, y, _, _] = LABEL;
        for (i, row) in text
            .as_chunks::<{ LABEL_W as usize * 4 }>()
            .0
            .iter()
            .enumerate()
        {
            let start = offset(x, y + i as u32);
            self.buffer[start..start + row.len()].copy_from_slice(row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_across_negative_origin_seam() {
        let local = |x: i32| (x + 1920) as u32;
        let r = selection((local(11), 200), (local(-10), 100));
        assert_eq!(r, [1910, 100, 1932, 201]);
        assert_eq!(move_right(r, 3840), [1911, 100, 1933, 201]);
        let edge = selection((3839, 1079), (3839, 1079));
        assert_eq!(move_right(edge, 3840), [3839, 1079, 3840, 1080]);
    }

    #[test]
    fn exact_dimming_selection_and_bilingual_label() {
        let source = [51, 82, 255, 255].repeat(320 * 80);
        let mut dib = Dib {
            width: 320,
            height: 80,
            dimmed: dim(&source),
            buffer: vec![0; source.len()],
            source,
        };
        let r = [10, 40, 100, 80];
        dib.compose(r, &label(r));
        let p = |x: usize, y: usize| {
            let i = (320 * y + x) * 4;
            &dib.buffer[i..i + 4]
        };
        assert_eq!(p(100, 50), &[25, 41, 127, 255]);
        assert_eq!(p(10, 50), &[255; 4]);
        assert_eq!(p(99, 50), &[255; 4]);
        assert_eq!(p(11, 50), &[51, 82, 255, 255]);
        assert_eq!(p(14, 13), &[255; 4]);
        assert_eq!(p(8, 8), &[0, 0, 0, 255]);
        for letter in "SIZE/РАЗМЕР0123456789x".chars() {
            assert_ne!(glyph(letter), [0; 7]);
        }
        assert_ne!(label([0, 0, 90, 40]), label([0, 0, 90, 41]));
        assert_eq!(label([0, 0, 16384, 16384]).len(), 296 * 24 * 4);
    }
}
