//! Editor-only native controls. The parent owns the HWND tree. Its callback
//! reads only a copied paint snapshot, never a borrow of the document.
use super::{Options, Tool};
use kirizen::{locale::tr, smooth, theme::Palette};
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
                CDDS_PREPAINT, CDRF_SKIPDEFAULT, DRAWITEMSTRUCT, EM_SETLIMITTEXT, EM_SETMARGINS,
                NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED,
                TBM_GETTHUMBRECT, TBM_SETPOS, TBM_SETRANGE, TBS_NOTICKS, TOOLTIPS_CLASSW,
                TRACKBAR_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_SETMAXTIPWIDTH,
                TTS_NOANIMATE, TTS_NOFADE, TTS_NOPREFIX, TTTOOLINFOW,
            },
            Input::KeyboardAndMouse::{EnableWindow, GetCapture, GetFocus, IsWindowEnabled},
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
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
const HELP: i32 = 191;
const PICKER: i32 = 133;
const SLIDER_OFFSET: i32 = 100;
const NUMERIC: [i32; 5] = [WIDTH, TIP, SIZE, ALPHA, DENSITY];

pub(super) fn canvas_area(width: i32, height: i32, dpi: u32) -> RECT {
    RECT {
        left: scaled(196, dpi),
        top: scaled(58, dpi),
        right: width - scaled(12, dpi),
        bottom: height,
    }
}

fn color_tool(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::Pen
            | Tool::Line
            | Tool::Arrow
            | Tool::DoubleArrow
            | Tool::Step
            | Tool::Rectangle
            | Tool::Ellipse
            | Tool::Text
            | Tool::Highlight
    )
}

