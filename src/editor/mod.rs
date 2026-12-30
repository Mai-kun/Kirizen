//! One visible document per worker. No editor state before an explicit request.
//! Native callbacks borrow paint data only. Mutations and modal dialogs run
//! on the outer message loop, never with a document borrowed by a callback.
mod document;
mod paint;
mod raster;
mod text;
mod toolbar;
mod viewport;
#[cfg(test)]
pub(crate) fn ocr_fixture(text: &str) -> (u32, u32, Vec<u8>) {
    let m = text::render(text, 40).unwrap();
    (m.width, m.height, m.coverage)
}

use document::{Document, Op};
use kirizen::{
    config::{Action, Settings},
    image::{OwnedImage, Rect},
    locale::{error, tr},
    theme::{self, Palette},
};
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use viewport::View;
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

include!("types.rs");
struct Options {
    color: u32,
    width: u32,
    opacity: u8,
    fill: bool,
    size: u32,
    text: String,
    resize: Option<(u32, u32)>,
}

const COMMAND: u32 = WM_APP + 10;
const LAYOUT: u32 = WM_APP + 11;
const THEME: u32 = WM_APP + 12;
const CANCEL: u32 = WM_APP + 13;
const CLOSE: u32 = WM_APP + 14;
const FAIL: u32 = WM_APP + 15;
const STYLE: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;

