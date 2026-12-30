//! Floating controls live entirely in the display buffer. They never own an
//! input window, take focus, sample the desktop or modify the capture source.
use super::*;
use kirizen::{
    locale::tr,
    theme::{Palette, ink},
};

#[path = "icons.rs"]
mod icons;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Button {
    Region,
    Window,
    Monitor,
    All,
    Lasso,
    Copy,
    Edit,
    Save,
    More,
    Close,
    Ocr,
    Scroll,
    Sample,
    Zoom,
    Recall,
    Adjust,
    Screenshot,
    Recording,
    Preferences,
    Playback,
    Mic,
    Mp4,
    Gif,
    Start,
    RecordOptions,
}

use Button::*;
pub(super) const MAIN: [Button; 13] = [
    Screenshot,
    Recording,
    Region,
    Window,
    Monitor,
    All,
    Lasso,
    Copy,
    Edit,
    Save,
    More,
    Preferences,
    Close,
];
pub(super) const READY: [Button; 6] = [Start, Playback, Mic, Save, RecordOptions, Close];
pub(super) const RECORD: [Button; 12] = [
    Screenshot,
    Recording,
    Region,
    Monitor,
    Playback,
    Mic,
    Mp4,
    Gif,
    Save,
    RecordOptions,
    Preferences,
    Close,
];
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub(crate) struct RecordingOptions {
    pub gif: bool,
    pub playback: bool,
    pub mic: bool,
    pub autosave: bool,
}

pub(super) const TOOLS: [Button; 6] = [Ocr, Scroll, Sample, Zoom, Recall, Adjust];

