//! Editor-only native controls. The parent owns the HWND tree. Its callback
//! reads only a copied paint snapshot, never a borrow of the document.
use super::{Options, Tool};
use kirizen::{locale::tr, theme::Palette};
use std::{
    cell::Cell,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED},
            Input::KeyboardAndMouse::EnableWindow,
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

const COLOR: i32 = 140;
const WIDTH: i32 = 141;
const ALPHA: i32 = 142;
const FILL: i32 = 143;
const SIZE: i32 = 144;
const TEXT: i32 = 148;
const NEW_W: i32 = 149;
const NEW_H: i32 = 150;
const INK: i32 = 151;
const TIP: i32 = 152;
const DENSITY: i32 = 153;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn scaled(v: i32, dpi: u32) -> i32 {
    (v * dpi as i32 + 48) / 96
}

#[derive(Clone, Copy)]
struct Paint {
    colors: Palette,
    dpi: u32,
    active: i32,
    hot: HWND,
    owner: HWND,
}

thread_local! { static PAINT: Cell<Option<Paint>> = const { Cell::new(None) }; }

/// Called only for dequeued moves. No tracking timer or subclass DLL.
pub(super) fn hover(child: HWND) {
    let Some(mut style) = PAINT.get() else { return };
    // SAFETY: compare handles from this thread's message queue. Repaint only
    // toolbar buttons still attached to this editor. No DC or pointers escape.
    unsafe {
        let next = if !child.is_null()
            && GetParent(child) == style.owner
            && matches!(GetDlgCtrlID(child),100..=110|120..=129)
        {
            child
        } else {
            null_mut()
        };
        if style.hot != next {
            let old = std::mem::replace(&mut style.hot, next);
            PAINT.set(Some(style));
            for h in [old, next] {
                if !h.is_null() && GetParent(h) == style.owner {
                    InvalidateRect(h, null(), 0);
                }
            }
        }
    }
}

// Original 16-unit line glyphs, always paired with localized button names.
fn glyph(dc: HDC, id: i32, dpi: u32, center: i32) {
    let paths: &[&[(i32, i32)]] = match id {
        100 => &[
            &[(1, 15), (2, 10), (12, 0), (16, 4), (6, 14), (1, 15)],
            &[(10, 2), (14, 6)],
        ],
        101 => &[
            &[(3, 9), (12, 0), (16, 4), (7, 13), (3, 9)],
            &[(4, 10), (1, 13), (6, 13)],
            &[(0, 16), (15, 16)],
        ],
        102 => &[
            &[(6, 15), (0, 9), (10, 0), (16, 6), (6, 15), (16, 15)],
            &[(5, 5), (11, 11)],
        ],
        103 => &[&[(1, 15), (15, 1)]],
        104 => &[&[(1, 15), (15, 1), (15, 9)], &[(15, 1), (7, 1)]],
        105 => &[&[(0, 2), (16, 2), (16, 14), (0, 14), (0, 2)]],
        106 => &[&[
            (0, 8),
            (1, 5),
            (4, 3),
            (8, 2),
            (12, 3),
            (15, 5),
            (16, 8),
            (15, 11),
            (12, 13),
            (8, 14),
            (4, 13),
            (1, 11),
            (0, 8),
        ]],
        107 => &[
            &[(1, 5), (1, 2), (15, 2), (15, 5)],
            &[(8, 2), (8, 15)],
            &[(4, 15), (12, 15)],
        ],
        108 => &[&[(3, 0), (3, 13), (16, 13)], &[(0, 3), (13, 3), (13, 16)]],
        109 => &[
            &[(8, 0), (8, 16)],
            &[(0, 8), (16, 8)],
            &[(5, 3), (8, 0), (11, 3)],
            &[(5, 13), (8, 16), (11, 13)],
            &[(3, 5), (0, 8), (3, 11)],
            &[(13, 5), (16, 8), (13, 11)],
        ],
        110 => &[
            &[(0, 10), (0, 16), (6, 16)],
            &[(0, 16), (16, 0), (16, 6)],
            &[(16, 0), (10, 0)],
        ],
        _ => return,
    };
    // SAFETY: borrowed owner-draw DC. Every path has at least two
    // vertices, and all coordinates are bounded design units.
    unsafe {
        for path in paths {
            for (i, &(x, y)) in path.iter().enumerate() {
                let x = scaled(x + 15, dpi);
                let y = center + scaled(y, dpi) - scaled(8, dpi);
                if i == 0 {
                    MoveToEx(dc, x, y, null_mut());
                } else {
                    LineTo(dc, x, y);
                }
            }
        }
    }
}