fn property(tool: Tool, group: i32) -> bool {
    match group {
        ..=0 | 190 | HELP => true,
        PICKER => color_tool(tool),
        COLOR => color_tool(tool) && tool != Tool::Highlight,
        ALPHA => property(tool, COLOR) || matches!(tool, Tool::Blur | Tool::Pixelate),
        WIDTH => matches!(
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
    }
}

// Grid groups use local row coordinates. Contextual controls use positions
// relative to the selected tool's heading. Keep numeric captions separate
// from the rounded input border at every size and reflow tools without ink.
fn sidebar(group: i32, bounds: [i32; 4], height: i32, tool: Tool) -> Option<[i32; 4]> {
    if !property(tool, group) {
        return None;
    }
    let [mut x, mut y, mut w, mut h] = bounds;
    let compact = height < 550;
    let pitch = if compact {
        ((height - 282) / 3).clamp(56, 70)
    } else {
        ((height - 286) / 3).clamp(87, 122)
    };
    let start = if pitch >= 100 { 12 } else { 6 };
    let top = start + pitch * 3;
    if group < 0 {
        if y != 0 {
            let index = y - 1;
            if compact {
                x = 12 + index * 29;
                w = 26;
                h = pitch - 31;
                y = 23;
            } else {
                x = 12 + index % 3 * 58;
                h = ((pitch - 35) / 2).min(39);
                y = 23 + index / 3 * (h + 4);
            }
        }
        y += start + (-group - 1) * pitch;
    } else if group == HELP {
        let used = match tool {
            Tool::Text => 266,
            Tool::Ellipse | Tool::Rectangle => 242,
            Tool::Pen
            | Tool::Line
            | Tool::Arrow
            | Tool::DoubleArrow
            | Tool::Step
            | Tool::Highlight => 205,
            _ => 192,
        };
        y = top + used + 14;
        if y + h + 4 > height {
            return None;
        }
    } else if group > 0 {
        if !color_tool(tool) && matches!(group, WIDTH | ALPHA) {
            y -= 66;
        }
        y += top;
    }
    Some([x, y, w, h])
}

fn read_color(owner: HWND, active: i32) -> Option<u32> {
    let mut buf = [0; 9];
    // SAFETY: the editor owns these two bounded edit controls.
    let len = unsafe {
        GetDlgItemTextW(
            owner,
            if active == 101 { INK } else { COLOR },
            buf.as_mut_ptr(),
            buf.len() as i32,
        )
    };
    let value = String::from_utf16(&buf[..len as usize]).ok()?;
    let hex = value.strip_prefix('#').unwrap_or(&value);
    if hex.len() != 6 || !hex.bytes().all(|v| v.is_ascii_hexdigit()) {
        return None;
    }
    Some(kirizen::theme::native(u32::from_str_radix(hex, 16).ok()?))
}

// TBM_GETPOS is WM_USER + 0. Keep native slider keyboard and pointer
// behavior, including capture cancellation and accessibility.
fn slider_update(hwnd: HWND, id: i32) {
    // SAFETY: called only for numeric editor children. The bounded edit
    // is the authority for typed input. TBM_SETPOS sends no WM_HSCROLL.
    unsafe {
        let track = GetDlgItem(hwnd, id + SLIDER_OFFSET);
        if !track.is_null() {
            let mut ok = 0;
            let value = GetDlgItemInt(hwnd, id, &mut ok, 0);
            if ok != 0 && value as isize != SendMessageW(track, WM_USER, 0, 0) {
                SendMessageW(track, TBM_SETPOS, 1, value as isize);
            }
        }
    }
}

unsafe extern "system" fn slider_proc(
    track: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    token: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: installed only on our same-thread trackbars. No Rust pointers
    // are stored. Forward input and painting to the native control exactly once.
    unsafe {
        match msg {
            WM_PAINT | WM_CAPTURECHANGED | WM_LBUTTONDOWN | WM_ENABLE | WM_SETFOCUS
            | WM_KILLFOCUS => {
                // The native invalid region covers the narrow system thumb.
                // Our wider ring and variable filled rail also change outside
                // that clip. Enlarge it *before* comctl32 calls BeginPaint,
                // retaining its buffered paint and CDRF_SKIPDEFAULT handling.
                InvalidateRect(track, null(), 0);
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(track, Some(slider_proc), token);
            }
            _ => {}
        }
        DefSubclassProc(track, msg, wp, lp)
    }
}

fn draw_slider(item: &NMCUSTOMDRAW, style: Paint) {
    let p = style.colors;
    let px = |n| scaled(n, style.dpi);
    let track = item.hdr.hwndFrom;
    let dc = item.hdc;
    // SAFETY: native trackbar lends this drawing context synchronously.
    // Use its real thumb center so input hit testing and paint stay aligned.
    unsafe {
        let mut r = RECT::default();
        let mut thumb = RECT::default();
        GetClientRect(track, &mut r);
        SendMessageW(
            track,
            TBM_GETTHUMBRECT,
            0,
            std::ptr::from_mut(&mut thumb) as isize,
        );
        let x = ((thumb.left + thumb.right) / 2)
            .max(px(9))
            .min(r.right - px(9));
        let y = r.bottom / 2;
        let prior = SetDCBrushColor(dc, p.background);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
        SetDCBrushColor(dc, prior);
        let rail = RECT {
            left: px(4),
            top: y - px(2),
            right: r.right - px(4),
            bottom: y + px(2),
        };
        let enabled = IsWindowEnabled(track) != 0;
        let focus = enabled && GetFocus() == track;
        let pressed = enabled && GetCapture() == track;
        let fill = if enabled { p.accent } else { p.muted };
        smooth::round(dc, rail, px(2), p.muted, 0, 0);
        smooth::round(dc, RECT { right: x, ..rail }, px(2), fill, 0, 0);
        let radius = px(if pressed {
            7
        } else if focus || (enabled && track == style.hot) {
            9
        } else {
            8
        });
        smooth::round(
            dc,
            RECT {
                left: x - radius,
                top: y - radius,
                right: x + radius,
                bottom: y + radius,
            },
            radius,
            fill,
            if focus { p.text } else { p.surface },
            px(2),
        );
    }
}

const OUTPUTS: [i32; 4] = [131, 132, 128, 129];
const WIDE_OUTPUT: i32 = 140;

fn output_positions(client_width: i32, dpi: u32) -> [(i32, i32, i32); 4] {
    // Keep a gap after zoom controls at the 860-unit minimum. Only the
    // drawing changes at compact widths, never the accessible names.
    let px = |v| scaled(v, dpi);
    let width = if client_width >= px(542 + WIDE_OUTPUT * 4 + 18 + 12) {
        WIDE_OUTPUT
    } else if client_width < px(900) {
        75
    } else {
        82
    };
    let mut x = 12 + width * 4 + 18;
    OUTPUTS.map(|id| {
        let left = client_width - px(x);
        x -= width + if id == 132 { 10 } else { 4 };
        (id, left, px(width))
    })
}

fn shortcut(id: i32) -> &'static str {
    match id {
        120 => "Ctrl+Z",
        121 => "Ctrl+Y",
        122 => "Ctrl+R",
        124 => "Ctrl+0",
        125 => "Ctrl+1",
        126 => "Ctrl+−",
        127 => "Ctrl++",
        128 => "Ctrl+C",
        129 => "Ctrl+S",
        130 => "Ctrl+T",
        _ => "",
    }
}

