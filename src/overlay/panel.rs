//! A post-selection control strip. All feedback goes into the display
//! buffer. Export still uses only the original frozen image and mask.
use super::*;
use kirizen::theme::{Palette, ink};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Choice {
    Publish(Action),
    Cancel,
}

const CHOICES: [Choice; 5] = [
    Choice::Publish(Action::Copy),
    Choice::Publish(Action::Save),
    Choice::Publish(Action::Edit),
    Choice::Publish(Action::Ocr),
    Choice::Cancel,
];

fn place(selection: Rect, monitor: Rect, dpi: u32, hints: &[Placement]) -> Option<Rect> {
    let [a, b, c, d] = monitor.bounds();
    let [l, t, r, bottom] = selection.bounds();
    let scale = |v: u32| (v * dpi + 48) / 96;
    let width = scale(100) * CHOICES.len() as u32;
    let height = scale(52);
    let gap = scale(8);
    if c - a < width + 2 * gap || d - b < height + 2 * gap {
        return None;
    }
    let x = ((l + r) / 2)
        .saturating_sub(width / 2)
        .clamp(a + gap, c - width - gap);
    // Prefer the two sides outside the crop. Full-monitor selections
    // necessarily cover the strip, so keep clear of the active hint bar.
    [
        bottom + gap,
        t.saturating_sub(gap + height),
        d - height - gap,
        b + gap,
    ]
    .into_iter()
    .find(|&y| {
        y >= b + gap
            && y + height + gap <= d
            && !hints.iter().any(|hint| {
                let [left, top, right, base] = hint.current.bounds();
                x < right && x + width > left && y < base && y + height > top
            })
    })
    .and_then(|y| Rect::new(x, y, x + width, y + height).ok())
}

fn hit(area: Rect, (x, y): (u32, u32)) -> Option<Choice> {
    let [l, t, r, b] = area.bounds();
    if !(l..r).contains(&x) || !(t..b).contains(&y) {
        return None;
    }
    let index = (x - l) * CHOICES.len() as u32 / (r - l);
    CHOICES.get(index as usize).copied()
}

pub(super) fn release(area: Rect, start: (u32, u32), end: (u32, u32)) -> Option<Choice> {
    hit(area, start).filter(|&choice| hit(area, end) == Some(choice))
}

fn cycle(current: Option<Choice>, reverse: bool) -> Choice {
    let index = CHOICES.iter().position(|&item| Some(item) == current);
    let n = CHOICES.len();
    CHOICES[match (index, reverse) {
        (None, false) => 0,
        (None, true) => n - 1,
        (Some(i), false) => (i + 1) % n,
        (Some(i), true) => (i + n - 1) % n,
    }]
}

pub(super) struct ActionPanel {
    canvas: Hints,
    colors: Palette,
    hover: Option<Choice>,
    pub(super) focus: Option<Choice>,
    pressed: bool,
}

impl ActionPanel {
    pub(super) fn show(
        hwnd: HWND,
        desktop: &Desktop,
        hints: &Hints,
        settings: &Settings,
        frame: &mut Frame<'_>,
    ) -> Option<Self> {
        let selection = frame.rect?;
        let [l, t, r, b] = selection.bounds();
        let monitor = modes::monitor(desktop, ((l + r) / 2, (t + b) / 2))?;
        // SAFETY: Live popup owned by the UI thread, as for the hint bar.
        let dpi = unsafe { GetDpiForWindow(hwnd) }.clamp(96, 480);
        let area = place(selection, monitor, dpi, &hints.placements)?;
        let [x, y, right, bottom] = area.bounds();
        let (width, height) = ((right - x) as i32, (bottom - y) as i32);
        let hint_rows = if hints.shortcuts { 3 } else { 1 };
        let bytes = (width * height + hints.width * hints.line * hint_rows) as usize * 4;
        // Always reserve the lasso allowance so F can still switch modes.
        // Under pressure retain the regular keyboard-only selection workflow.
        if frame.source.len() * 2 + bytes + lasso::SCRATCH > MAX_LIVE_BYTES {
            return None;
        }
        let colors = palette(settings.theme, settings.accent);
        let font = ((14 * dpi + 48) / 96) as i32;
        let mut canvas = Hints::canvas(width, height, false, font, colors).ok()?;
        canvas.placements.push(Placement {
            current: area,
            other: area,
        });
        let mut panel = Self {
            canvas,
            colors,
            hover: None,
            focus: None,
            pressed: false,
        };
        panel.draw(frame).ok()?;
        Some(panel)
    }

    pub(super) fn area(&self) -> Rect {
        self.canvas.placements[0].current
    }

    pub(super) fn hit(&self, p: (u32, u32)) -> Option<Choice> {
        hit(self.area(), p)
    }

    pub(super) fn tab(&mut self, frame: &mut Frame<'_>, reverse: bool) -> Result<(), ()> {
        self.focus = Some(cycle(self.focus, reverse));
        self.hover = None;
        self.draw(frame)
    }