impl Paint {
    fn draw(self, item: DRAWITEMSTRUCT) {
        let id = item.CtlID as i32;
        let active = id == self.active;
        let disabled = item.itemState & ODS_DISABLED != 0;
        let hot = item.hwndItem == self.hot && !disabled;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let p = self.colors;
        let ink = if disabled { p.muted } else { p.text };
        let mut area = item.rcItem;
        let dc = item.hDC;
        // SAFETY: the button lends the DC and client bounds only for this
        // callback. Restore the original selection before returning. All
        // objects selected here are stock or owned by the toolbar.
        unsafe {
            let saved = SaveDC(dc);
            if saved == 0 {
                return;
            }
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(
                dc,
                if pressed || disabled {
                    p.background
                } else {
                    p.surface
                },
            );
            FillRect(dc, &area, brush);
            if active || hot || pressed || id == 129 {
                SetDCBrushColor(dc, if pressed { p.text } else { p.accent });
                FrameRect(dc, &area, brush);
            }
            if active {
                let mut bar = area;
                bar.right = scaled(5, self.dpi);
                SetDCBrushColor(dc, p.accent);
                FillRect(dc, &bar, brush);
                bar.left = bar.right;
                bar.right += scaled(1, self.dpi);
                SetDCBrushColor(dc, p.text);
                FillRect(dc, &bar, brush);
            }
            let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0);
            if font != 0 {
                SelectObject(dc, font as HFONT);
            }
            SetTextColor(dc, ink);
            SetBkMode(dc, TRANSPARENT as i32);
            let mut label = [0u16; 96];
            let len = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
            let align = if (100..=110).contains(&id) {
                SelectObject(dc, GetStockObject(DC_PEN));
                SetDCPenColor(dc, ink);
                glyph(dc, id, self.dpi, area.bottom / 2);
                area.left += scaled(44, self.dpi);
                DT_LEFT
            } else {
                DT_CENTER
            };
            if pressed {
                OffsetRect(&mut area, 0, 1);
            }
            DrawTextW(
                dc,
                label.as_ptr(),
                len,
                &mut area,
                align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            if item.itemState & ODS_FOCUS != 0 {
                let mut focus = item.rcItem;
                InflateRect(&mut focus, -4, -4);
                DrawFocusRect(dc, &focus);
            }
            RestoreDC(dc, saved);
        }
    }
}

/// # Safety
/// Forward only the original arguments from the editor window procedure.
pub(super) unsafe fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let style = PAINT.get()?;
    if style.owner != hwnd {
        return None;
    }
    // SAFETY: WM_DRAWITEM borrows a DRAWITEMSTRUCT. The color messages
    // supply a child DC synchronously. Stock brush remains owned by Windows.
    unsafe {
        match msg {
            WM_DRAWITEM if lp != 0 && matches!(wp,100..=110|120..=129) => {
                style.draw(*(lp as *const DRAWITEMSTRUCT));
                Some(1)
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let dc = wp as HDC;
                let bg = if msg == WM_CTLCOLOREDIT {
                    style.colors.surface
                } else {
                    style.colors.background
                };
                SetDCBrushColor(dc, bg);
                SetBkColor(dc, bg);
                SetTextColor(dc, style.colors.text);
                Some(GetStockObject(DC_BRUSH) as LRESULT)
            }
            _ => None,
        }
    }
}

struct Control {
    hwnd: HWND,
    group: i32,
    bounds: [i32; 4],
}

pub(super) struct Toolbar {
    hwnd: HWND,
    controls: Vec<Control>,
    font: HFONT,
    tool: Tool,
}