fn help(id: i32) -> &'static str {
    tr(match id {
        100 => ("Drag to draw freehand.", "Ведите перо по холсту."),
        101 => ("Drag to highlight.", "Выделите фрагмент маркером."),
        102 => ("Restore original pixels.", "Верните исходные пиксели."),
        103 | 104 | 116 => ("Drag from start to end.", "Проведите от начала к концу."),
        105 | 106 => ("Drag between corners.", "Потяните от угла к углу."),
        107 => (
            "Type, then click to place.",
            "Введите текст и укажите место.",
        ),
        108 => ("Drag to keep an area.", "Выделите нужную область."),
        109 => (
            "Drag to pan. Scroll to zoom.",
            "Для масштаба крутите колесо.",
        ),
        110 => ("Changes image dimensions.", "Меняет размер изображения."),
        111 | 112 => (
            "For privacy use Redact to PNG.",
            "Для защиты данных — «Скрыть в PNG».",
        ),
        113 => ("Click to number each step.", "Щёлкните для нумерации."),
        114 => ("Click to inspect a pixel.", "Щёлкните по пикселю."),
        115 => (
            "Drag to mask a separate PNG.",
            "Закрасьте область в копии PNG.",
        ),
        123 => ("Resize the image.", "Изменить размер изображения."),
        124..=127 => ("Changes the view only.", "Меняет только вид на экране."),
        128 => ("Copy the edited image.", "Скопировать с правками."),
        129 => ("Save without quality loss.", "Сохранить без потерь."),
        130 => ("Read text locally.", "Распознать текст локально."),
        131 => ("Lossy copy on white.", "С потерями, на белом фоне."),
        132 => ("Lossless copy with alpha.", "Без потерь, с прозрачностью."),
        133 => ("Choose a drawing color.", "Выбрать цвет рисования."),
        COLOR | INK => ("Color in #RRGGBB format.", "Цвет в формате #RRGGBB."),
        WIDTH | TIP => ("Width in pixels, 1–64.", "Толщина от 1 до 64 пикселей."),
        ALPHA | DENSITY => ("Opacity, 1–100%.", "Непрозрачность от 1 до 100%."),
        FILL => ("Toggle shape fill.", "Переключить заливку фигуры."),
        SIZE => (
            "Text size in pixels, 8–128.",
            "Размер текста от 8 до 128 пикселей.",
        ),
        TEXT => (
            "Type text, then press F6 to place it with the keyboard.",
            "Введите текст, затем нажмите F6 для размещения с клавиатуры.",
        ),
        NEW_W | NEW_H => (
            "Image size in pixels, 1–16384.",
            "Размер от 1 до 16384 пикселей.",
        ),
        170..=176 => ("Set drawing color.", "Выбрать цвет рисования."),
        _ => return "",
    })
}

fn tip(id: i32, name: &str) -> String {
    let mut label = name.to_owned();
    let key = shortcut(id);
    if !key.is_empty() {
        label.push_str("   ");
        label.push_str(key);
    }
    let detail = help(id);
    if !detail.is_empty() {
        label.push_str("\r\n");
        label.push_str(detail);
    }
    label
}

