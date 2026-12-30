//! Original 24-unit line art. Rasterize at the final physical size, combining
//! segment coverage before tinting so corners do not darken at joins.
use super::Button;

pub(super) struct Glyph {
    pub(super) alpha: Vec<u8>,
    side: i32,
}

impl Glyph {
    pub(super) fn new(button: Button, side: i32) -> Self {
        let mut glyph = Self {
            alpha: vec![0; (side * side) as usize],
            side,
        };
        // Most verticals and horizontals land on pixel boundaries at 96 DPI.
        // Short extra segments soften the joins of the outlined silhouettes.
        let paths: &[&[(u8, u8)]] = match button {
            Button::Start => &[], // Start uses a filled disc and localized label.
            Button::Region => &[
                &[(7, 5), (4, 5), (3, 6), (3, 9)],
                &[(17, 5), (20, 5), (21, 6), (21, 9)],
                &[(3, 15), (3, 18), (4, 19), (7, 19)],
                &[(21, 15), (21, 18), (20, 19), (17, 19)],
                &[(11, 5), (13, 5)],
                &[(11, 19), (13, 19)],
                &[(3, 12), (3, 12)],
                &[(21, 12), (21, 12)],
            ],
            Button::Window => &[
                &[
                    (5, 4),
                    (19, 4),
                    (21, 6),
                    (21, 18),
                    (19, 20),
                    (5, 20),
                    (3, 18),
                    (3, 6),
                    (5, 4),
                ],
                &[(3, 9), (21, 9)],
                &[(7, 6), (7, 6)],
            ],
            Button::Monitor => &[
                &[
                    (4, 4),
                    (20, 4),
                    (21, 5),
                    (21, 15),
                    (20, 16),
                    (4, 16),
                    (3, 15),
                    (3, 5),
                    (4, 4),
                ],
                &[(12, 16), (12, 20)],
                &[(8, 20), (16, 20)],
            ],
            Button::All => &[
                &[
                    (6, 14),
                    (3, 14),
                    (2, 13),
                    (2, 5),
                    (3, 4),
                    (14, 4),
                    (15, 5),
                    (15, 7),
                ],
                &[
                    (10, 10),
                    (21, 10),
                    (22, 11),
                    (22, 19),
                    (21, 20),
                    (10, 20),
                    (9, 19),
                    (9, 11),
                    (10, 10),
                ],
            ],
            Button::Lasso => &[
                &[
                    (6, 15),
                    (4, 14),
                    (3, 12),
                    (3, 9),
                    (5, 6),
                    (9, 4),
                    (13, 3),
                    (17, 4),
                    (20, 6),
                    (21, 9),
                    (20, 12),
                    (17, 15),
                    (13, 16),
                    (10, 16),
                ],
                &[
                    (6, 15),
                    (8, 14),
                    (10, 16),
                    (9, 18),
                    (7, 18),
                    (6, 17),
                    (6, 15),
                ],
                &[(8, 18), (9, 20), (11, 21), (14, 21), (16, 20)],
            ],
            Button::Copy => &[
                &[
                    (5, 16),
                    (4, 16),
                    (3, 15),
                    (3, 5),
                    (5, 3),
                    (15, 3),
                    (16, 4),
                    (16, 5),
                ],
                &[
                    (10, 8),
                    (19, 8),
                    (21, 10),
                    (21, 19),
                    (19, 21),
                    (10, 21),
                    (8, 19),
                    (8, 10),
                    (10, 8),
                ],
            ],
            Button::Edit => &[
                &[
                    (3, 21),
                    (4, 16),
                    (17, 3),
                    (18, 3),
                    (21, 6),
                    (21, 7),
                    (8, 20),
                    (3, 21),
                ],
                &[(14, 6), (18, 10)],
                &[(13, 21), (21, 21)],
            ],
            Button::Save => &[
                &[
                    (4, 3),
                    (16, 3),
                    (21, 8),
                    (21, 20),
                    (20, 21),
                    (4, 21),
                    (3, 20),
                    (3, 4),
                    (4, 3),
                ],
                &[(8, 3), (8, 9), (15, 9), (15, 3)],
                &[(7, 21), (7, 14), (17, 14), (17, 21)],
            ],
            Button::More | Button::Mp4 | Button::Gif => &[],
            Button::Screenshot => &[
                &[
                    (12, 9),
                    (15, 10),
                    (16, 13),
                    (15, 16),
                    (12, 17),
                    (9, 16),
                    (8, 13),
                    (9, 10),
                    (12, 9),
                ],
                &[
                    (3, 7),
                    (7, 7),
                    (9, 4),
                    (15, 4),
                    (17, 7),
                    (21, 7),
                    (22, 8),
                    (22, 19),
                    (21, 20),
                    (3, 20),
                    (2, 19),
                    (2, 8),
                    (3, 7),
                ],
            ],
            Button::Recording => &[
                &[
                    (4, 6),
                    (14, 6),
                    (15, 7),
                    (15, 17),
                    (14, 18),
                    (4, 18),
                    (3, 17),
                    (3, 7),
                    (4, 6),
                ],
                &[(15, 10), (21, 7), (21, 17), (15, 14)],
            ],
            Button::Playback => &[
                &[(3, 9), (7, 9), (12, 5), (12, 19), (7, 15), (3, 15), (3, 9)],
                &[(16, 9), (17, 12), (16, 15)],
                &[(19, 6), (21, 10), (21, 14), (19, 18)],
            ],
            Button::Mic => &[
                &[(9, 6), (9, 3), (15, 3), (15, 13), (12, 15), (9, 13), (9, 6)],
                &[(5, 11), (6, 15), (9, 18), (15, 18), (18, 15), (19, 11)],
                &[(12, 18), (12, 21)],
                &[(9, 21), (15, 21)],
            ],
            Button::Preferences => &[
                &[
                    (12, 9),
                    (15, 10),
                    (15, 14),
                    (12, 15),
                    (9, 14),
                    (9, 10),
                    (12, 9),
                ],
                &[
                    (10, 2),
                    (14, 2),
                    (15, 5),
                    (18, 6),
                    (20, 6),
                    (22, 10),
                    (20, 12),
                    (22, 14),
                    (20, 18),
                    (17, 18),
                    (15, 19),
                    (14, 22),
                    (10, 22),
                    (9, 19),
                    (7, 18),
                    (4, 18),
                    (2, 14),
                    (4, 12),
                    (2, 10),
                    (4, 6),
                    (7, 6),
                    (9, 5),
                    (10, 2),
                ],
            ],
            Button::Close => &[&[(5, 5), (19, 19)], &[(19, 5), (5, 19)]],
            Button::Ocr => &[
                &[(3, 8), (3, 4), (7, 4)],
                &[(17, 4), (21, 4), (21, 8)],
                &[(3, 16), (3, 20), (7, 20)],
                &[(17, 20), (21, 20), (21, 16)],
                &[(8, 8), (16, 8)],
                &[(12, 8), (12, 16)],
                &[(10, 16), (14, 16)],
            ],
            Button::Scroll => &[
                &[(4, 4), (4, 20)],
                &[(20, 4), (20, 20)],
                &[(8, 8), (12, 4), (16, 8)],
                &[(12, 4), (12, 20)],
                &[(8, 16), (12, 20), (16, 16)],
            ],
            Button::Sample => &[
                &[(11, 8), (16, 3), (19, 3), (21, 5), (21, 8), (16, 13)],
                &[(9, 6), (18, 15)],
                &[
                    (11, 9),
                    (4, 16),
                    (4, 19),
                    (3, 21),
                    (5, 20),
                    (8, 20),
                    (15, 13),
                ],
            ],
            Button::Zoom => &[
                &[
                    (10, 3),
                    (13, 4),
                    (16, 7),
                    (17, 10),
                    (16, 13),
                    (13, 16),
                    (10, 17),
                    (7, 16),
                    (4, 13),
                    (3, 10),
                    (4, 7),
                    (7, 4),
                    (10, 3),
                ],
                &[(15, 15), (21, 21)],
                &[(7, 10), (13, 10)],
                &[(10, 7), (10, 13)],
            ],
            Button::Recall => &[
                &[
                    (3, 9),
                    (5, 6),
                    (8, 4),
                    (12, 3),
                    (16, 4),
                    (19, 7),
                    (21, 11),
                    (20, 16),
                    (17, 19),
                    (13, 21),
                    (8, 20),
                    (5, 17),
                ],
                &[(3, 4), (3, 10), (9, 10)],
                &[(12, 8), (12, 13), (15, 15)],
            ],
            Button::Adjust | Button::RecordOptions => &[
                &[(3, 7), (8, 7)],
                &[(12, 7), (21, 7)],
                &[(8, 5), (12, 5), (12, 9), (8, 9), (8, 5)],
                &[(3, 17), (13, 17)],
                &[(17, 17), (21, 17)],
                &[(13, 15), (17, 15), (17, 19), (13, 19), (13, 15)],
            ],
        };
        for (i, path) in paths.iter().enumerate() {
            if button == Button::Lasso
                || i == 0
                    && matches!(
                        button,
                        Button::Zoom
                            | Button::Recall
                            | Button::Mic
                            | Button::Screenshot
                            | Button::Preferences
                    )
            {
                glyph.curve(path);
            } else {
                for pair in path.windows(2) {
                    glyph.segment(point(pair[0]), point(pair[1]), 0.88);
                }
            }
        }
        if button == Button::More {
            for x in [5., 12., 19.] {
                glyph.segment((x, 12.), (x, 12.), 1.65);
            }
        }
        glyph
    }