impl Toolbar {
    fn child(
        &mut self,
        class: PCWSTR,
        id: i32,
        name: &str,
        style: u32,
        bounds: [i32; 4],
        group: i32,
    ) -> Result<HWND, ()> {
        // SAFETY: created on the editor thread. System controls copy the
        // NUL-terminated name and retain no pointer into Rust state.
        let h = unsafe {
            CreateWindowExW(
                0,
                class,
                wide(name).as_ptr(),
                WS_CHILD | style,
                0,
                0,
                0,
                0,
                self.hwnd,
                id as HMENU,
                GetModuleHandleW(null()),
                null(),
            )
        };
        if h.is_null() {
            return Err(());
        }
        self.controls.push(Control {
            hwnd: h,
            group,
            bounds,
        });
        Ok(h)
    }

    fn field(&mut self, id: i32, label: &str, value: &str, x: i32, w: i32) -> Result<(), ()> {
        self.child(w!("STATIC"), 0, label, 0, [x, 54, w, 21], id)?;
        let style = if matches!(id, COLOR | INK | TEXT) {
            0
        } else {
            ES_NUMBER as u32
        };
        let edit = self.child(
            w!("EDIT"),
            id,
            value,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32 | style,
            [x, 75, w, 26],
            id,
        )?;
        // SAFETY: live EDIT, UTF-16 limit is passed by value.
        unsafe {
            SendMessageW(edit, EM_SETLIMITTEXT, if id == TEXT { 256 } else { 7 }, 0);
        }
        Ok(())
    }

    pub(super) fn new(hwnd: HWND, colors: Palette) -> Result<Self, ()> {
        PAINT.set(Some(Paint {
            owner: hwnd,
            colors,
            dpi: 0,
            active: 100,
            hot: null_mut(),
        }));
        let mut bar = Self {
            hwnd,
            controls: Vec::new(),
            font: null_mut(),
            tool: Tool::Pen,
        };
        let button = WS_TABSTOP | BS_OWNERDRAW as u32;
        let names = [
            ("Pen", "Перо"),
            ("Highlighter", "Маркер"),
            ("Eraser", "Ластик"),
            ("Line", "Линия"),
            ("Arrow", "Стрелка"),
            ("Rectangle", "Прямоугольник"),
            ("Ellipse", "Эллипс"),
            ("Text", "Текст"),
            ("Crop", "Обрезка"),
            ("Pan", "Панорама"),
            ("Resize", "Размер"),
        ];
        for (i, name) in names.into_iter().enumerate() {
            let n = i as i32;
            let y = 12
                + n * 40
                + if n >= 8 {
                    12
                } else if n >= 3 {
                    6
                } else {
                    0
                };
            bar.child(w!("BUTTON"), 100 + n, tr(name), button, [12, y, 172, 37], 0)?;
        }
        let row = [
            (120, ("Undo", "Отменить"), 84),
            (121, ("Redo", "Повторить"), 88),
            (122, ("Rotate 90°", "Поворот 90°"), 102),
            (124, ("Fit", "Вписать"), 72),
            (125, ("100%", "100%"), 52),
            (126, ("−", "−"), 32),
            (127, ("+", "+"), 32),
            (128, ("Copy", "Копия"), 64),
            (129, ("Save PNG", "Сохранить PNG"), 122),
        ];
        let mut x = 196;
        for (id, label, width) in row {
            bar.child(w!("BUTTON"), id, tr(label), button, [x, 12, width, 34], 0)?;
            x += width + if matches!(id, 121 | 122 | 127) { 8 } else { 4 };
        }
        let color = tr(("Color · hex", "Цвет · hex"));
        let width = tr(("Width · px", "Толщина"));
        let opacity = tr(("Opacity %", "Плотность %"));
        bar.field(COLOR, color, "#EB4747", 196, 104)?;
        bar.field(WIDTH, width, "4", 312, 92)?;
        bar.field(ALPHA, opacity, "100", 416, 112)?;
        bar.child(
            w!("BUTTON"),
            FILL,
            tr(("Fill shape", "Заливка")),
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [542, 74, 164, 26],
            FILL,
        )?;
        bar.field(INK, color, "#FFE036", 196, 104)?;
        bar.field(TIP, width, "20", 312, 92)?;
        bar.field(DENSITY, opacity, "40", 416, 112)?;
        bar.field(SIZE, tr(("Size · px", "Кегль · px")), "28", 312, 92)?;
        bar.field(
            TEXT,
            tr((
                "Text · click image to place",
                "Текст · щёлкните на изображении",
            )),
            "",
            540,
            342,
        )?;
        bar.field(NEW_W, tr(("Width · px", "Ширина · px")), "", 196, 112)?;
        bar.field(NEW_H, tr(("Height · px", "Высота · px")), "", 320, 112)?;
        bar.child(
            w!("BUTTON"),
            123,
            tr(("Apply size", "Применить")),
            button,
            [444, 70, 126, 32],
            123,
        )?;
        for (id, label) in [
            (
                160,
                ("Drag to crop the image.", "Выделите область для обрезки."),
            ),
            (
                161,
                (
                    "Drag to pan. Scroll to zoom.",
                    "Перетаскивайте для сдвига, крутите колесо для масштаба.",
                ),
            ),
            (
                162,
                (
                    "Restores original pixels.",
                    "Восстанавливает исходные пиксели.",
                ),
            ),
        ] {
            let x = if id == 162 { 420 } else { 196 };
            bar.child(w!("STATIC"), 0, tr(label), 0, [x, 75, 876 - x, 26], id)?;
        }
        bar.update(Tool::Pen, false, false);
        Ok(bar)
    }