impl Button {
    pub(super) fn label(self) -> &'static str {
        tr(match self {
            Region => ("Rectangular region", "Прямоугольная область"),
            Window => ("Visible window", "Видимая часть окна"),
            Monitor => ("Current monitor", "Текущий монитор"),
            All => ("All monitors", "Все мониторы"),
            Lasso => ("Freeform selection", "Лассо"),
            Copy => ("Copy to clipboard", "Копировать в буфер обмена"),
            Edit => ("Open in editor", "Открыть в редакторе"),
            Save => ("Auto-save a copy", "Автосохранение копии"),
            Screenshot => ("Screenshot", "Снимок экрана"),
            Start => ("Start recording", "Начать запись"),
            Recording => ("Record screen", "Запись экрана"),
            Preferences => ("Settings", "Настройки"),
            Playback => ("System audio", "Системный звук"),
            Mic => ("Microphone", "Микрофон"),
            Mp4 => ("MP4 video", "Видео MP4"),
            Gif => ("Animated GIF · silent", "GIF без звука"),
            RecordOptions => ("Recording settings", "Настройки записи"),
            More => ("More tools", "Другие инструменты"),
            Close => ("Cancel capture", "Отменить захват"),
            Ocr => ("Recognize text", "Распознать текст"),
            Scroll => ("Scrolling capture", "Снимок с прокруткой"),
            Sample => ("Pick a color", "Пипетка"),
            Zoom => ("Magnifier", "Лупа"),
            Recall => ("Previous region", "Прошлая область"),
            Adjust => ("Adjust before finishing", "Уточнить выделение"),
        })
    }

    pub(super) fn shortcut(self) -> &'static str {
        match self {
            Screenshot => "1",
            Recording => "2",
            Start => "Enter",
            Preferences => "Ctrl+,",
            Playback => "A",
            Mic => "V",
            Mp4 => "4",
            Gif => "G",
            RecordOptions => "T",
            Region => "D",
            Window => "W",
            Monitor => "M",
            All => "A",
            Lasso => "F",
            Copy => "Ctrl+C",
            Edit => "Ctrl+E",
            Save => "Ctrl+S",
            More => "T",
            Close => "Esc",
            Ocr => "O",
            Scroll => "S",
            Sample => "P",
            Zoom => "Z",
            Recall => "R",
            Adjust => tr(("Space", "Пробел")),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct State {
    pub(super) mode: Button,
    pub(super) action: Button,
    pub(super) auto_save: bool,
    pub(super) ready: bool,
    pub(super) recording: Option<RecordingOptions>,
    pub(super) zoom: bool,
    pub(super) adjust: bool,
    pub(super) menu: bool,
    pub(super) hover: Option<Button>,
    pub(super) pressed: Option<Button>,
    pub(super) focus: Option<Button>,
    pub(super) tip: bool,
}

impl State {
    fn special(self) -> Option<Button> {
        match self {
            Self {
                action: Ocr | Scroll | Sample,
                ..
            } => Some(self.action),
            Self { zoom: true, .. } => Some(Zoom),
            Self { adjust: true, .. } => Some(Adjust),
            _ => None,
        }
    }

    pub(super) fn enabled(self, button: Button) -> bool {
        match button {
            Start => self.ready,
            Save => self.recording.is_some() || self.action == Copy,
            Mic | Playback => self.recording.is_some_and(|r| !r.gif),
            _ => true,
        }
    }

    fn active(self, button: Button) -> bool {
        match button {
            Start => self.ready,
            Screenshot => self.recording.is_none(),
            Recording => self.recording.is_some(),
            Mic => self.recording.is_some_and(|r| r.mic),
            Playback => self.recording.is_some_and(|r| r.playback),
            Mp4 => self.recording.is_some_and(|r| !r.gif),
            Gif => self.recording.is_some_and(|r| r.gif),
            Save => self.recording.map_or(self.auto_save, |r| r.autosave),
            More => self.menu || self.special().is_some(),
            Zoom => self.zoom,
            Adjust => self.adjust,
            _ => button == self.mode || button == self.action,
        }
    }
}

// Coordinates are image-local, after subtracting the signed desktop origin.
#[derive(Clone, Copy, Default)]
struct Area {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Area {
    fn center(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }

    fn inset(self, by: i32) -> Self {
        Self {
            x: self.x + by,
            y: self.y + by,
            w: self.w - 2 * by,
            h: self.h - 2 * by,
        }
    }

    fn contains(self, (x, y): (u32, u32)) -> bool {
        (self.x..self.x + self.w).contains(&(x as i32))
            && (self.y..self.y + self.h).contains(&(y as i32))
    }

    fn row(self, frame: &Frame<'_>, row: i32) -> std::ops::Range<usize> {
        let start = ((self.y + row) * frame.w + self.x) as usize * 4;
        start..start + self.w as usize * 4
    }
}

#[derive(Clone, Copy)]
struct Geometry {
    bar: Area,
    dpi: i32,
    recording: bool,
    ready: bool,
}

impl Geometry {
    fn new(monitor: Rect, dpi: u32) -> Result<Self, ()> {
        let [l, t, r, b] = monitor.bounds();
        if r > 32767 || b > 32767 {
            return Err(());
        }
        let (w, h) = ((r - l) as i32, (b - t) as i32);
        // Fit the open menu and both shadows even on small / rotated outputs.
        // The extra four pixels cover independent rounding of scaled edges.
        let dpi = (dpi.clamp(96, 480) as i32)
            .min((w - 4) * 96 / 576)
            .min((h - 4) * 96 / 320);
        if dpi < 48 {
            return Err(());
        }
        let s = |n: i32| (n * dpi + 48) / 96;
        let bar = Area {
            x: l as i32 + (w - s(552)) / 2,
            y: t as i32 + s(18),
            w: s(552),
            h: s(54),
        };
        Ok(Self {
            bar,
            dpi,
            recording: false,
            ready: false,
        })
    }

    fn px(self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }

    fn area(self, x: i32, y: i32, w: i32, h: i32) -> Area {
        Area {
            x: self.bar.x + self.px(x),
            y: self.bar.y + self.px(y),
            w: self.px(x + w) - self.px(x),
            h: self.px(y + h) - self.px(y),
        }
    }

    fn buttons(self) -> &'static [Button] {
        if self.ready {
            &READY
        } else if self.recording {
            &RECORD
        } else {
            &MAIN
        }
    }

    fn cell(self, index: usize) -> Area {
        // Keep the workflow switch and Settings anchored during a mode change.
        let i = index as i32;
        let (x, w) = if self.ready {
            match index {
                0 => (8, 118),
                1..=2 => (140 + (i - 1) * 42, 42),
                _ => (238 + (i - 3) * 40, 40),
            }
        } else if self.recording {
            match index {
                0..=1 => (8 + i * 38, 38),
                2..=3 => (98 + (i - 2) * 44, 44),
                4..=5 => (200 + (i - 4) * 38, 38),
                6..=7 => (288 + (i - 6) * 46, 46),
                _ => (392 + (i - 8) * 38, 38),
            }
        } else {
            let gap = match index {
                0..=1 => 0,
                2..=6 => 14,
                7..=9 => 28,
                _ => 42,
            };
            (8 + i * 38 + gap, 38)
        };
        self.area(x, 8, w, 38)
    }

    fn menu(self) -> Area {
        self.area(272, 62, 280, 228)
    }
    fn row(self, index: usize) -> Area {
        self.area(278, 68 + index as i32 * 36, 268, 36)
    }
}

// Preserve the exact underlying pixels, including any selection border, lasso
// or lens. Save only the two small affected areas and reuse their allocations.
#[derive(Default)]
struct Backing {
    area: Option<Area>,
    pixels: Vec<u8>,
}

impl Backing {
    fn save(&mut self, frame: &Frame<'_>, area: Area) -> Result<(), ()> {
        if area.x < 0 || area.y < 0 || area.x + area.w > frame.w || area.y + area.h > frame.h {
            return Err(());
        }
        self.pixels.clear();
        self.pixels
            .try_reserve_exact((area.w * area.h * 4) as usize)
            .map_err(|_| ())?;
        for y in 0..area.h {
            self.pixels
                .extend_from_slice(&frame.display[area.row(frame, y)]);
        }
        self.area = Some(area);
        Ok(())
    }

    fn restore(&mut self, frame: &mut Frame<'_>) {
        if let Some(area) = self.area.take() {
            for (y, row) in self.pixels.chunks_exact(area.w as usize * 4).enumerate() {
                let dst = area.row(frame, y as i32);
                frame.display[dst].copy_from_slice(row);
            }
        }
    }
}

// A transition samples the actual interrupted frame. Only the toolbar
// rectangle (or the opening menu) is interpolated and uploaded on ticks.
// Do not schedule work on first show, during selection or after completion.
#[derive(Default)]
pub(super) struct Transition {
    before: Backing,
    after: Backing,
    blended: Vec<u8>,
    start: Option<std::time::Instant>,
}

impl Transition {
    const TIMER: usize = 0x41;
    pub(super) fn prepare(
        &mut self,
        bar: &Toolbar,
        frame: &Frame<'_>,
        old: State,
        new: State,
    ) -> Result<(), ()> {
        if old != new && old.ready == new.ready && bar.under_bar.area.is_some() {
            let g = bar.geo;
            self.before.save(
                frame,
                if new.menu && !old.menu {
                    g.area(0, 0, 552, 290)
                } else {
                    g.bar
                },
            )?;
        }
        Ok(())
    }

    pub(super) fn cancel(&mut self, hwnd: HWND) {
        self.before.area = None;
        if self.start.take().is_some() {
            // SAFETY: this timer belongs to the calling thread's overlay.
            unsafe {
                KillTimer(hwnd, Self::TIMER);
            }
        }
    }

    pub(super) fn begin(&mut self, hwnd: HWND, frame: &mut Frame<'_>) -> Result<(), ()> {
        let Some(area) = self.before.area else {
            return Ok(());
        };
        self.after.save(frame, area)?;
        self.blended.resize(self.before.pixels.len(), 0);
        // SAFETY: no callback, only the owning thread consumes WM_TIMER.
        if unsafe { SetTimer(hwnd, Self::TIMER, 16, None) } == 0 {
            self.cancel(hwnd);
            return Ok(());
        }
        self.start = Some(std::time::Instant::now());
        self.blend(frame, 48);
        Ok(())
    }

    fn blend(&mut self, frame: &mut Frame<'_>, weight: u32) {
        let Some(area) = self.before.area else { return };
        for ((out, &a), &b) in self
            .blended
            .iter_mut()
            .zip(&self.before.pixels)
            .zip(&self.after.pixels)
        {
            *out = ((u32::from(a) * (256 - weight) + u32::from(b) * weight + 128) >> 8) as u8;
        }
        for (i, row) in self.blended.chunks_exact(area.w as usize * 4).enumerate() {
            let range = area.row(frame, i as i32);
            frame.display[range].copy_from_slice(row);
        }
    }

    pub(super) fn tick(&mut self, hwnd: HWND, frame: &mut Frame<'_>) -> Result<(), ()> {
        let (Some(at), Some(area)) = (self.start, self.before.area) else {
            return Ok(());
        };
        let t = at.elapsed().as_millis().min(120) as u32;
        self.blend(frame, 256 - 208 * (120 - t).pow(2) / 14400);
        if t == 120 {
            self.cancel(hwnd);
        }
        let info = packed_info(area.w, area.h);
        // SAFETY: packed top-down pixels cover exactly this update. The DC
        // belongs to this thread, and the backing lives through the flush.
        unsafe {
            let dc = GetDC(hwnd);
            if dc.is_null() {
                return Err(());
            }
            let n = SetDIBitsToDevice(
                dc,
                area.x,
                area.y,
                area.w as u32,
                area.h as u32,
                0,
                0,
                0,
                area.h as u32,
                self.blended.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
            let flush = GdiFlush();
            if ReleaseDC(hwnd, dc) != 1 || n != area.h || flush == 0 {
                return Err(());
            }
        }
        Ok(())
    }
}

// Colors use Win32 COLORREF ordering. The display is BGRX.
fn mix(a: u32, b: u32, amount: u32) -> u32 {
    let c = |shift: u32| {
        (((a >> shift & 255) * (255 - amount) + (b >> shift & 255) * amount + 127) / 255) << shift
    };
    c(0) | c(8) | c(16)
}

fn over(pixel: &mut [u8], color: u32, a: u8) {
    if a == 0 {
        return;
    }
    let [red, green, blue, _] = color.to_le_bytes();
    if a == 255 {
        pixel.copy_from_slice(&[blue, green, red, 255]);
    } else {
        let a = u32::from(a);
        for (dst, src) in pixel.iter_mut().zip([blue, green, red]) {
            *dst = ((u32::from(*dst) * (255 - a) + u32::from(src) * a + 127) / 255) as u8;
        }
    }
}

// Signed distance in physical pixels, positive inside a rounded corner.
fn distance(dx: f32, dy: f32, radius: f32) -> f32 {
    if dx >= radius || dy >= radius {
        dx.min(dy)
    } else {
        radius - ((radius - dx) * (radius - dx) + (radius - dy) * (radius - dy)).sqrt()
    }
}

fn coverage(d: f32) -> u8 {
    ((d + 0.5).clamp(0., 1.) * 255. + 0.5) as u8
}

fn rounded(frame: &mut Frame<'_>, area: Area, radius: i32, fill: u32, edge: u32, width: i32) {
    let radius = radius.min(area.w.min(area.h) / 2) as f32;
    for y in 0..area.h {
        let dy = y.min(area.h - 1 - y) as f32 + 0.5;
        let row = area.row(frame, y);
        for (x, pixel) in frame.display[row]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let dx = (x as i32).min(area.w - 1 - x as i32) as f32 + 0.5;
            let d = distance(dx, dy, radius);
            let color = if width != 0 && d < width as f32 + 0.5 {
                mix(edge, fill, coverage(d - width as f32).into())
            } else {
                fill
            };
            over(pixel, color, coverage(d));
        }
    }
}

pub(super) struct Toolbar {
    geo: Geometry,
    colors: Palette,
    under_bar: Backing,
    under_pop: Backing,
    glyphs: [Option<icons::Glyph>; RecordOptions as usize + 1],
    text: Option<Labels>,
}

impl Toolbar {
    pub(super) fn new(monitor: Rect, dpi: u32, colors: Palette) -> Result<Self, ()> {
        Ok(Self {
            geo: Geometry::new(monitor, dpi)?,
            colors,
            under_bar: Backing::default(),
            under_pop: Backing::default(),
            glyphs: Default::default(),
            text: None,
        })
    }

    pub(super) fn scratch_bytes(&self) -> usize {
        let g = self.geo;
        let pixels = |w, h| (g.px(w) + 4) * (g.px(h) + 4);
        // Saved display regions including both shadows, a one-line text DIB
        // and single-channel vector glyphs. Tooltips and menu are exclusive.
        let bar = pixels(576, 78);
        let pop = pixels(304, 252).max(pixels(576, 60));
        let masks = g.px(24).pow(2) * self.glyphs.len() as i32;
        (4 * (bar + pop + pixels(552, 24) + 3 * pixels(552, 290)) + masks) as usize
    }

    // A visible pill owns a press too. Do not retain hover when moving
    // off a button into its tooltip, or cover the scene with a hidden bar.
    pub(super) fn covers(&self, p: (u32, u32)) -> bool {
        let pad = self.geo.px(12);
        [&self.under_bar, &self.under_pop]
            .iter()
            .any(|b| b.area.is_some_and(|a| a.inset(pad).contains(p)))
    }

    pub(super) fn contains(&self, p: (u32, u32), menu: bool) -> bool {
        self.geo.bar.contains(p) || (menu && self.geo.menu().contains(p))
    }

    pub(super) fn hit(&self, p: (u32, u32), menu: bool) -> Option<Button> {
        if self.geo.bar.contains(p) {
            let buttons = self.geo.buttons();
            return (0..buttons.len())
                .find(|&i| self.geo.cell(i).contains(p))
                .map(|i| buttons[i]);
        }
        if menu && self.geo.menu().contains(p) {
            return (0..TOOLS.len())
                .find(|&i| self.geo.row(i).contains(p))
                .map(|i| TOOLS[i]);
        }
        None
    }

    pub(super) fn clear(&mut self, frame: &mut Frame<'_>) {
        // Popup shadows can overlap the bottom of the bar.
        self.under_pop.restore(frame);
        self.under_bar.restore(frame);
    }

    fn card(
        &mut self,
        frame: &mut Frame<'_>,
        area: Area,
        radius: i32,
        pop: bool,
    ) -> Result<(), ()> {
        let g = self.geo;
        let c = self.colors;
        let pad = g.px(12);
        let shadow = area.inset(-pad);
        let backing = if pop {
            &mut self.under_pop
        } else {
            &mut self.under_bar
        };
        backing.save(frame, shadow)?;
        // Soft offset shadow. Skip the opaque middle of the card.
        let r = g.px(radius);
        let offset = g.px(3);
        let blur = g.px(9) as f32;
        for y in 0..shadow.h {
            let v = y - pad - offset;
            let dy = v.min(area.h - 1 - v) as f32 + 0.5;
            let row = shadow.row(frame, y);
            for (x, pixel) in frame.display[row]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .enumerate()
            {
                let u = x as i32 - pad;
                let dx = u.min(area.w - 1 - u) as f32 + 0.5;
                if dx >= r as f32 && dy >= offset as f32 {
                    continue;
                }
                let alpha = (1. + distance(dx, dy, r as f32) / blur).clamp(0., 1.);
                over(
                    pixel,
                    0,
                    (alpha * alpha * if c.dark { 102. } else { 62. }) as u8,
                );
            }
        }
        let edge = if c.surface == c.background {
            c.text
        } else {
            mix(c.surface, c.text, if c.dark { 50 } else { 38 })
        };
        rounded(frame, area, r, c.surface, edge, g.px(1));
        Ok(())
    }

    fn icon(&mut self, frame: &mut Frame<'_>, button: Button, center: (i32, i32), color: u32) {
        let side = self.geo.px(24);
        let glyph =
            self.glyphs[button as usize].get_or_insert_with(|| icons::Glyph::new(button, side));
        let area = Area {
            x: center.0 - side / 2,
            y: center.1 - side / 2,
            w: side,
            h: side,
        };
        for (y, line) in glyph.alpha.chunks_exact(side as usize).enumerate() {
            let row = area.row(frame, y as i32);
            for (pixel, &a) in frame.display[row]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(line)
            {
                over(pixel, color, a);
            }
        }
    }

    fn button(
        &self,
        frame: &mut Frame<'_>,
        button: Button,
        cell: Area,
        state: State,
    ) -> (u32, u32) {
        let g = self.geo;
        let c = self.colors;
        let enabled = state.enabled(button);
        let active = enabled && state.active(button);
        let hot = enabled && state.hover == Some(button);
        let pressed = hot && state.pressed == Some(button);
        let focused = state.focus == Some(button);
        let primary = active && matches!(button, Copy | Edit | Start);
        let picked = active && !primary;
        let accent = if ink(c.accent) == ink(c.surface) {
            mix(c.accent, c.text, 154)
        } else {
            c.accent
        };
        let mut bg = if primary {
            c.accent
        } else if picked {
            mix(c.surface, accent, 38)
        } else {
            c.surface
        };
        let mut fg = if primary {
            ink(bg)
        } else if picked {
            accent
        } else {
            c.text
        };
        if !enabled {
            fg = mix(c.surface, c.text, 86);
        }
        if hot {
            if button == Close {
                bg = kirizen::theme::native(if pressed { 0x9b1929 } else { 0xc42b3b });
                fg = 0xffffff;
            } else {
                bg = mix(bg, fg, if pressed { 56 } else { 24 });
            }
        }
        let tile = cell.inset(g.px(2));
        if focused {
            rounded(frame, cell, g.px(11), c.surface, c.text, g.px(2));
        }
        if active || hot || focused {
            let border = if primary && ink(bg) == ink(c.surface) {
                accent
            } else {
                bg
            };
            rounded(frame, tile, g.px(9), bg, border, g.px(1));
        }
        if picked {
            let (x, y) = cell.center();
            let indicator = if TOOLS.contains(&button) {
                Area {
                    x: cell.x + g.px(2),
                    y: y - g.px(6),
                    w: g.px(3),
                    h: g.px(12),
                }
            } else {
                Area {
                    x: x - g.px(6),
                    y: cell.y + cell.h - g.px(4),
                    w: g.px(12),
                    h: g.px(2),
                }
            };
            if button == More && state.special().is_some() {
                for dx in [-5, 0, 5] {
                    let dot = Area {
                        x: x + dx * g.dpi / 96 - g.px(1),
                        y: indicator.y,
                        w: g.px(2),
                        h: g.px(2),
                    };
                    rounded(frame, dot, g.px(1), fg, fg, 0);
                }
            } else {
                rounded(frame, indicator, g.px(2), fg, fg, 0);
            }
        }
        (bg, fg)
    }

    pub(super) fn draw(&mut self, frame: &mut Frame<'_>, state: State) -> Result<(), ()> {
        self.clear(frame);
        self.geo.recording = state.recording.is_some();
        if self.geo.ready != state.ready {
            let center = self.geo.bar.center().0;
            self.geo.ready = state.ready;
            self.geo.bar.w = self.geo.px(if state.ready { 366 } else { 552 });
            self.geo.bar.x = center - self.geo.bar.w / 2;
        }
        let g = self.geo;
        self.card(frame, g.bar, 16, false)?;
        let line = mix(self.colors.surface, self.colors.text, 48);
        let separators: &[i32] = if g.ready {
            &[133, 231]
        } else if g.recording {
            &[91, 193, 282, 386]
        } else {
            &[91, 295, 423]
        };
        for &x in separators {
            rounded(frame, g.area(x, 15, 1, 24), 0, line, line, 0);
        }
        for (i, &button) in g.buttons().iter().enumerate() {
            let cell = g.cell(i);
            let (bg, fg) = self.button(frame, button, cell, state);
            if matches!(button, Mp4 | Gif | Start) {
                let name = match button {
                    Start => tr(("Start", "Начать")),
                    Gif => "GIF",
                    _ => "MP4",
                };
                let labels = self.labels()?;
                let w = labels.width(name)?;
                let (mut x, y) = cell.center();
                if button == Start {
                    x += g.px(10);
                    let dot = Area {
                        x: x - w / 2 - g.px(20),
                        y: y - g.px(6),
                        w: g.px(12),
                        h: g.px(12),
                    };
                    rounded(frame, dot, g.px(6), fg, fg, 0);
                }
                labels.paint(
                    frame,
                    Area {
                        x: x - w / 2,
                        y: y - labels.h / 2,
                        w,
                        h: labels.h,
                    },
                    name,
                    bg,
                    fg,
                )?;
                continue;
            }
            let symbol = if button == More {
                state.special().unwrap_or(More)
            } else {
                button
            };
            self.icon(frame, symbol, cell.center(), fg);
        }
        if state.menu {
            self.menu(frame, state)?;
        } else if state.tip
            && state.pressed.is_none()
            && let Some(button) = state.focus.or(state.hover)
            && let Some(i) = g.buttons().iter().position(|&b| b == button)
        {
            self.pill(
                frame,
                if state.enabled(button) {
                    button.label()
                } else if button == Save {
                    tr((
                        "Auto-save requires Copy",
                        "Автосохранение доступно при копировании",
                    ))
                } else {
                    tr(("Audio requires MP4", "Звук доступен в MP4"))
                },
                if state.enabled(button) {
                    button.shortcut()
                } else {
                    ""
                },
                g.cell(i).center().0,
            )?;
        }
        Ok(())
    }

    fn labels(&mut self) -> Result<&mut Labels, ()> {
        if self.text.is_none() {
            self.text = Some(Labels::new(self.geo)?);
        }
        self.text.as_mut().ok_or(())
    }

    fn menu(&mut self, frame: &mut Frame<'_>, state: State) -> Result<(), ()> {
        let g = self.geo;
        let c = self.colors;
        self.card(frame, g.menu(), 14, true)?;
        for (i, button) in TOOLS.into_iter().enumerate() {
            let row = g.row(i);
            let (bg, fg) = self.button(frame, button, row, state);
            let cy = row.center().1;
            self.icon(frame, button, (row.x + g.px(22), cy), fg);
            let labels = self.labels()?;
            let key = button.shortcut();
            let width = labels.width(key)?;
            let right = row.x + row.w - g.px(14);
            let x = row.x + g.px(42);
            let label = Area {
                x,
                y: cy - labels.h / 2,
                w: right - width - x - g.px(8),
                h: labels.h,
            };
            labels.paint(frame, label, button.label(), bg, c.text)?;
            let hotkey = Area {
                x: right - width,
                w: width,
                ..label
            };
            labels.paint(frame, hotkey, key, bg, c.muted)?;
        }
        Ok(())
    }

    fn pill(&mut self, frame: &mut Frame<'_>, label: &str, key: &str, cx: i32) -> Result<(), ()> {
        let g = self.geo;
        let c = self.colors;
        let text = self.labels()?;
        let name_w = text.width(label)?;
        let key_w = if key.is_empty() {
            0
        } else {
            text.width(key)? + g.px(14)
        };
        let w = (g.px(24) + name_w + key_w + if key_w > 0 { g.px(6) } else { 0 }).min(g.bar.w);
        let x = (cx - w / 2).clamp(g.bar.x, g.bar.x + g.bar.w - w);
        let y = if self.under_bar.area.is_none() {
            g.bar.y
        } else {
            g.bar.y + g.px(62)
        };
        let area = Area {
            x,
            y,
            w,
            h: g.px(36),
        };
        self.card(frame, area, 11, true)?;
        let cy = area.center().1;
        let text = self.labels()?;
        let name = Area {
            x: x + g.px(12),
            y: cy - text.h / 2,
            w: name_w.min(w - g.px(24) - key_w),
            h: text.h,
        };
        text.paint(frame, name, label, c.surface, c.text)?;
        if key_w != 0 {
            let cap = Area {
                x: x + w - g.px(7) - key_w,
                y: cy - g.px(12),
                w: key_w,
                h: g.px(24),
            };
            let fill = mix(c.surface, c.text, 22);
            rounded(frame, cap, g.px(6), fill, fill, 0);
            text.paint(
                frame,
                Area {
                    x: cap.x + g.px(7),
                    w: key_w - g.px(14),
                    ..name
                },
                key,
                fill,
                c.text,
            )?;
        }
        Ok(())
    }

    pub(super) fn message(&mut self, frame: &mut Frame<'_>, label: &str) -> Result<(), ()> {
        if !label.is_empty() && self.under_pop.area.is_none() {
            self.pill(frame, label, "", self.geo.bar.center().0)?;
        }
        Ok(())
    }
}

// No DC, font resolution, text calls or bitmap creation on the activation
// path. Once requested, reuse one clipped scanline band for this session.
#[derive(Default)]
struct Labels {
    dc: HDC,
    bitmap: HBITMAP,
    font: HFONT,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl Labels {
    fn new(g: Geometry) -> Result<Self, ()> {
        let mut this = Self {
            w: g.px(552),
            h: g.px(24),
            ..Default::default()
        };
        // SAFETY: Private DC, top-down 32-bit DIB and font are created and
        // used exclusively on the overlay thread. Dimensions are bounded by
        // Geometry. Initialize the full DIB before selecting it. Drop handles
        // partial creation and restores selections by deleting the DC first.
        unsafe {
            this.dc = CreateCompatibleDC(null_mut());
            if this.dc.is_null() {
                return Err(());
            }
            let mut raw = null_mut();
            this.bitmap = CreateDIBSection(
                this.dc,
                &packed_info(this.w, this.h),
                DIB_RGB_COLORS,
                &mut raw,
                null_mut(),
                0,
            );
            if this.bitmap.is_null() || raw.is_null() {
                return Err(());
            }
            this.bits = raw.cast();
            this.bits.write_bytes(0, (this.w * this.h * 4) as usize);
            this.font = CreateFontW(
                -g.px(14),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                ANTIALIASED_QUALITY.into(),
                0,
                w!("Segoe UI"),
            );
            if this.font.is_null()
                || SelectObject(this.dc, this.bitmap).is_null()
                || SelectObject(this.dc, this.font).is_null()
            {
                return Err(());
            }
        }
        Ok(this)
    }

    fn size(&self, chars: &[u16]) -> Result<SIZE, ()> {
        let mut size = SIZE::default();
        let len = i32::try_from(chars.len()).map_err(|_| ())?;
        // SAFETY: Positive bounded buffer length, live private DC and writable
        // output. GDI does not retain either borrow.
        if unsafe { GetTextExtentPoint32W(self.dc, chars.as_ptr(), len, &mut size) } == 0 {
            return Err(());
        }
        Ok(size)
    }

    fn width(&self, label: &str) -> Result<i32, ()> {
        self.size(&label.encode_utf16().collect::<Vec<_>>())
            .map(|s| s.cx)
    }

    fn paint(
        &mut self,
        frame: &mut Frame<'_>,
        area: Area,
        label: &str,
        background: u32,
        color: u32,
    ) -> Result<(), ()> {
        let chars: Vec<_> = label.encode_utf16().collect();
        let size = self.size(&chars)?;
        if area.w <= 0 || area.w > self.w || area.h != self.h {
            return Err(());
        }
        let clip = RECT {
            left: 0,
            top: 0,
            right: area.w,
            bottom: area.h,
        };
        // SAFETY: Clip all GDI writes to the selected DIB. The UTF-16 label
        // lives through the call, the full band was initialized and opaque
        // text replaces the requested columns. Flush GDI before reading any
        // bits. The borrow ends before the next GDI access on this thread.
        unsafe {
            if SetBkColor(self.dc, background) == CLR_INVALID
                || SetTextColor(self.dc, color) == CLR_INVALID
                || ExtTextOutW(
                    self.dc,
                    0,
                    (area.h - size.cy) / 2,
                    ETO_OPAQUE | ETO_CLIPPED,
                    &clip,
                    chars.as_ptr(),
                    chars.len() as u32,
                    null(),
                ) == 0
                || GdiFlush() == 0
            {
                return Err(());
            }
            for y in 0..area.h {
                let dst = area.row(frame, y);
                let src = std::slice::from_raw_parts(
                    self.bits.add((y * self.w * 4) as usize),
                    area.w as usize * 4,
                );
                frame.display[dst].copy_from_slice(src);
            }
        }
        Ok(())
    }
}

impl Drop for Labels {
    fn drop(&mut self) {
        // SAFETY: The DC is private. Destroying it deselects both owned GDI
        // objects. No bits or font references escape the painting methods.
        unsafe {
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kirizen::theme::native;

    fn colors(dark: bool) -> Palette {
        let (surface, text) = if dark {
            (0x20262b, 0xf5f7fa)
        } else {
            (0xffffff, 0x172b32)
        };
        Palette {
            background: native(0x909090),
            surface: native(surface),
            text: native(text),
            muted: native(0x747f8a),
            accent: native(0x14796c),
            dark,
        }
    }

    fn initial() -> State {
        State {
            mode: Region,
            action: Copy,
            auto_save: false,
            ready: false,
            recording: None,
            zoom: false,
            adjust: false,
            menu: false,
            hover: None,
            pressed: None,
            focus: None,
            tip: false,
        }
    }

    fn center(r: Area) -> (u32, u32) {
        let (x, y) = r.center();
        (x as u32, y as u32)
    }

    #[test]
    fn cell_and_menu_hit_testing_uses_the_selected_monitor_and_actual_scale() {
        for dpi in [96, 120, 144, 168, 192, 240, 288, 384, 480] {
            let screen = Rect::new(1920, 200, 5760, 2360).unwrap();
            let bar = Toolbar::new(screen, dpi, colors(false)).unwrap();
            let g = bar.geo;
            assert_eq!(center(g.bar).0, 3840);
            assert!(!bar.contains((1919, 200), true));
            for (i, key) in MAIN.into_iter().enumerate() {
                let p = center(g.cell(i));
                assert_eq!(bar.hit(p, false), Some(key));
                assert!(bar.contains(p, false));
            }
            for (i, key) in TOOLS.into_iter().enumerate() {
                let p = center(g.row(i));
                assert_eq!(bar.hit(p, true), Some(key));
                assert!(bar.contains(p, true));
                assert!(!bar.contains(p, false));
                assert_eq!(bar.hit(p, false), None);
            }
            for x in [3, 91, 295, 423, 549] {
                let p = center(g.area(x, 26, 1, 1));
                assert!(bar.contains(p, false));
                assert_eq!(bar.hit(p, false), None);
            }
        }
    }

    #[test]
    fn vector_paths_have_coverage_and_antialiased_edges_at_each_scale() {
        for side in [24, 30, 36, 48, 72, 120] {
            for button in MAIN.into_iter().chain(TOOLS) {
                let mask = icons::Glyph::new(button, side).alpha;
                assert!(mask.iter().any(|&a| a >= 204), "{button:?} {side}");
                assert!(
                    mask.iter().any(|&a| (1..255).contains(&a)),
                    "{button:?} {side}"
                );
                assert!(!button.label().is_empty() && !button.shortcut().is_empty());
            }
        }
    }

    #[test]
    fn initial_paint_needs_no_font_and_interaction_never_mutates_the_source() {
        let layout = Layout::packed(960, 640).unwrap();
        let source = vec![0x76; 960 * 640 * 4];
        let screen = Rect::new(0, 0, 960, 640).unwrap();
        for dark in [true, false] {
            let mut frame = Frame::new(ImageView::new(layout, &source).unwrap()).unwrap();
            frame.update(Rect::new(270, 32, 635, 421).unwrap());
            let before = frame.display.clone();
            let mut bar = Toolbar::new(screen, 96, colors(dark)).unwrap();
            bar.draw(&mut frame, initial()).unwrap();
            assert!(bar.text.is_none());
            let first = frame.display.clone();
            assert!(first != before);
            assert_eq!(bar.hit((321, 45), false), Some(Region));
            assert_eq!(bar.hit((525, 45), false), Some(Copy));
            assert_eq!(bar.hit((729, 45), false), Some(Close));
            let hover = State {
                hover: Some(Edit),
                ..initial()
            };
            bar.draw(&mut frame, hover).unwrap();
            let hot = frame.display.clone();
            assert!(hot != first);
            bar.draw(
                &mut frame,
                State {
                    pressed: Some(Edit),
                    ..hover
                },
            )
            .unwrap();
            assert!(frame.display != hot);
            bar.draw(
                &mut frame,
                State {
                    focus: Some(Edit),
                    ..initial()
                },
            )
            .unwrap();
            assert!(frame.display != hot && frame.display != first);
            bar.draw(&mut frame, initial()).unwrap();
            assert!(frame.display == first);
            bar.clear(&mut frame);
            assert!(before == frame.display);
            assert!(source.iter().all(|&b| b == 0x76));
        }
    }

    #[test]
    fn menu_tip_and_status_restore_overlapping_pixels_within_budget() {
        let layout = Layout::packed(1024, 768).unwrap();
        let source = vec![0x99; 1024 * 768 * 4];
        let mut frame = Frame::new(ImageView::new(layout, &source).unwrap()).unwrap();
        let before = frame.display.clone();
        for dpi in [96, 120, 144, 192, 288] {
            let screen = Rect::new(120, 72, 1024, 768).unwrap();
            let mut bar = Toolbar::new(screen, dpi, colors(true)).unwrap();
            for key in MAIN {
                bar.draw(
                    &mut frame,
                    State {
                        hover: Some(key),
                        tip: true,
                        ..initial()
                    },
                )
                .unwrap();
                assert!(bar.under_pop.area.is_some());
            }
            bar.draw(
                &mut frame,
                State {
                    menu: true,
                    action: Ocr,
                    focus: Some(Adjust),
                    ..initial()
                },
            )
            .unwrap();
            let labels = bar.text.as_ref().unwrap();
            let used = bar.under_bar.pixels.len()
                + bar.under_pop.pixels.len()
                + (labels.w * labels.h * 4) as usize
                + bar
                    .glyphs
                    .iter()
                    .flatten()
                    .map(|g| g.alpha.len())
                    .sum::<usize>();
            assert!(used <= bar.scratch_bytes());
            bar.clear(&mut frame);
            assert!(frame.display == before);
            bar.message(&mut frame, "1280 × 720").unwrap();
            assert!(frame.display != before);
            bar.clear(&mut frame);
            assert!(frame.display == before);
        }
    }
}