fn canvas_help() -> &'static str {
    tr((
        "F6   Canvas\r\nArrows   Move\r\nEnter   Start / finish",
        "F6   Холст\r\nСтрелки   Сдвиг\r\nEnter   Начать / готово",
    ))
}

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
            && matches!(GetDlgCtrlID(child),100..=116|120..=133|143|170..=176|241|242|244|252|253)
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
fn glyph(dc: HDC, id: i32, dpi: u32, mid: i32, center: i32, ink: u32, fill: u32) {
    let width = scaled(2, dpi);
    if id == 106 {
        let radius = scaled(9, dpi);
        let bounds = RECT {
            left: mid - radius,
            top: center - radius,
            right: mid + radius,
            bottom: center + radius,
        };
        // SAFETY: the owner-draw button lends its pixel DC for this call.
        unsafe { smooth::round(dc, bounds, radius, fill, ink, width) };
        return;
    }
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
        130 => &[
            &[(0, 5), (0, 1), (4, 1)],
            &[(12, 1), (16, 1), (16, 5)],
            &[(0, 11), (0, 15), (4, 15)],
            &[(12, 15), (16, 15), (16, 11)],
            &[(4, 5), (12, 5)],
            &[(8, 5), (8, 11)],
        ],
        128 => &[
            &[(5, 5), (15, 5), (15, 15), (5, 15), (5, 5)],
            &[(1, 11), (1, 1), (11, 1)],
        ],
        129 | 131 | 132 => &[
            &[(8, 0), (8, 10)],
            &[(3, 5), (8, 10), (13, 5)],
            &[(1, 11), (1, 15), (15, 15), (15, 11)],
        ],
        _ => return,
    };
    let mut points = [(0, 0); 16];
    for path in paths {
        let Some(vertices) = points.get_mut(..path.len()) else {
            continue;
        };
        for (point, &(x, y)) in vertices.iter_mut().zip(*path) {
            *point = (
                mid + scaled(x, dpi) - scaled(8, dpi),
                center + scaled(y, dpi) - scaled(8, dpi),
            );
        }
        // SAFETY: the button lends its DC for this callback. The path is
        // local scratch and consumed synchronously on the same thread.
        unsafe { smooth::line(dc, vertices, ink, width) };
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
            let custom = if id == PICKER {
                read_color(self.owner, self.active)
            } else {
                swatch(id)
            };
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
                kirizen::theme::ink(fill)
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
            let radius = if swatch(id).is_some() {
                area.bottom
            } else {
                scale(7)
            };
            smooth::round(dc, area, radius, fill, edge, scale(1));
            let focused = item.itemState & ODS_FOCUS != 0;
            if focused || (hot && primary) {
                let mut focus = area;
                let inset = scale(2);
                InflateRect(&mut focus, -inset, -inset);
                let width = scale(if focused { 2 } else { 1 });
                smooth::round(dc, focus, radius - inset, fill, ink, width);
            }
            if active && area.right >= scale(38) {
                let marker = RECT {
                    left: scale(7),
                    right: scale(10),
                    top: area.bottom / 2 - scale(5),
                    bottom: area.bottom / 2 + scale(5),
                };
                smooth::round(dc, marker, scale(2), ink, 0, 0);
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
            if id == PICKER
                || matches!(id,100..=116|120..=122)
                || (id == 130 && area.right < scale(38))
            {
                glyph(
                    dc,
                    if id == PICKER { 114 } else { id },
                    self.dpi,
                    area.right / 2,
                    (area.top + area.bottom) / 2,
                    ink,
                    fill,
                );
            } else if OUTPUTS.contains(&id) && area.right < scale(WIDE_OUTPUT) {
                glyph(
                    dc,
                    id,
                    self.dpi,
                    scale(17),
                    (area.top + area.bottom) / 2,
                    ink,
                    fill,
                );
                let caption = match id {
                    128 => tr(("Copy", "Копия")),
                    129 => "PNG",
                    131 => "JPEG",
                    _ => "WebP",
                };
                area.left += scale(25);
                area.right -= scale(3);
                DrawTextW(
                    dc,
                    wide(caption).as_ptr(),
                    -1,
                    &mut area,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            } else if id == 130 {
                DrawTextW(
                    dc,
                    w!("OCR"),
                    3,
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
            RestoreDC(dc, saved);
        }
    }
}

/// # Safety
/// Caller owns the parent paint DC with WS_CLIPCHILDREN clipping active.
pub(super) unsafe fn fields(hwnd: HWND, dc: HDC) {
    let Some(style) = PAINT.get().filter(|s| s.owner == hwnd && s.dpi > 0) else {
        return;
    };
    let px = |v| scaled(v, style.dpi);
    let p = style.colors;
    // SAFETY: measure only our visible edits. Mapping both RECT points
    // produces parent-client coordinates. Leave caret and text to Windows.
    unsafe {
        for id in [
            COLOR, WIDTH, ALPHA, SIZE, TEXT, NEW_W, NEW_H, INK, TIP, DENSITY,
        ] {
            let child = GetDlgItem(hwnd, id);
            let mut r = RECT::default();
            if child.is_null() || IsWindowVisible(child) == 0 || GetWindowRect(child, &mut r) == 0 {
                continue;
            }
            MapWindowPoints(null_mut(), hwnd, std::ptr::from_mut(&mut r).cast(), 2);
            InflateRect(&mut r, px(6), px(5));
            let focus = GetFocus() == child;
            smooth::round(
                dc,
                r,
                px(7),
                p.surface,
                if focus { p.text } else { p.muted },
                px(if focus { 2 } else { 1 }),
            );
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
            WM_DRAWITEM if lp != 0 && matches!(wp,100..=116|120..=133|143|170..=176) => {
                style.draw(*(lp as *const DRAWITEMSTRUCT));
                Some(1)
            }
            WM_NOTIFY if lp != 0 && NUMERIC.contains(&(wp as u16 as i32 - SLIDER_OFFSET)) => {
                let header = &*(lp as *const NMHDR);
                if header.code == NM_CUSTOMDRAW && header.hwndFrom == GetDlgItem(hwnd, wp as i32) {
                    let item = &*(lp as *const NMCUSTOMDRAW);
                    if item.dwDrawStage == CDDS_PREPAINT && style.dpi != 0 {
                        draw_slider(item, style);
                        return Some(CDRF_SKIPDEFAULT as isize);
                    }
                }
                None
            }
            WM_HSCROLL if lp != 0 && GetParent(lp as HWND) == hwnd => {
                let track = lp as HWND;
                let id = GetDlgCtrlID(track).saturating_sub(SLIDER_OFFSET);
                if NUMERIC.contains(&id) && GetDlgItem(hwnd, id + SLIDER_OFFSET) == track {
                    let value = SendMessageW(track, WM_USER, 0, 0);
                    SetDlgItemInt(hwnd, id, value as u32, 0);
                    Some(0)
                } else {
                    None
                }
            }
            WM_COMMAND if (wp >> 16) as u32 == EN_CHANGE => {
                let id = wp as u16 as i32;
                if matches!(id, COLOR | INK) {
                    let swatch = GetDlgItem(hwnd, PICKER);
                    if !swatch.is_null() {
                        InvalidateRect(swatch, null(), 0);
                    }
                } else if NUMERIC.contains(&id) {
                    slider_update(hwnd, id);
                }
                Some(0)
            }
            WM_COMMAND if matches!((wp >> 16) as u32, EN_SETFOCUS | EN_KILLFOCUS) => {
                if lp != 0 && GetParent(lp as HWND) == hwnd {
                    InvalidateRect(lp as HWND, null(), 0);
                    InvalidateRect(hwnd, null(), 0);
                }
                None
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
    focus: HWND,
    height: i32,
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
            let label = if id == FILL {
                tr(("Shape fill", "Заливка фигуры"))
            } else {
                name
            };
            self.tips.register(self.hwnd, h, &tip(id, label));
        }
        self.controls.push(Control {
            hwnd: h,
            group,
            bounds,
        });
        Ok(h)
    }

    fn field(&mut self, id: i32, label: &str, value: &str, y: i32) -> Result<(), ()> {
        let (x, width) = match id {
            COLOR | INK => (80, 101),
            NEW_W | NEW_H => (108, 73),
            TEXT => (12, 169),
            _ => (129, 52),
        };
        if !label.is_empty() {
            let caption = if id == TEXT {
                [12, y - 26, 169, 21]
            } else {
                [12, y + 4, x - 20, 21]
            };
            self.child(w!("STATIC"), 0, label, 0, caption, id)?;
        }
        let style = if matches!(id, COLOR | INK | TEXT) {
            0
        } else {
            (ES_NUMBER | ES_CENTER) as u32
        };
        let edit = self.child(
            w!("EDIT"),
            id,
            value,
            WS_TABSTOP | ES_AUTOHSCROLL as u32 | style,
            [x + 6, y + 5, width - 12, 20],
            id,
        )?;
        self.tips.register(self.hwnd, edit, help(id));
        // SAFETY: live EDIT, UTF-16 limit is passed by value.
        unsafe {
            SendMessageW(edit, EM_SETLIMITTEXT, if id == TEXT { 256 } else { 7 }, 0);
        }
        if NUMERIC.contains(&id) {
            let track = self.child(
                TRACKBAR_CLASSW,
                id + SLIDER_OFFSET,
                label,
                WS_TABSTOP | TBS_NOTICKS,
                [12, y + 31, 169, 23],
                id,
            )?;
            let (min, max) = match id {
                SIZE => (8, 128),
                ALPHA | DENSITY => (1, 100),
                _ => (1, 64),
            };
            // SAFETY: same-thread native child, stateless subclass. The
            // live trackbar accepts a packed range by value.
            unsafe {
                if SetWindowSubclass(track, Some(slider_proc), 1, 0) == 0 {
                    return Err(());
                }
                SendMessageW(track, TBM_SETRANGE, 0, min | max << 16);
            }
            slider_update(self.hwnd, id);
            self.tips.register(self.hwnd, track, help(id));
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
            focus: null_mut(),
            height: 0,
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
            ("Pan", "Перемещение"),
            ("Resize", "Размер"),
            ("Blur", "Размытие"),
            ("Pixelate", "Пикселизация"),
            ("Step number", "Номер шага"),
            ("Sample color", "Пипетка"),
            ("Redact to PNG", "Скрыть в PNG"),
            ("Double arrow", "Двойная стрелка"),
        ];
        for (group, caption, ids) in [
            (-1, ("Draw", "Рисование"), [100, 101, 102, 107, 113, 114]),
            (-2, ("Shapes", "Фигуры"), [103, 104, 116, 105, 106, 109]),
            (-3, ("Image", "Изображение"), [108, 110, 111, 112, 115, 130]),
        ] {
            bar.child(w!("STATIC"), 0, tr(caption), 0, [12, 0, 170, 21], group)?;
            for (i, id) in ids.into_iter().enumerate() {
                let n = i as i32;
                let label = if id == 130 {
                    tr(("Recognize text", "Распознать текст"))
                } else {
                    tr(names[(id - 100) as usize])
                };
                bar.child(w!("BUTTON"), id, label, button, [12, 1 + n, 53, 39], group)?;
            }
        }
        bar.child(w!("STATIC"), 190, tr(names[0]), 0, [12, 0, 170, 22], 190)?;
        bar.child(
            w!("BUTTON"),
            133,
            tr(("Choose color…", "Выбрать цвет…")),
            button,
            [12, 28, 60, 30],
            PICKER,
        )?;
        for (i, swatch) in SWATCHES.iter().enumerate() {
            let i = i as i32;
            bar.child(
                w!("BUTTON"),
                170 + i,
                &format!("#{swatch:06X}"),
                button,
                [12 + i * 25, 66, 20, 20],
                PICKER,
            )?;
        }
        bar.child(
            w!("STATIC"),
            HELP,
            canvas_help(),
            0,
            [12, 0, 170, 100],
            HELP,
        )?;
        let row = [
            (120, ("Undo", "Отменить"), 36),
            (121, ("Redo", "Повторить"), 36),
            (122, ("Rotate 90°", "Поворот 90°"), 36),
            (124, ("Fit", "Вписать"), 70),
            (125, ("100%", "100%"), 48),
            (126, ("−", "−"), 32),
            (127, ("+", "+"), 32),
        ];
        let mut x = 196;
        for (id, label, width) in row {
            bar.child(w!("BUTTON"), id, tr(label), button, [x, 12, width, 34], 0)?;
            x += width + if matches!(id, 121 | 122 | 127) { 10 } else { 4 };
        }
        for (id, label) in OUTPUTS.into_iter().zip([
            ("Export JPEG…", "Экспорт JPEG…"),
            ("Export WebP…", "Экспорт WebP…"),
            ("Copy image", "Копировать"),
            ("Save PNG", "Сохранить PNG"),
        ]) {
            bar.child(w!("BUTTON"), id, tr(label), button, [0; 4], 0)?;
        }
        bar.field(COLOR, "", "#EB4747", 28)?;
        bar.field(INK, "", "#FFE036", 28)?;
        let width = tr(("Width, px", "Толщина, px"));
        let opacity = tr(("Opacity, %", "Непрозр., %"));
        bar.field(WIDTH, width, "4", 95)?;
        bar.field(TIP, width, "20", 95)?;
        bar.field(SIZE, tr(("Size, px", "Кегль, px")), "28", 95)?;
        bar.field(ALPHA, opacity, "100", 151)?;
        bar.field(DENSITY, opacity, "40", 151)?;
        bar.child(
            w!("BUTTON"),
            FILL,
            tr(("Outline", "Контур")),
            button,
            [12, 210, 169, 32],
            FILL,
        )?;
        bar.field(TEXT, tr(("Text", "Текст")), "", 236)?;
        bar.field(NEW_W, tr(("Width, px", "Ширина, px")), "", 30)?;
        bar.field(NEW_H, tr(("Height, px", "Высота, px")), "", 72)?;
        bar.child(
            w!("BUTTON"),
            123,
            tr(("Apply size", "Применить")),
            button,
            [12, 114, 169, 32],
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
            let y = match id {
                162 => 93,
                165 => 150,
                _ => 28,
            };
            bar.child(
                w!("STATIC"),
                0,
                tr(label),
                0,
                [12, y, 169, if id == 165 { 42 } else { 90 }],
                id,
            )?;
        }
        bar.update(Tool::Pen, false, false);
        Ok(bar)
    }

    fn control(&self, id: i32) -> HWND {
        // SAFETY: owned parent and constant child ID.
        unsafe { GetDlgItem(self.hwnd, id) }
    }

    pub(super) fn focused_button(&self, target: HWND) -> Option<i32> {
        // SAFETY: compare the focused control with our live editor and use
        // only button IDs. An edit field can contain private text.
        unsafe {
            if target.is_null()
                || GetFocus() != target
                || GetParent(target) != self.hwnd
                || IsWindowEnabled(target) == 0
            {
                return None;
            }
            let id = GetDlgCtrlID(target);
            matches!(id, 100..=116 | 120..=133 | FILL | 170..=176).then_some(id)
        }
    }

    pub(super) fn follow_focus(&mut self) {
        // SAFETY: focus is queried only within this GUI thread.
        let next = unsafe { GetFocus() };
        if self.focus == next {
            return;
        }
        self.focus = next;
        if let Some(id) = self.focused_button(next)
            && let Ok(label) = self.value(id)
        {
            let name = match id {
                130 => "OCR",
                FILL => tr(("Shape fill", "Заливка фигуры")),
                _ => &label,
            };
            self.write(HELP, &tip(id, name));
        } else {
            self.write(HELP, canvas_help());
        }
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
                if !self.tips.window.is_null() {
                    SendMessageW(self.tips.window, TTM_SETMAXTIPWIDTH, 0, px(340) as _);
                }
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
                        let pad = px(1) as isize;
                        SendMessageW(child.hwnd, EM_SETMARGINS, 3, pad | (pad << 16));
                    }
                }
            }
            self.height = h;
            for (id, x, width) in output_positions(w, dpi) {
                MoveWindow(self.control(id), x, px(12), width, px(34), 1);
                ShowWindow(self.control(id), SW_SHOWNA);
            }
        }
        self.arrange();
        canvas_area(w, h, dpi)
    }

    fn arrange(&self) {
        let Some(style) = PAINT.get().filter(|s| s.dpi > 0) else {
            return;
        };
        let height = self.height * 96 / style.dpi as i32;
        // SAFETY: only native children on this GUI thread. Hidden controls
        // leave dialog navigation. Each control moves with its own group.
        unsafe {
            for c in &self.controls {
                if OUTPUTS.contains(&GetDlgCtrlID(c.hwnd)) {
                    continue;
                }
                if let Some(bounds) = sidebar(c.group, c.bounds, height, self.tool) {
                    let [x, y, w, h] = bounds.map(|n| scaled(n, style.dpi));
                    MoveWindow(c.hwnd, x, y, w, h, 1);
                    ShowWindow(c.hwnd, SW_SHOWNA);
                } else {
                    ShowWindow(c.hwnd, SW_HIDE);
                }
            }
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
            // Only the separate masked PNG workflow is allowed in Redact.
            // Keyboard routes still go through the editor's command guard.
            for id in 128..=132 {
                EnableWindow(self.control(id), (tool != Tool::Redact) as i32);
            }
            for id in [prior, tool] {
                InvalidateRect(self.control(100 + id as i32), null(), 0);
            }
            if prior != tool {
                self.arrange();
                InvalidateRect(self.control(PICKER), null(), 0);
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
    pub(super) fn choose_color(&self, colors: Palette) {
        let rgb = self
            .value(self.color_field())
            .ok()
            .and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok())
            .unwrap_or_default()
            & 0xffffff;
        // The highlight ink and normal pen have independent opacity fields.
        // Non-color tools do not expose the picker.
        let field = match self.tool {
            Tool::Highlight => Some(DENSITY),
            Tool::Pen
            | Tool::Line
            | Tool::Arrow
            | Tool::DoubleArrow
            | Tool::Step
            | Tool::Rectangle
            | Tool::Ellipse
            | Tool::Text => Some(ALPHA),
            _ => None,
        };
        let alpha = field.map(|id| {
            let percent = self
                .value(id)
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|p| (1..=100).contains(p))
                .unwrap_or(if id == DENSITY { 40 } else { 100 });
            ((percent * 255 + 50) / 100) as u8
        });
        if let Some((rgb, opacity)) = kirizen::picker::choose(self.hwnd, rgb, alpha, colors) {
            self.set_color(rgb);
            if let Some(id) = field {
                let percent = ((u32::from(opacity) * 100 + 127) / 255).max(1);
                self.write(id, &percent.to_string());
            }
        }
    }
    pub(super) fn command(&self, id: i32) -> bool {
        match id {
            170..=176 => self.set_color(SWATCHES[(id - 170) as usize]),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contextual_properties_match_their_tools() {
        for tool in super::super::TOOLS {
            let ink = property(tool, INK);
            let color = property(tool, COLOR);
            assert!(!(ink && color));
            assert_eq!(ink || color, property(tool, PICKER));
            assert_eq!(ink, tool == Tool::Highlight);
            assert_eq!(
                property(tool, FILL),
                matches!(tool, Tool::Rectangle | Tool::Ellipse)
            );
            assert_eq!(property(tool, SIZE), tool == Tool::Text);
            assert_eq!(property(tool, DENSITY), ink);
            assert_eq!(
                property(tool, ALPHA),
                color || matches!(tool, Tool::Blur | Tool::Pixelate)
            );
            if matches!(
                tool,
                Tool::Sample
                    | Tool::Redact
                    | Tool::Erase
                    | Tool::Crop
                    | Tool::Pan
                    | Tool::Resize
                    | Tool::Blur
                    | Tool::Pixelate
            ) {
                assert!(!ink && !color);
            }
        }
    }

    #[test]
    fn short_and_tall_sidebars_keep_the_whole_text_tool_visible() {
        for height in [452, 476, 548, 549, 550, 586, 640, 690, 790] {
            for dpi in [96, 120, 144, 168, 192] {
                let mut occupied = Vec::new();
                let mut reserve = |group, bounds| {
                    let [x, y, w, h] = sidebar(group, bounds, height, Tool::Text)
                        .unwrap()
                        .map(|n| scaled(n, dpi));
                    assert!(x > 0 && x + w < scaled(196, dpi));
                    assert!(y > 0 && y + h < scaled(height, dpi));
                    for &(l, t, r, b) in &occupied {
                        assert!(x >= r || y >= b || x + w <= l || y + h <= t);
                    }
                    occupied.push((x, y, x + w, y + h));
                };
                for group in [-1, -2, -3] {
                    reserve(group, [12, 0, 170, 21]);
                    for n in 1..=6 {
                        reserve(group, [12, n, 53, 39]);
                    }
                }
                reserve(190, [12, 0, 170, 22]);
                reserve(PICKER, [12, 28, 60, 30]);
                reserve(COLOR, [80, 28, 101, 30]);
                reserve(PICKER, [12, 66, 170, 20]);
                for (id, y) in [(SIZE, 95), (ALPHA, 151)] {
                    reserve(id, [12, y + 4, 109, 21]);
                    reserve(id, [129, y, 52, 30]);
                    reserve(id, [12, y + 31, 169, 23]);
                }
                reserve(TEXT, [12, 210, 169, 21]);
                reserve(TEXT, [12, 236, 169, 30]);
            }
        }
    }

    #[test]
    fn export_row_stays_clear_of_zoom_and_inside_client() {
        for dpi in [96, 120, 144, 168, 192, 240] {
            let px = |v| scaled(v, dpi);
            for width in [860, 899, 900, 950, 1131, 1132, 1190, 1920] {
                let mut right = px(522);
                for (id, x, w) in output_positions(px(width), dpi) {
                    assert!(x >= right + px(3));
                    assert!(OUTPUTS.contains(&id));
                    assert_eq!(
                        w,
                        px(if width < 900 {
                            75
                        } else if width < 1132 {
                            82
                        } else {
                            WIDE_OUTPUT
                        })
                    );
                    right = x + w;
                }
                assert!(right <= px(width) - px(11));
            }
        }
    }

    #[test]
    fn tips_describe_drawing_tools_and_advertise_actual_shortcuts() {
        for id in 100..=116 {
            assert!(!help(id).is_empty());
        }
        for (id, key) in [(128, "Ctrl+C"), (129, "Ctrl+S"), (130, "Ctrl+T")] {
            let hint = tip(id, "command");
            assert!(hint.starts_with("command"));
            assert!(hint.contains(key));
            assert!(hint.ends_with(help(id)));
        }
        for id in [131, 132] {
            assert!(shortcut(id).is_empty());
            assert!(!help(id).is_empty());
        }
    }
}