    fn control(&self, id: i32) -> HWND {
        // SAFETY: owned parent and constant child ID.
        unsafe { GetDlgItem(self.hwnd, id) }
    }

    pub(super) fn dimensions(&self, w: u32, h: u32) {
        for (id, value) in [(NEW_W, w), (NEW_H, h)] {
            // SAFETY: valid edit handle and synchronously copied text.
            unsafe {
                SetWindowTextW(self.control(id), wide(&value.to_string()).as_ptr());
            }
        }
    }

    pub(super) fn retheme(&self, colors: Palette) {
        if let Some(style) = PAINT.get() {
            PAINT.set(Some(Paint { colors, ..style }));
            for c in &self.controls {
                // SAFETY: invalidate the child without retaining any pointers.
                unsafe {
                    InvalidateRect(c.hwnd, null(), 1);
                }
            }
        }
    }

    pub(super) fn layout(&mut self, w: i32, h: i32, dpi: u32) -> RECT {
        let dpi = dpi.clamp(48, 960);
        let px = |v| scaled(v, dpi);
        // SAFETY: this thread alone owns all controls. Fonts remain live
        // until every child stops using them or has been destroyed.
        unsafe {
            if let Some(style) = PAINT.get()
                && style.dpi != dpi
            {
                PAINT.set(Some(Paint { dpi, ..style }));
                let font = CreateFontW(
                    -px(15),
                    0,
                    0,
                    0,
                    FW_NORMAL as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    w!("Segoe UI"),
                );
                if !font.is_null() {
                    for child in &self.controls {
                        SendMessageW(child.hwnd, WM_SETFONT, font as WPARAM, 0);
                    }
                    if !self.font.is_null() {
                        DeleteObject(self.font);
                    }
                    self.font = font;
                }
                for child in &self.controls {
                    let [x, y, width, height] = child.bounds.map(px);
                    MoveWindow(child.hwnd, x, y, width, height, 1);
                }
            }
        }
        RECT {
            left: px(196),
            top: px(112),
            right: w - px(12),
            bottom: h,
        }
    }