struct Canvas {
    doc: Document,
    view: View,
    area: RECT,
    bar: RECT,
    colors: Palette,
    surface: paint::Surface,
    drag: Option<Mark>,
    cursor: Option<(u32, u32)>,
    pan: Option<(i32, i32)>,
    dpi: u32,
    feedback: &'static str,
}
thread_local! {
    static STATE:RefCell<Option<Canvas>>=const{RefCell::new(None)};
}
fn canvas<T>(f: impl FnOnce(&mut Canvas) -> T) -> T {
    STATE.with_borrow_mut(|s| f(s.as_mut().expect("active editor loop")))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn px(v: i32, dpi: u32) -> i32 {
    (v * dpi as i32 + 48) / 96
}

fn editor_dpi(native: u32) -> u32 {
    #[cfg(test)]
    if let Some(dpi) = PREVIEW_DPI.get() {
        return dpi;
    }
    native.max(96)
}

impl Canvas {
    fn resize(&mut self, mut area: RECT) {
        self.bar = RECT {
            top: area.bottom - px(32, self.dpi),
            ..area
        };
        area.bottom = self.bar.top;
        self.area = area;
        self.view
            .layout(area.right - area.left, area.bottom - area.top);
    }
    fn paint(&mut self, dc: HDC, client: RECT) -> Result<(), ()> {
        let v = self.view;
        let mut status = format!(
            "  {} × {}    ·    {} {:.0}%    ·    {} KiB    {}",
            v.iw,
            v.ih,
            if v.fit {
                tr(("Fit", "Вписать"))
            } else if v.factor() == 1.0 {
                tr(("Actual", "Оригинал"))
            } else {
                tr(("Zoom", "Масштаб"))
            },
            100. * v.factor(),
            self.doc.history_bytes().div_ceil(1024),
            self.feedback
        );
        if let Some((x, y)) = self.cursor {
            status.push_str(&format!("    ({x}, {y})"))
        }
        if let Some(mark) = &self.drag
            && let (Some(a), Some(b)) = (mark.points.first(), mark.points.last())
        {
            status.push_str(&format!(
                "    {} × {}",
                a.0.abs_diff(b.0) + 1,
                a.1.abs_diff(b.1) + 1
            ))
        }
        let status = wide(&status);
        // SAFETY: transient paint DC and stock objects. WS_CLIPCHILDREN
        // protects native controls. Do not clear the double-buffered canvas.
        unsafe {
            let state = SaveDC(dc);
            if state == 0 {
                return Err(());
            }
            ExcludeClipRect(
                dc,
                self.area.left,
                self.area.top,
                self.area.right,
                self.area.bottom,
            );
            SetDCBrushColor(dc, self.colors.background);
            FillRect(dc, &client, GetStockObject(DC_BRUSH));
            SetTextColor(dc, self.colors.text);
            SetBkMode(dc, TRANSPARENT as i32);
            let font = CreateFontW(
                -px(14, self.dpi),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                CLEARTYPE_QUALITY.into(),
                0,
                w!("Segoe UI"),
            );
            if !font.is_null() {
                SelectObject(dc, font);
            }
            let mut bar = self.bar;
            DrawTextW(
                dc,
                status.as_ptr(),
                -1,
                &mut bar,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            RestoreDC(dc, state);
            if !font.is_null() {
                DeleteObject(font);
            }
        }
        if self.area.right > self.area.left && self.area.bottom > self.area.top {
            self.surface.paint(
                dc,
                self.area,
                v,
                self.doc.view(),
                self.drag.as_ref(),
                self.cursor,
                self.colors,
            )?;
        }
        Ok(())
    }
    fn finish(&mut self) -> Result<(), ()> {
        let Some(m) = self.drag.take() else {
            return Ok(());
        };
        if m.tool == Tool::Redact {
            let area = Rect::from_drag(m.points[0], *m.points.last().ok_or(())?).map_err(|_| ())?;
            return crate::redact::release(self.doc.view(), area, self.doc.has_filter());
        }
        let op = if m.tool == Tool::Crop {
            Op::Crop(Rect::from_drag(m.points[0], *m.points.last().ok_or(())?).map_err(|_| ())?)
        } else {
            Op::Draw(m)
        };
        self.doc.apply(op)
    }
    fn point(&mut self, p: (u32, u32)) -> Result<(), ()> {
        if let Some(m) = &mut self.drag {
            if m.tool == Tool::Step {
                return Ok(());
            }
            if m.points.last() == Some(&p) {
                return Ok(());
            }
            if !matches!(m.tool, Tool::Pen | Tool::Highlight | Tool::Erase) {
                m.points.truncate(1)
            }
            if m.points.len() >= 8192 {
                return Err(());
            }
            m.points.try_reserve(1).map_err(|_| ())?;
            m.points.push(p);
        }
        Ok(())
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: only native window messages are forwarded. No raw Rust state
    // pointer crosses the window boundary. Commands carry scalar IDs.
    unsafe {
        if let Some(value) = toolbar::message(hwnd, msg, wp, lp) {
            return value;
        }
        let command = match msg {
            WM_COMMAND => COMMAND,
            WM_CLOSE => CLOSE,
            WM_SIZE => {
                if wp as u32 == SIZE_MINIMIZED {
                    return 0;
                }
                // The system sizing loop dispatches WM_SIZE synchronously and
                // can defer our private layout message until mouse-up. Keep
                // cached hit testing and paint geometry current inside it.
                let mut client = RECT::default();
                if GetClientRect(hwnd, &mut client) != 0 && client.right > 0 && client.bottom > 0 {
                    STATE.with(|slot| {
                        if let Ok(mut state) = slot.try_borrow_mut()
                            && let Some(s) = state.as_mut()
                        {
                            s.resize(toolbar::canvas_area(client.right, client.bottom, s.dpi));
                        }
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
                LAYOUT
            }
            WM_THEMECHANGED | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => THEME,
            WM_CANCELMODE => {
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
                CANCEL
            }
            WM_CAPTURECHANGED | WM_KILLFOCUS => CANCEL,
            WM_DPICHANGED => {
                kirizen::identity::resize(hwnd, wp as u16 as u32);
                let r = &*(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                LAYOUT
            }
            WM_GETMINMAXINFO => {
                let limits = &mut *(lp as *mut MINMAXINFO);
                let dpi = editor_dpi(GetDpiForWindow(hwnd));
                let mut r = RECT {
                    left: 0,
                    top: 0,
                    right: px(860, dpi),
                    bottom: px(452, dpi),
                };
                AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi);
                limits.ptMinTrackSize = POINT {
                    x: r.right - r.left,
                    y: r.bottom - r.top,
                };
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                let mut r = RECT::default();
                if !dc.is_null() && GetClientRect(hwnd, &mut r) != 0 {
                    STATE.with(|slot| {
                        if let Ok(mut state) = slot.try_borrow_mut()
                            && let Some(s) = state.as_mut()
                            && s.paint(dc, r).is_err()
                        {
                            PostMessageW(hwnd, FAIL, 0, 0);
                        }
                    });
                    toolbar::fields(hwnd, dc);
                }
                EndPaint(hwnd, &paint);
                return 0;
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        };
        PostMessageW(hwnd, command, wp, 0);
        0
    }
}

struct Editor<'a> {
    hwnd: HWND,
    toolbar: toolbar::Toolbar,
    settings: &'a Settings,
    tool: Tool,
    mouse: bool,
    middle: bool,
    paint_failed: bool,
}
impl Editor<'_> {
    fn refresh(&mut self) {
        let (undo, redo, dirty, changed, w, h) = canvas(|s| {
            let l = s.doc.view().layout();
            let changed = (s.view.iw, s.view.ih) != (l.width() as i32, l.height() as i32);
            if changed {
                let (w, h) = (s.view.width, s.view.height);
                s.view = View::new(l);
                s.view.layout(w, h);
                s.cursor = None;
            }
            (
                s.doc.can_undo(),
                s.doc.can_redo(),
                s.doc.dirty(),
                changed,
                l.width(),
                l.height(),
            )
        });
        if changed {
            self.toolbar.dimensions(w, h)
        }
        self.toolbar.update(self.tool, undo, redo);
        let title = wide(&format!(
            "{}Kirizen   ·   {}",
            if dirty { "* " } else { "" },
            tr(("Editor", "Редактор"))
        ));
        // SAFETY: owned HWND, string copied synchronously.
        unsafe {
            SetWindowTextW(self.hwnd, title.as_ptr());
        }
        self.invalidate();
    }

    fn invalidate(&self) {
        // SAFETY: repaint only this live editor. Background is painted together.
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    fn layout(&mut self) {
        let mut r = RECT::default();
        // SAFETY: window owned throughout its event loop.
        let dpi = unsafe {
            GetClientRect(self.hwnd, &mut r);
            editor_dpi(GetDpiForWindow(self.hwnd))
        };
        if r.bottom == 0 {
            return;
        }
        let area = self.toolbar.layout(r.right, r.bottom, dpi);
        canvas(|s| {
            s.dpi = dpi;
            s.resize(area)
        });
        self.invalidate();
    }
    fn theme(&mut self) {
        let colors = theme::palette(self.settings.theme, self.settings.accent);
        let dark = i32::from(colors.dark);
        // SAFETY: DWORD input copied synchronously. A rejected title color
        // leaves default system decoration.
        unsafe {
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                std::ptr::from_ref(&dark).cast(),
                4,
            );
        }
        canvas(|s| s.colors = colors);
        self.toolbar.retheme(colors);
        self.invalidate();
    }
    fn cancel_drag(&mut self) {
        canvas(|s| {
            s.drag = None;
            s.pan = None
        });
        self.mouse = false;
        // SAFETY: never release another window's capture.
        unsafe {
            if GetCapture() == self.hwnd {
                ReleaseCapture();
            }
        }
        self.invalidate()
    }
    fn close(&self) -> bool {
        if !canvas(|s| s.doc.dirty() || s.drag.is_some()) {
            return true;
        }
        kirizen::notice::discard()
    }

    fn command(&mut self, id: i32) -> Result<(), ()> {
        if self.mouse {
            return Ok(());
        }
        if self.toolbar.command(id) {
            return Ok(());
        }
        if canvas(|s| s.drag.is_some()) {
            if matches!(id, 128..=132) && self.tool == Tool::Redact {
                canvas(Canvas::finish)?;
                self.refresh();
                return Ok(());
            }
            if matches!(id, 128..=132) {
                canvas(Canvas::finish)?;
                self.refresh();
            } else {
                self.cancel_drag();
            }
        }
        if matches!(id, 128..=132) && self.tool == Tool::Redact {
            error(tr((
                "Drag a rectangle to export a redacted PNG. Switch tools to use the original document.",
                "Выделите прямоугольник для сохранения PNG со скрытыми данными. Для работы с исходным документом смените инструмент.",
            )));
            return Ok(());
        }
        canvas(|s| s.feedback = "");
        match id {
            100..=116 => {
                self.tool = TOOLS[(id - 100) as usize];
            }
            120 if canvas(|s| s.doc.can_undo()) => canvas(|s| s.doc.undo())?,
            121 if canvas(|s| s.doc.can_redo()) => canvas(|s| s.doc.redo())?,
            122 => canvas(|s| s.doc.apply(Op::Rotate))?,
            123 => {
                let (w, h) = self.toolbar.options()?.resize.ok_or(())?;
                canvas(|s| s.doc.apply(Op::Resize(w, h)))?;
            }
            124 | 125 => canvas(|s| s.view.reset(id == 124)),
            126 | 127 => canvas(|s| {
                s.view
                    .zoom(id == 127, (s.view.width / 2, s.view.height / 2))
            }),
            130 => {
                if let Err(message) = canvas(|s| crate::ocr::show(s.doc.view())) {
                    error(message)
                }
            }
            131 | 132 => {
                let extension = if id == 131 { "jpg" } else { "webp" };
                match canvas(|s| {
                    crate::codecs::save(s.doc.view(), extension, self.settings.quality)
                }) {
                    Ok(true) => canvas(|s| {
                        s.feedback = if id == 131 {
                            tr(("JPEG exported", "Экспорт в JPEG выполнен"))
                        } else {
                            tr(("WebP exported", "Экспорт в WebP выполнен"))
                        }
                    }),
                    Ok(false) => {}
                    Err(message) => error(message),
                }
            }
            133 => self.toolbar.choose_color(canvas(|s| s.colors)),
            128 | 129 => {
                let action = if id == 128 {
                    Action::Copy
                } else {
                    Action::Save
                };
                let (copied, saved) =
                    canvas(|s| crate::session::edited_output(s.doc.view(), action, self.settings));
                if saved {
                    canvas(|s| s.doc.mark_saved());
                }
                if copied || saved {
                    canvas(|s| {
                        s.feedback = if saved {
                            tr(kirizen::locale::key::PNG_SAVED)
                        } else {
                            tr(kirizen::locale::key::IMAGE_COPIED)
                        }
                    });
                    if self.settings.sound {
                        // SAFETY: nonblocking system sound, only on explicit output.
                        unsafe {
                            windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(MB_OK);
                        }
                    }
                }
            }
            _ => return Ok(()),
        }
        self.refresh();
        Ok(())
    }

    fn sample(&mut self, point: (u32, u32)) -> Result<(), ()> {
        let value = canvas(|s| crate::color::sample(s.doc.view(), point))?;
        let Some(rgb) = crate::color::inspect(value)? else {
            return Ok(());
        };
        self.toolbar.set_color(rgb);
        self.command(100)
    }
    fn start(&mut self, point: (u32, u32)) -> Result<(), ()> {
        let opt = self.toolbar.options()?;
        let mask = if self.tool == Tool::Text {
            Some(text::render(&opt.text, opt.size)?)
        } else {
            None
        };
        let m = Mark {
            number: canvas(|s| s.doc.next_number()),
            tool: self.tool,
            points: vec![point],
            color: opt.color,
            width: opt.width,
            opacity: opt.opacity,
            fill: opt.fill,
            mask,
        };
        canvas(|s| {
            s.feedback = "";
            s.drag = Some(m)
        });
        Ok(())
    }
    fn pointer(&mut self, m: &MSG) -> Result<(), ()> {
        let (p, v) = canvas(|s| {
            let x = (m.lParam as i16) as i32;
            let y = ((m.lParam >> 16) as i16) as i32;
            ((x - s.area.left, y - s.area.top), s.view)
        });
        let hit = v.pixel(p);
        match m.message {
            WM_LBUTTONDOWN | WM_MBUTTONDOWN if !self.mouse => {
                if p.0 < 0 || p.1 < 0 || p.0 >= v.width || p.1 >= v.height {
                    return Ok(());
                }
                let pan = m.message == WM_MBUTTONDOWN || self.tool == Tool::Pan;
                if !pan && (!v.inside(p) || self.tool == Tool::Resize) {
                    return Ok(());
                }
                self.cancel_drag();
                canvas(|s| s.cursor = None);
                // SAFETY: local foreground window, input capture lasts only
                // for this drag. Loss aborts the pending operation.
                unsafe {
                    if GetForegroundWindow() != self.hwnd {
                        return Ok(());
                    }
                    SetFocus(self.hwnd);
                    SetCapture(self.hwnd);
                    if GetCapture() != self.hwnd {
                        return Err(());
                    }
                }
                self.mouse = true;
                self.middle = m.message == WM_MBUTTONDOWN;
                if pan {
                    canvas(|s| s.pan = Some(p))
                } else {
                    self.start(hit)?
                }
            }
            WM_LBUTTONUP | WM_MBUTTONUP | WM_MOUSEMOVE if self.mouse => {
                if m.message != WM_MOUSEMOVE && (m.message == WM_MBUTTONUP) != self.middle {
                    return Ok(());
                }
                if m.message == WM_MOUSEMOVE && m.wParam & (if self.middle { 16 } else { 1 }) == 0 {
                    self.cancel_drag();
                    return Ok(());
                }
                // SAFETY: current queue and window, no pointer arguments.
                if unsafe { GetCapture() != self.hwnd || GetForegroundWindow() != self.hwnd } {
                    self.cancel_drag();
                    return Ok(());
                }
                canvas(|s| {
                    if let Some(old) = s.pan {
                        s.view.fit = false;
                        s.view.pan(p.0 - old.0, p.1 - old.1);
                        s.pan = Some(p);
                    } else if self.tool != Tool::Text {
                        s.point(hit)?
                    }
                    Ok(())
                })?;
                if m.message != WM_MOUSEMOVE {
                    self.mouse = false;
                    // SAFETY: verified ownership. Release before any dialog.
                    unsafe {
                        ReleaseCapture();
                    }
                    if self.tool == Tool::Sample && !self.middle {
                        canvas(|s| s.drag = None);
                        return self.sample(hit);
                    }
                    canvas(|s| {
                        s.pan = None;
                        s.finish()
                    })?;
                    self.refresh();
                }
            }
            _ => return Ok(()),
        }
        self.invalidate();
        Ok(())
    }
    fn keys(&mut self, m: &MSG) -> Result<bool, ()> {
        let k = m.wParam as u16;
        // SAFETY: interrogate only the active message queue.
        let (ctrl, shift, field) = unsafe {
            let id = GetDlgCtrlID(GetFocus());
            (
                GetKeyState(VK_CONTROL as i32) < 0,
                GetKeyState(VK_SHIFT as i32) < 0,
                matches!(id,140..=142|144|148..=153),
            )
        };
        if k == VK_ESCAPE {
            if self.mouse || canvas(|s| s.drag.is_some()) {
                self.cancel_drag()
            } else if m.lParam & (1 << 30) == 0 {
                // SAFETY: queue a scalar command to our own window.
                unsafe {
                    PostMessageW(self.hwnd, CLOSE, 0, 0);
                }
            }
            return Ok(true);
        }
        if self.mouse {
            return Ok(true);
        }
        if k == VK_RETURN
            && !ctrl
            && let Some(id) = self.toolbar.focused_button(m.hwnd)
        {
            // Owner-drawn buttons lack the default pushbutton behavior.
            // Activate just the focused command, once per key press.
            if m.lParam & (1 << 30) == 0 {
                self.command(id)?;
            }
            return Ok(true);
        }
        if field && !(ctrl && k == VK_S) && k != VK_F6 {
            return Ok(false);
        }
        let id = match (k, ctrl) {
            (VK_Z, true) if shift => 121,
            (VK_Z, true) => 120,
            (VK_Y, true) => 121,
            (VK_C, true) => 128,
            (VK_S, true) => 129,
            (VK_0, true) => 124,
            (VK_1, true) => 125,
            (VK_OEM_MINUS | VK_SUBTRACT, true) => 126,
            (VK_OEM_PLUS | VK_ADD, true) => 127,
            (VK_R, true) => 122,
            (VK_T, true) => 130,
            _ => 0,
        };
        if id != 0 {
            if m.lParam & (1 << 30) == 0 || id == 126 || id == 127 {
                self.command(id)?
            }
            return Ok(true);
        }
        if k == VK_F6 {
            // SAFETY: focus our own canvas for image-space keyboard input.
            unsafe {
                SetFocus(self.hwnd);
            }
            canvas(|s| {
                let v = &mut s.view;
                let point = s
                    .drag
                    .as_ref()
                    .and_then(|mark| mark.points.last().copied())
                    .unwrap_or(((v.iw / 2) as u32, (v.ih / 2) as u32));
                v.reveal(point);
                s.cursor = Some(point);
            });
            self.invalidate();
            return Ok(true);
        }
        if m.hwnd != self.hwnd {
            return Ok(false);
        }
        if matches!(k, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) {
            let amount = if shift { 10 } else { 1 };
            let dx = amount * (i32::from(k == VK_RIGHT) - i32::from(k == VK_LEFT));
            let dy = amount * (i32::from(k == VK_DOWN) - i32::from(k == VK_UP));
            canvas(|s| {
                let v = &mut s.view;
                if self.tool == Tool::Pan {
                    v.fit = false;
                    v.pan(dx * 8, dy * 8);
                    return Ok(());
                }
                let (x, y) = s.cursor.unwrap_or(((v.iw / 2) as u32, (v.ih / 2) as u32));
                let next = (
                    (x as i32 + dx).clamp(0, v.iw - 1) as u32,
                    (y as i32 + dy).clamp(0, v.ih - 1) as u32,
                );
                s.cursor = Some(next);
                v.reveal(next);
                s.point(next)
            })?;
        } else if k == VK_RETURN || k == VK_SPACE {
            if m.lParam & (1 << 30) != 0 {
                return Ok(true);
            }
            if canvas(|s| s.drag.is_some()) {
                canvas(Canvas::finish)?;
                self.refresh();
            } else if let Some(point) = canvas(|s| s.cursor)
                && !matches!(self.tool, Tool::Resize | Tool::Pan)
            {
                if self.tool == Tool::Sample {
                    self.sample(point)?;
                    return Ok(true);
                }
                self.start(point)?;
                if self.tool == Tool::Text {
                    canvas(Canvas::finish)?;
                    self.refresh();
                }
            }
        } else {
            return Ok(false);
        }
        self.invalidate();
        Ok(true)
    }

    fn event(&mut self, m: &MSG) -> Result<bool, ()> {
        if m.message == WM_MOUSEMOVE {
            toolbar::hover(m.hwnd)
        }
        if m.message == WM_KEYDOWN && self.keys(m)? {
            return Ok(true);
        }
        if m.message == WM_MOUSEWHEEL && !self.mouse {
            let mut p = POINT {
                x: m.lParam as i16 as i32,
                y: (m.lParam >> 16) as i16 as i32,
            };
            // SAFETY: screen point converted in place on the PMv2 thread.
            unsafe {
                ScreenToClient(self.hwnd, &mut p);
            }
            canvas(|s| {
                s.view.zoom(
                    (m.wParam >> 16) as i16 > 0,
                    (p.x - s.area.left, p.y - s.area.top),
                )
            });
            self.invalidate();
            return Ok(true);
        }
        if m.hwnd == self.hwnd {
            match m.message {
                COMMAND if m.wParam >> 16 == 0 => self.command(m.wParam as i32)?,
                LAYOUT => self.layout(),
                THEME => self.theme(),
                FAIL => {
                    if !self.paint_failed {
                        self.paint_failed = true;
                        error(tr((
                            "Cannot render this view. Try a smaller window.",
                            "Не удалось отобразить холст. Уменьшите окно.",
                        )))
                    }
                }
                CANCEL => {
                    // SAFETY: ignore a queued loss from an earlier drag
                    // when we already own a new capture.
                    if self.mouse
                        && unsafe {
                            GetCapture() != self.hwnd || GetForegroundWindow() != self.hwnd
                        }
                    {
                        self.cancel_drag()
                    }
                }
                WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP | WM_MOUSEMOVE => {
                    self.pointer(m)?
                }
                _ => return Ok(false),
            }
            return Ok(true);
        }
        Ok(false)
    }

    fn run(&mut self) -> Result<(), ()> {
        self.layout();
        self.theme();
        let dim = canvas(|s| s.doc.view().layout());
        self.toolbar.dimensions(dim.width(), dim.height());
        self.refresh();
        // SAFETY: window and all children belong to this UI thread. The OS
        // controls keyboard traversal. No Rust borrow crosses a message pump.
        unsafe {
            ShowWindow(self.hwnd, SW_SHOWNORMAL);
            SetForegroundWindow(self.hwnd);
            UpdateWindow(self.hwnd);
            SetFocus(self.hwnd);
            crate::mark("editor");
            let mut msg = MSG::default();
            loop {
                self.toolbar.follow_focus();
                match GetMessageW(&mut msg, null_mut(), 0, 0) {
                    -1 => return Err(()),
                    0 => return Ok(()),
                    _ => {}
                }
                if msg.hwnd == self.hwnd && msg.message == CLOSE {
                    if self.mouse {
                        self.cancel_drag();
                    }
                    if self.close() {
                        return Ok(());
                    }
                    continue;
                }
                match self.event(&msg) {
                    Ok(true) => continue,
                    Err(()) => {
                        self.cancel_drag();
                        error(tr((
                            "Check the tool values, text, dimensions or history limit. No change was applied.",
                            "Проверьте параметры, текст, размеры и лимит истории. Изменения не внесены.",
                        )));
                        continue;
                    }
                    Ok(false) => {}
                }
                if IsDialogMessageW(self.hwnd, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

pub(super) fn run(settings: &Settings, image: OwnedImage, captured: bool) -> Result<(), ()> {
    let mut doc = Document::new(image)?;
    if captured {
        doc.mark_unsaved()
    }
    let colors = theme::palette(settings.theme, settings.accent);
    // SAFETY: single document on this thread. Class and callback live until
    // process exit. Destroy the parent even if control initialization fails.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("KirizenEditor"),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(());
        }
        let dpi = GetDpiForSystem();
        let width = px(1190, dpi).min(GetSystemMetrics(SM_CXSCREEN) - 40);
        let height = px(790, dpi).min(GetSystemMetrics(SM_CYSCREEN) - 86);
        let hwnd = CreateWindowExW(
            0,
            class.lpszClassName,
            w!("Kirizen"),
            STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width,
            height,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        if hwnd.is_null() {
            return Err(());
        }
        kirizen::identity::attach(hwnd);
        let view = View::new(doc.view().layout());
        STATE.set(Some(Canvas {
            doc,
            view,
            area: RECT::default(),
            bar: RECT::default(),
            colors,
            surface: Default::default(),
            drag: None,
            cursor: None,
            pan: None,
            dpi,
            feedback: "",
        }));
        let result = toolbar::Toolbar::new(hwnd, colors).and_then(|toolbar| {
            Editor {
                hwnd,
                toolbar,
                settings,
                tool: Tool::Pen,
                mouse: false,
                middle: false,
                paint_failed: false,
            }
            .run()
        });
        DestroyWindow(hwnd);
        STATE.set(None);
        result
    }
}

#[cfg(test)]
thread_local! { static PREVIEW_DPI: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) }; }

/// Render real controls at a requested logical scale on the private gallery desktop.
#[cfg(test)]
#[test]
#[ignore = "inactive desktop gallery only"]
fn preview() {
    use kirizen::config::{Language, Theme};
    let request = std::env::var("KIRIZEN_EDITOR_GALLERY").unwrap();
    let (scale, language) = request.split_once('-').unwrap();
    let dpi = scale.parse::<u32>().unwrap();
    assert!(matches!(dpi, 96 | 144 | 192));
    PREVIEW_DPI.set(Some(dpi));
    let (language, theme) = match language {
        "en" => (Language::English, Theme::Light),
        "ru" => (Language::Russian, Theme::Dark),
        _ => panic!("unsupported language"),
    };
    kirizen::locale::set_language(language);
    let settings = Settings {
        language,
        theme,
        accent: 0x14796c,
        ..Default::default()
    };
    let mut scene = Vec::new();
    for y in 0..360_i32 {
        for x in 0..640_i32 {
            let rgb = if y > 320 - (x - 190).abs() / 4 {
                0x0b434b_u32
            } else if y > 220 + (x - 420).abs() / 4 {
                0x187470
            } else if y > 170 + (x - 180).abs() / 3 {
                0x549e99
            } else if (x - 464).pow(2) + (y - 116).pow(2) <= 42 * 42 {
                0xffd787
            } else {
                0xd5edea
            };
            scene.extend(rgb.to_le_bytes());
        }
    }
    // SAFETY: change only this disposable test UI thread.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    run(
        &settings,
        OwnedImage::from_packed(640, 360, scene).unwrap(),
        false,
    )
    .unwrap();
}