    // Round the lasso and circular tools with quadratic arcs between edge
    // midpoints. Keep exact endpoints for the tail, arrow and handle.
    fn curve(&mut self, path: &[(u8, u8)]) {
        let start = point(path[0]);
        let end = point(*path.last().unwrap());
        let closed = start == end;
        let midpoint = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        let mut prev = midpoint(start, point(path[1]));
        if !closed {
            self.segment(start, prev, 0.88);
        }
        let edges = path.len() - 1;
        for i in 1..=if closed { edges } else { edges - 1 } {
            let b = point(path[i]);
            let a = prev;
            let c = midpoint(b, point(path[if i == edges { 1 } else { i + 1 }]));
            for step in 1..=4 {
                let t = step as f32 * 0.25;
                let u = 1. - t;
                let next = (
                    a.0 * u * u + 2. * u * t * b.0 + c.0 * t * t,
                    a.1 * u * u + 2. * u * t * b.1 + c.1 * t * t,
                );
                self.segment(prev, next, 0.88);
                prev = next;
            }
        }
        if !closed {
            self.segment(prev, end, 0.88);
        }
    }

    fn segment(&mut self, a: (f32, f32), b: (f32, f32), radius: f32) {
        let scale = self.side as f32 / 24.0;
        let edge = (radius * scale).max(0.55) + 0.5;
        let bounds = |l: f32, r: f32| {
            let lo = (l.min(r) * scale - edge).floor() as i32;
            let hi = (l.max(r) * scale + edge).ceil() as i32;
            lo.max(0)..hi.min(self.side)
        };
        let vx = (b.0 - a.0) * scale;
        let vy = (b.1 - a.1) * scale;
        let inv = 1.0 / (vx * vx + vy * vy).max(f32::EPSILON);
        for y in bounds(a.1, b.1) {
            for x in bounds(a.0, b.0) {
                let dx = x as f32 + 0.5 - a.0 * scale;
                let dy = y as f32 + 0.5 - a.1 * scale;
                let t = ((dx * vx + dy * vy) * inv).clamp(0.0, 1.0);
                let (u, v) = (dx - t * vx, dy - t * vy);
                let coverage = (edge - (u * u + v * v).sqrt()).clamp(0.0, 1.0);
                let pixel = &mut self.alpha[(y * self.side + x) as usize];
                *pixel = (*pixel).max((coverage * 255.0 + 0.5) as u8);
            }
        }
    }
}

fn point((x, y): (u8, u8)) -> (f32, f32) {
    (x as f32, y as f32)
}