    pub(super) fn update(&mut self, tool: Tool, undo: bool, redo: bool) {
        let prior = self.tool;
        self.tool = tool;
        if let Some(style) = PAINT.get() {
            PAINT.set(Some(Paint {
                active: 100 + tool as i32,
                ..style
            }));
        }
        // SAFETY: only our native controls on this GUI thread. Hidden groups
        // leave the dialog tab order. Button state changes request repaint.
        unsafe {
            EnableWindow(self.control(120), undo as i32);
            EnableWindow(self.control(121), redo as i32);
            for id in [prior, tool] {
                InvalidateRect(self.control(100 + id as i32), null(), 0);
            }
            for child in &self.controls {
                let show = match child.group {
                    0 => true,
                    COLOR | ALPHA => matches!(
                        tool,
                        Tool::Pen
                            | Tool::Line
                            | Tool::Arrow
                            | Tool::Rectangle
                            | Tool::Ellipse
                            | Tool::Text
                    ),
                    WIDTH => matches!(
                        tool,
                        Tool::Pen
                            | Tool::Line
                            | Tool::Arrow
                            | Tool::Rectangle
                            | Tool::Ellipse
                            | Tool::Erase
                    ),
                    FILL => matches!(tool, Tool::Rectangle | Tool::Ellipse),
                    SIZE | TEXT => tool == Tool::Text,
                    INK | TIP | DENSITY => tool == Tool::Highlight,
                    123 | NEW_W | NEW_H => tool == Tool::Resize,
                    160 => tool == Tool::Crop,
                    161 => tool == Tool::Pan,
                    162 => tool == Tool::Erase,
                    _ => false,
                };
                ShowWindow(child.hwnd, if show { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }

    fn value(&self, id: i32) -> Result<String, ()> {
        let mut buf = [0u16; 257];
        // SAFETY: writable buffer includes room for the terminator.
        let n = unsafe { GetWindowTextW(self.control(id), buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16(&buf[..n as usize]).map_err(|_| ())
    }

    pub(super) fn options(&self) -> Result<Options, ()> {
        let number = |id, min, max| {
            self.value(id)?
                .parse::<u32>()
                .ok()
                .filter(|v| (min..=max).contains(v))
                .ok_or(())
        };
        let mut options = Options {
            color: 0,
            width: 1,
            opacity: 255,
            fill: false,
            size: 28,
            text: String::new(),
            resize: None,
        };
        let high = self.tool == Tool::Highlight;
        match self.tool {
            Tool::Resize => {
                options.resize = Some((number(NEW_W, 1, 16384)?, number(NEW_H, 1, 16384)?));
                return Ok(options);
            }
            Tool::Crop | Tool::Pan => return Ok(options),
            Tool::Erase => {
                options.width = number(WIDTH, 1, 64)?;
                return Ok(options);
            }
            Tool::Text => {
                options.size = number(SIZE, 8, 128)?;
                options.text = self.value(TEXT)?;
                if options.text.trim().is_empty() {
                    return Err(());
                }
            }
            _ => options.width = number(if high { TIP } else { WIDTH }, 1, 64)?,
        }
        let color = self.value(if high { INK } else { COLOR })?;
        let hex = color.strip_prefix('#').unwrap_or(&color);
        if hex.len() != 6 || !hex.bytes().all(|v| v.is_ascii_hexdigit()) {
            return Err(());
        }
        options.color = u32::from_str_radix(hex, 16).map_err(|_| ())?;
        let percent = number(if high { DENSITY } else { ALPHA }, 1, 100)?;
        options.opacity = ((percent * 255 + 50) / 100) as u8;
        // SAFETY: reading our own checkbox state uses no pointers.
        options.fill = matches!(self.tool, Tool::Rectangle | Tool::Ellipse)
            && unsafe { SendMessageW(self.control(FILL), BM_GETCHECK, 0, 0) } == 1;
        Ok(options)
    }
}

impl Drop for Toolbar {
    fn drop(&mut self) {
        PAINT.set(None);
        // SAFETY: release font references first when the parent is still
        // alive. DestroyWindow on the parent otherwise already released them.
        unsafe {
            if !self.font.is_null() {
                if IsWindow(self.hwnd) != 0 {
                    for child in &self.controls {
                        SendMessageW(child.hwnd, WM_SETFONT, 0, 0);
                    }
                }
                DeleteObject(self.font);
            }
        }
    }
}
