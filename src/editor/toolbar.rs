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
        Foundation::{FreeLibrary, HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::{
            GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
        },
        UI::{
            Controls::{
                DRAWITEMSTRUCT, EM_SETLIMITTEXT, EM_SETMARGINS, ODS_DISABLED, ODS_FOCUS,
                ODS_SELECTED, TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW,
                TTS_NOANIMATE, TTS_NOFADE, TTS_NOPREFIX, TTTOOLINFOW,
            },
            Input::KeyboardAndMouse::{EnableWindow, GetFocus},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, s, w},
};

const SWATCHES: [u32; 7] = [
    0xeb4747, 0xf19834, 0xffe036, 0x24af79, 0x3577ec, 0x15191c, 0xffffff,
];

fn swatch(id: i32) -> Option<u32> {
    SWATCHES
        .get((id - 170) as usize)
        .map(|c| c.swap_bytes() >> 8)
}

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
    filled: bool,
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
            && matches!(GetDlgCtrlID(child),100..=116|120..=133|143|170..=180)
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

// Original 16-unit line glyphs, with localized native command names and tips.
fn glyph(dc: HDC, id: i32, dpi: u32, center: i32, mid: i32) {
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
        111 => &[
            &[
                (8, 0),
                (2, 9),
                (2, 12),
                (5, 15),
                (10, 15),
                (14, 12),
                (14, 9),
                (8, 0),
            ],
            &[(5, 10), (5, 11), (7, 13)],
        ],
        112 => &[
            &[(1, 1), (15, 1), (15, 15), (1, 15), (1, 1)],
            &[(1, 8), (15, 8)],
            &[(8, 1), (8, 15)],
            &[(3, 4), (5, 4)],
            &[(11, 12), (13, 12)],
        ],
        113 => &[
            &[
                (4, 1),
                (12, 1),
                (15, 4),
                (15, 12),
                (12, 15),
                (4, 15),
                (1, 12),
                (1, 4),
                (4, 1),
            ],
            &[(6, 7), (8, 5), (8, 11)],
            &[(6, 11), (10, 11)],
        ],
        114 => &[
            &[(1, 15), (2, 11), (12, 1), (15, 4), (5, 14), (1, 15)],
            &[(7, 3), (13, 9)],
        ],
        115 => &[
            &[(0, 5), (16, 5), (16, 11), (0, 11), (0, 5)],
            &[(2, 7), (14, 7)],
            &[(2, 9), (14, 9)],
            &[(1, 1), (9, 1)],
            &[(1, 15), (12, 15)],
        ],
        116 => &[
            &[(1, 8), (15, 8)],
            &[(5, 4), (1, 8), (5, 12)],
            &[(11, 4), (15, 8), (11, 12)],
        ],
        120 => &[
            &[(6, 1), (1, 6), (6, 11)],
            &[(1, 6), (10, 6), (14, 8), (15, 14)],
        ],
        121 => &[
            &[(10, 1), (15, 6), (10, 11)],
            &[(15, 6), (6, 6), (2, 8), (1, 14)],
        ],
        122 => &[
            &[(2, 12), (1, 7), (4, 2), (9, 1), (14, 5), (14, 6)],
            &[(14, 1), (14, 6), (9, 6)],
            &[(7, 9), (13, 9), (13, 15), (7, 15), (7, 9)],
        ],
        _ => return,
    };
    // SAFETY: borrowed owner-draw DC. Every path has at least two
    // vertices, and all coordinates are bounded design units.
    unsafe {
        for path in paths {
            for (i, &(x, y)) in path.iter().enumerate() {
                let x = mid + scaled(x, dpi) - scaled(8, dpi);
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
        let active = id == self.active || (id == FILL && self.filled);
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
            let primary = (active || id == 129) && !disabled;
            let scale = |v| scaled(v, self.dpi);
            let custom = swatch(id);
            let hover = if p.background == p.surface {
                p.surface
            } else {
                // Bias each COLORREF channel slightly toward the user's accent.
                let mut mix = 0u32;
                for shift in [0, 8, 16] {
                    let channel = |c: u32| (c >> shift) & 255u32;
                    mix |= ((7 * channel(p.surface) + channel(p.accent)) / 8) << shift;
                }
                mix
            };
            let fill = custom.unwrap_or(if primary {
                p.accent
            } else if pressed || disabled {
                p.background
            } else if hot {
                hover
            } else {
                p.surface
            });
            let ink = if primary || custom.is_some() {
                if 299 * (fill & 255) + 587 * ((fill >> 8) & 255) + 114 * ((fill >> 16) & 255)
                    > 118000
                {
                    0
                } else {
                    0xffffff
                }
            } else {
                ink
            };
            let edge = if pressed {
                ink
            } else if hot || id == 128 {
                p.accent
            } else if custom.is_some() || p.background == p.surface {
                p.muted
            } else {
                fill
            };
            SetDCBrushColor(dc, p.background);
            FillRect(dc, &area, brush);
            SelectObject(dc, brush);
            SelectObject(dc, GetStockObject(DC_PEN));
            SetDCBrushColor(dc, fill);
            SetDCPenColor(dc, edge);
            let radius = if custom.is_some() {
                area.bottom
            } else {
                scale(11)
            };
            RoundRect(dc, 0, 0, area.right, area.bottom, radius, radius);
            if active {
                SetDCBrushColor(dc, ink);
                let mut line = area;
                line.top = area.bottom - scale(5);
                line.bottom -= scale(3);
                line.left = area.right / 3;
                line.right = area.right - line.left;
                FillRect(dc, &line, brush);
            }
            let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0);
            if font != 0 {
                SelectObject(dc, font as HFONT);
            }
            SetTextColor(dc, ink);
            SetBkMode(dc, TRANSPARENT as i32);
            let mut label = [0u16; 96];
            let len = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
            if pressed {
                OffsetRect(&mut area, 0, scale(1));
            }
            if matches!(id,100..=116|120..=122) {
                let pen = CreatePen(PS_SOLID, scale(2), ink);
                SetDCPenColor(dc, ink);
                if !pen.is_null() {
                    SelectObject(dc, pen);
                }
                glyph(
                    dc,
                    id,
                    self.dpi,
                    (area.top + area.bottom) / 2,
                    area.right / 2,
                );
                if !pen.is_null() {
                    SelectObject(dc, GetStockObject(DC_PEN));
                    DeleteObject(pen);
                }
            } else if id == 130 {
                DrawTextW(
                    dc,
                    w!("OCR"),
                    3,
                    &mut area,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            } else if (177..=180).contains(&id) {
                DrawTextW(
                    dc,
                    if id % 2 == 1 { w!("−") } else { w!("+") },
                    1,
                    &mut area,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            } else if custom.is_none() {
                DrawTextW(
                    dc,
                    label.as_ptr(),
                    len,
                    &mut area,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
            }
            if item.itemState & ODS_FOCUS != 0 || (hot && primary) {
                let mut focus = item.rcItem;
                InflateRect(&mut focus, -scale(2), -scale(2));
                SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
                SetDCPenColor(dc, ink);
                for _ in 0..if hot && item.itemState & ODS_FOCUS == 0 {
                    1
                } else {
                    2
                } {
                    RoundRect(
                        dc,
                        focus.left,
                        focus.top,
                        focus.right,
                        focus.bottom,
                        radius,
                        radius,
                    );
                    InflateRect(&mut focus, -1, -1);
                }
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
            WM_DRAWITEM if lp != 0 && matches!(wp,100..=116|120..=133|143|170..=180) => {
                style.draw(*(lp as *const DRAWITEMSTRUCT));
                Some(1)
            }
            WM_COMMAND if matches!((wp >> 16) as u32, EN_SETFOCUS | EN_KILLFOCUS) => {
                if lp != 0 && GetParent(lp as HWND) == hwnd {
                    InvalidateRect(lp as HWND, null(), 0);
                }
                None
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let dc = wp as HDC;
                let focused = msg == WM_CTLCOLOREDIT && GetFocus() == lp as HWND;
                let bg = if focused {
                    style.colors.text
                } else if msg == WM_CTLCOLOREDIT {
                    style.colors.surface
                } else {
                    style.colors.background
                };
                SetDCBrushColor(dc, bg);
                SetBkColor(dc, bg);
                SetTextColor(
                    dc,
                    if focused {
                        style.colors.background
                    } else {
                        style.colors.text
                    },
                );
                Some(GetStockObject(DC_BRUSH) as LRESULT)
            }
            _ => None,
        }
    }
}

// Load common controls only on demand. All labels outlive the tooltip and
// are independent of document data, even while a modal window is running.
struct Tips {
    library: HMODULE,
    window: HWND,
    labels: Vec<Vec<u16>>,
}

impl Tips {
    fn new(owner: HWND) -> Self {
        // SAFETY: resolve only the System32 library and its parameterless
        // InitCommonControls entry point. Keep the module live until Drop.
        unsafe {
            let library =
                LoadLibraryExW(w!("comctl32.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            let mut window = null_mut();
            if !library.is_null()
                && let Some(proc) = GetProcAddress(library, s!("InitCommonControls"))
            {
                let init: unsafe extern "system" fn() = std::mem::transmute(proc);
                init();
                window = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    TOOLTIPS_CLASSW,
                    null(),
                    WS_POPUP | TTS_NOPREFIX | TTS_NOANIMATE | TTS_NOFADE,
                    0,
                    0,
                    0,
                    0,
                    owner,
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
            }
            Self {
                library,
                window,
                labels: Vec::new(),
            }
        }
    }

    fn register(&mut self, owner: HWND, target: HWND, label: &str) {
        if self.window.is_null() {
            return;
        }
        let mut words = wide(label);
        let info = TTTOOLINFOW {
            cbSize: std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: owner,
            uId: target as usize,
            lpszText: words.as_mut_ptr(),
            ..Default::default()
        };
        // SAFETY: all windows belong to the editor thread. The tooltip copies
        // the descriptor synchronously. Moving the Vec preserves its buffer.
        unsafe {
            SendMessageW(
                self.window,
                TTM_ADDTOOLW,
                0,
                std::ptr::from_ref(&info) as isize,
            );
        }
        self.labels.push(words);
    }
}

impl Drop for Tips {
    fn drop(&mut self) {
        // SAFETY: destroy the owned tooltip and remove button subclasses
        // before unloading common controls and dropping the label buffers.
        unsafe {
            if !self.window.is_null() {
                DestroyWindow(self.window);
            }
            if !self.library.is_null() {
                FreeLibrary(self.library);
            }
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
    tips: Tips,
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
        if style & BS_OWNERDRAW as u32 == BS_OWNERDRAW as u32 {
            let key = match id {
                120 => "Ctrl+Z",
                121 => "Ctrl+Y",
                122 => "Ctrl+R",
                124 => "Ctrl+0",
                125 => "Ctrl+1",
                126 => "Ctrl+−",
                127 => "Ctrl++",
                128 => "Ctrl+C",
                129 => "Ctrl+S",
                _ => "",
            };
            if id == FILL {
                self.tips.register(
                    self.hwnd,
                    h,
                    tr(("Toggle shape fill", "Переключить заливку фигуры")),
                );
            } else if key.is_empty() {
                self.tips.register(self.hwnd, h, name);
            } else {
                self.tips
                    .register(self.hwnd, h, &format!("{name}    {key}"));
            }
        }
        self.controls.push(Control {
            hwnd: h,
            group,
            bounds,
        });
        Ok(h)
    }

    fn field(&mut self, id: i32, label: &str, value: &str, x: i32, w: i32) -> Result<(), ()> {
        self.child(
            w!("STATIC"),
            0,
            label,
            0,
            [
                x,
                54,
                if matches!(id, WIDTH | TIP | SIZE | ALPHA | DENSITY) {
                    120
                } else {
                    w
                },
                21,
            ],
            id,
        )?;
        let style = if matches!(id, COLOR | INK | TEXT) {
            0
        } else {
            ES_NUMBER as u32
        };
        let edit = self.child(
            w!("EDIT"),
            id,
            value,
            WS_TABSTOP | ES_AUTOHSCROLL as u32 | style,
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
            filled: false,
            hot: null_mut(),
        }));
        let mut bar = Self {
            hwnd,
            controls: Vec::new(),
            tips: Tips::new(hwnd),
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
            ("Blur", "Размытие"),
            ("Pixelate", "Пикселизация"),
            ("Step number", "Номер шага"),
            ("Sample color", "Пипетка"),
            ("Redact to PNG", "Скрыть в PNG"),
            ("Double arrow", "Двойная стрелка"),
        ];
        for (y, caption, ids) in [
            (12, ("Draw", "Рисование"), [100, 101, 102, 107, 113, 114]),
            (134, ("Shapes", "Фигуры"), [103, 104, 116, 105, 106, 109]),
            (
                256,
                ("Image", "Изображение"),
                [108, 110, 111, 112, 115, 130],
            ),
        ] {
            bar.child(w!("STATIC"), 0, tr(caption), 0, [12, y, 170, 20], 0)?;
            for (i, id) in ids.into_iter().enumerate() {
                let n = i as i32;
                let label = if id == 130 {
                    tr(("Recognize text", "Распознать текст"))
                } else {
                    tr(names[(id - 100) as usize])
                };
                bar.child(
                    w!("BUTTON"),
                    id,
                    label,
                    button,
                    [12 + n % 3 * 58, y + 23 + n / 3 * 44, 53, 39],
                    0,
                )?;
            }
        }
        bar.child(w!("STATIC"), 190, tr(names[0]), 0, [12, 379, 170, 23], 0)?;
        bar.child(
            w!("BUTTON"),
            133,
            tr(("Choose color…", "Выбрать цвет…")),
            button,
            [12, 409, 169, 32],
            0,
        )?;
        for (i, swatch) in SWATCHES.iter().enumerate() {
            let i = i as i32;
            bar.child(
                w!("BUTTON"),
                170 + i,
                &format!("#{swatch:06X}"),
                button,
                [12 + i * 25, 451, 20, 20],
                0,
            )?;
        }
        bar.child(
            w!("STATIC"),
            0,
            tr(("F6   Canvas", "F6   Холст")),
            0,
            [12, 498, 170, 24],
            0,
        )?;
        let row = [
            (120, ("Undo", "Отменить"), 36),
            (121, ("Redo", "Повторить"), 36),
            (122, ("Rotate 90°", "Поворот 90°"), 36),
            (124, ("Fit", "Вписать"), 70),
            (125, ("100%", "100%"), 48),
            (126, ("−", "−"), 32),
            (127, ("+", "+"), 32),
            (131, ("JPEG", "JPEG"), 54),
            (132, ("WebP", "WebP"), 59),
            (128, ("Copy", "Копия"), 74),
            (129, ("Save PNG", "Сохранить PNG"), 124),
        ];
        let mut x = 196;
        for (id, label, width) in row {
            bar.child(w!("BUTTON"), id, tr(label), button, [x, 12, width, 34], 0)?;
            x += width
                + if matches!(id, 121 | 122 | 127 | 132) {
                    10
                } else {
                    4
                };
        }
        let color = tr(("Color · hex", "Цвет · hex"));
        let width = tr(("Width · px", "Толщина · px"));
        let opacity = tr(("Opacity %", "Непрозр. %"));
        bar.field(COLOR, color, "#EB4747", 196, 100)?;
        bar.field(WIDTH, width, "4", 312, 60)?;
        bar.field(ALPHA, opacity, "100", 444, 60)?;
        bar.child(
            w!("BUTTON"),
            FILL,
            tr(("Outline", "Контур")),
            button,
            [580, 74, 148, 28],
            FILL,
        )?;
        bar.field(INK, color, "#FFE036", 196, 100)?;
        bar.field(TIP, width, "20", 312, 60)?;
        bar.field(DENSITY, opacity, "40", 444, 60)?;
        bar.field(SIZE, tr(("Size · px", "Кегль · px")), "28", 312, 60)?;
        for (id, x, group, label) in [
            (177, 376, 177, ("Decrease size", "Уменьшить размер")),
            (178, 406, 177, ("Increase size", "Увеличить размер")),
            (
                179,
                508,
                179,
                ("Decrease opacity", "Уменьшить непрозрачность"),
            ),
            (
                180,
                538,
                179,
                ("Increase opacity", "Увеличить непрозрачность"),
            ),
        ] {
            bar.child(w!("BUTTON"), id, tr(label), button, [x, 74, 26, 28], group)?;
        }
        bar.field(
            TEXT,
            tr((
                "Text · click image to place",
                "Текст · щёлкните на изображении",
            )),
            "",
            580,
            301,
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
            (
                163,
                (
                    "Drag over sensitive pixels, then confirm a separate blacked-out PNG.",
                    "Обведите секретные данные и подтвердите сохранение отдельного PNG с заливкой.",
                ),
            ),
            (
                164,
                (
                    "Click a pixel to pick its color.",
                    "Щёлкните по пикселю для выбора цвета.",
                ),
            ),
            (165, ("Cosmetic effect only", "Только визуальный эффект")),
        ] {
            let x = if id == 162 {
                450
            } else if id == 165 {
                580
            } else {
                196
            };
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
                    if matches!(GetDlgCtrlID(child.hwnd),140..=142|144|148..=153) {
                        let pad = px(5) as isize;
                        SendMessageW(child.hwnd, EM_SETMARGINS, 3, pad | (pad << 16));
                    }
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
            if prior != tool {
                let mut title = [0u16; 80];
                GetWindowTextW(
                    self.control(100 + tool as i32),
                    title.as_mut_ptr(),
                    title.len() as i32,
                );
                SetWindowTextW(self.control(190), title.as_ptr());
            }
            EnableWindow(self.control(120), undo as i32);
            EnableWindow(self.control(121), redo as i32);
            for id in [prior, tool] {
                InvalidateRect(self.control(100 + id as i32), null(), 0);
            }
            for child in &self.controls {
                let show = match child.group {
                    0 => true,
                    ALPHA | 179
                        if matches!(tool, Tool::Blur | Tool::Pixelate | Tool::Highlight) =>
                    {
                        child.group != ALPHA || tool != Tool::Highlight
                    }
                    177 if matches!(tool, Tool::Highlight | Tool::Text) => true,
                    COLOR | ALPHA | 179 => matches!(
                        tool,
                        Tool::Pen
                            | Tool::Line
                            | Tool::Arrow
                            | Tool::DoubleArrow
                            | Tool::Step
                            | Tool::Rectangle
                            | Tool::Ellipse
                            | Tool::Text
                    ),
                    WIDTH | 177 => matches!(
                        tool,
                        Tool::Pen
                            | Tool::Line
                            | Tool::Arrow
                            | Tool::DoubleArrow
                            | Tool::Step
                            | Tool::Rectangle
                            | Tool::Ellipse
                            | Tool::Blur
                            | Tool::Pixelate
                            | Tool::Erase
                    ),
                    FILL => matches!(tool, Tool::Rectangle | Tool::Ellipse),
                    SIZE | TEXT => tool == Tool::Text,
                    INK | TIP | DENSITY => tool == Tool::Highlight,
                    123 | NEW_W | NEW_H => tool == Tool::Resize,
                    160 => tool == Tool::Crop,
                    161 => tool == Tool::Pan,
                    162 => tool == Tool::Erase,
                    163 => tool == Tool::Redact,
                    164 => tool == Tool::Sample,
                    165 => matches!(tool, Tool::Blur | Tool::Pixelate),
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

    fn write(&self, id: i32, text: &str) {
        // SAFETY: text copied synchronously into a child of this toolbar.
        unsafe {
            SetWindowTextW(self.control(id), wide(text).as_ptr());
        }
    }

    fn color_field(&self) -> i32 {
        if self.tool == Tool::Highlight {
            INK
        } else {
            COLOR
        }
    }

    pub(super) fn set_color(&self, rgb: u32) {
        self.write(self.color_field(), &format!("#{:06X}", rgb & 0xffffff));
    }
    pub(super) fn color(&self) -> u32 {
        self.value(self.color_field())
            .ok()
            .and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok())
            .unwrap_or_default()
            & 0xffffff
    }
    pub(super) fn command(&self, id: i32) -> bool {
        match id {
            170..=176 => self.set_color(SWATCHES[(id - 170) as usize]),
            177..=180 => {
                let high = self.tool == Tool::Highlight;
                let (field, min, max, step) = if id >= 179 {
                    (if high { DENSITY } else { ALPHA }, 1, 100, 5)
                } else if self.tool == Tool::Text {
                    (SIZE, 8, 128, 1)
                } else {
                    (
                        if high { TIP } else { WIDTH },
                        if self.tool == Tool::Pixelate { 2 } else { 1 },
                        64,
                        1,
                    )
                };
                let delta = if id % 2 == 1 { -step } else { step };
                let old = self
                    .value(field)
                    .ok()
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(min);
                self.write(
                    field,
                    &old.saturating_add(delta).clamp(min, max).to_string(),
                );
            }
            FILL => {
                if let Some(mut style) = PAINT.get() {
                    style.filled = !style.filled;
                    PAINT.set(Some(style));
                    self.write(
                        FILL,
                        if style.filled {
                            tr(("Filled", "Заливка"))
                        } else {
                            tr(("Outline", "Контур"))
                        },
                    );
                }
            }
            _ => return false,
        }
        true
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
            Tool::Crop | Tool::Pan | Tool::Redact | Tool::Sample => return Ok(options),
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
        if !matches!(self.tool, Tool::Blur | Tool::Pixelate) {
            let color = self.value(if high { INK } else { COLOR })?;
            let hex = color.strip_prefix('#').unwrap_or(&color);
            if hex.len() != 6 || !hex.bytes().all(|v| v.is_ascii_hexdigit()) {
                return Err(());
            }
            options.color = u32::from_str_radix(hex, 16).map_err(|_| ())?;
        }
        let percent = number(if high { DENSITY } else { ALPHA }, 1, 100)?;
        options.opacity = ((percent * 255 + 50) / 100) as u8;
        options.fill = matches!(self.tool, Tool::Rectangle | Tool::Ellipse)
            && PAINT.get().is_some_and(|p| p.filled);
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