    pub(super) fn highlight(
        &mut self,
        frame: &mut Frame<'_>,
        p: (u32, u32),
        anchor: Option<(u32, u32)>,
    ) -> Result<bool, ()> {
        let hover = match anchor {
            Some(start) => release(self.area(), start, p),
            None => self.hit(p),
        };
        let pressed = anchor.is_some();
        if hover.is_some() {
            // SAFETY: Borrow a shared system cursor for this thread only.
            unsafe { SetCursor(LoadCursorW(null_mut(), IDC_HAND)) };
        }
        // Moving the mouse must not silently change the target of Enter.
        if pressed {
            self.focus = None;
        } else if self.focus.is_some() {
            return Ok(false);
        }
        if self.hover == hover && self.pressed == pressed {
            return Ok(false);
        }
        self.hover = hover;
        self.pressed = pressed;
        self.draw(frame)?;
        Ok(true)
    }

    fn draw(&mut self, frame: &mut Frame<'_>) -> Result<(), ()> {
        use crate::tr;
        let labels = [
            (tr(key::COPY_LABEL), "Ctrl+C"),
            (tr(key::SAVE), "Ctrl+S"),
            (tr(key::EDIT_LABEL), "Ctrl+E"),
            ("OCR", "O"),
            (tr(("Cancel", "Отмена")), "Esc"),
        ];
        let dc = self.canvas.dc;
        let width = self.canvas.width / CHOICES.len() as i32;
        let height = self.canvas.line;
        let edge = (height / 26).max(1);
        let colors = self.colors;
        let outline = RECT {
            left: 0,
            top: 0,
            right: self.canvas.width,
            bottom: height,
        };
        // SAFETY: This UI thread exclusively owns the selected DIB and DC.
        // Every text operation is clipped and flushed before borrowing bits.
        unsafe {
            if SetBkColor(dc, colors.accent) == CLR_INVALID
                || ExtTextOutW(dc, 0, 0, ETO_OPAQUE, &outline, null(), 0, null()) == 0
            {
                return Err(());
            }
            for (i, (name, shortcut)) in labels.into_iter().enumerate() {
                let hot = self.hover.or(self.focus) == Some(CHOICES[i]);
                let (bg, fg) = if hot && (self.pressed || self.focus.is_some()) {
                    (colors.text, colors.surface)
                } else if hot {
                    (colors.accent, ink(colors.accent))
                } else {
                    (colors.surface, colors.text)
                };
                let x = width * i as i32;
                let mut cell = RECT {
                    left: x + edge,
                    right: x + width - if i + 1 == CHOICES.len() { edge } else { 0 },
                    top: edge,
                    bottom: height / 2,
                };
                if SetBkColor(dc, bg) == CLR_INVALID || SetTextColor(dc, fg) == CLR_INVALID {
                    return Err(());
                }
                self.canvas.text_in(cell, name)?;
                cell.top = cell.bottom;
                cell.bottom = height - edge;
                if !hot && SetTextColor(dc, colors.muted) == CLR_INVALID {
                    return Err(());
                }
                self.canvas.text_in(cell, shortcut)?;
            }
            if GdiFlush() == 0 {
                return Err(());
            }
        }
        self.canvas.stamp(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_is_scaled_monitor_local_and_avoids_hints() {
        let monitor = Rect::new(1920, 100, 3840, 1180).unwrap();
        let top = Rect::new(1920, 100, 1950, 120).unwrap();
        let bottom = Rect::new(3820, 1150, 3840, 1180).unwrap();
        assert_eq!(
            place(top, monitor, 192, &[]).unwrap().bounds(),
            [1936, 136, 2936, 240]
        );
        assert_eq!(
            place(bottom, monitor, 144, &[]).unwrap().bounds(),
            [3078, 1060, 3828, 1138]
        );
        let strip = Rect::new(2600, 1100, 3200, 1180).unwrap();
        let hint = Placement {
            current: strip,
            other: top,
        };
        assert_eq!(
            place(monitor, monitor, 96, &[hint]).unwrap().bounds(),
            [2630, 108, 3130, 160]
        );
        assert!(place(top, top, 96, &[]).is_none());
    }

    #[test]
    fn tab_starts_at_either_edge_and_wraps() {
        let copy = Choice::Publish(Action::Copy);
        assert_eq!(cycle(None, false), copy);
        assert_eq!(cycle(None, true), Choice::Cancel);
        assert_eq!(cycle(Some(Choice::Cancel), false), copy);
        assert_eq!(cycle(Some(copy), true), Choice::Cancel);
        for pair in CHOICES.windows(2) {
            assert_eq!(cycle(Some(pair[0]), false), pair[1]);
            assert_eq!(cycle(Some(pair[1]), true), pair[0]);
        }
    }

    #[test]
    fn only_a_release_on_the_original_button_confirms() {
        let monitor = Rect::new(0, 0, 1280, 720).unwrap();
        let crop = Rect::new(300, 200, 701, 401).unwrap();
        let area = place(crop, monitor, 96, &[]).unwrap();
        assert_eq!(area.bounds(), [250, 409, 750, 461]);
        for (i, choice) in CHOICES.into_iter().enumerate() {
            let x = 250 + i as u32 * 100;
            assert_eq!(hit(area, (x, 409)), Some(choice));
            assert_eq!(hit(area, (x + 99, 460)), Some(choice));
            assert_eq!(release(area, (x, 409), (x + 99, 460)), Some(choice));
            assert_eq!(release(area, (x, 409), (x + 100, 460)), None);
            assert_eq!(release(area, (x, 409), (x, 461)), None);
        }
        assert_eq!(hit(area, (249, 435)), None);
        assert_eq!(hit(area, (750, 435)), None);
        assert_eq!(hit(area, (300, 408)), None);
        assert_eq!(hit(area, (300, 461)), None);
    }
}
