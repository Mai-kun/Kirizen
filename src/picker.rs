//! Modal color selection shared by Appearance and the image editor. Native
//! EDIT controls handle text, selection, IME and accessibility. Only the
//! color surfaces and their markers need custom drawing.
use crate::{
    locale::tr,
    notice, smooth,
    theme::{self, Palette},
};
use std::{
    cell::Cell,
    ptr::{self, null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT, WPARAM},
    Graphics::{
        Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
        Gdi::*,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT, EM_SETSEL, ODS_DISABLED, ODS_SELECTED},
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::*,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const PLANE: i32 = 801;
const HUE: i32 = 802;
const OPACITY: i32 = 803;
const PREVIEW: i32 = 804;
const HEX: i32 = 810;
const RED: i32 = 811;
const GREEN: i32 = 812;
const BLUE: i32 = 813;
const PERCENT: i32 = 814;
const STATUS: i32 = 815;
const FIRST: i32 = 830;
const PRESETS: [u32; 12] = [
    0xeb4747, 0xf19834, 0xffe036, 0x24af79, 0x009b9b, 0x20a8de, 0x3577ec, 0x8651d9, 0xd54391,
    0x15191c, 0x87929b, 0xffffff,
];
const LAST: i32 = FIRST + PRESETS.len() as i32 - 1;

#[derive(Clone, Copy, Default)]
struct Hsv {
    h: f32, // degrees, including the red endpoint at 360
    s: f32,
    v: f32,
}

impl Hsv {
    fn set(&mut self, rgb: u32) {
        let [_, r, g, b] = rgb.to_be_bytes().map(f32::from);
        let max = r.max(g).max(b);
        let d = max - r.min(g).min(b);
        self.v = max / 255.;
        // Gray has no hue, and black also has no saturation. Keep the
        // user's last coordinates along those axes until color returns.
        if max > 0. {
            self.s = d / max;
        }
        if d > 0. {
            let sector = if max == r {
                (g - b) / d
            } else if max == g {
                (b - r) / d + 2.
            } else {
                (r - g) / d + 4.
            };
            self.h = sector.rem_euclid(6.) * 60.;
        }
    }

    fn rgb(self) -> u32 {
        let h = self.h / 60.;
        let channel = |k: f32| {
            let k = (k + h) % 6.;
            let v = self.v * (1. - self.s * k.min(4. - k).clamp(0., 1.));
            (v * 255.).round() as u8
        };
        u32::from_be_bytes([0, channel(5.), channel(3.), channel(1.)])
    }
}

#[derive(Clone, Copy)]
struct State {
    colors: Palette,
    original: (u32, u8),
    rgb: u32,
    alpha: u8,
    has_alpha: bool,
    hsv: Hsv,
    invalid: i32,
    updating: bool,
}

thread_local! {
    // Dialog callbacks can run synchronously inside a text change. Keep no
    // references across those calls. A nested picker saves the prior state.
    static ACTIVE: Cell<Option<State>> = const { Cell::new(None) };
}

fn percent(alpha: u8) -> u32 {
    ((u32::from(alpha) * 100 + 127) / 255).max(1)
}

fn opacity(percent: u32) -> u8 {
    ((percent * 255 + 50) / 100) as u8
}

fn parse(id: i32, text: &str) -> Option<u32> {
    if id == HEX {
        let hex = text.strip_prefix('#').unwrap_or(text);
        if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return u32::from_str_radix(hex, 16).ok();
        }
    } else if text.len() <= 3 && text.bytes().all(|b| b.is_ascii_digit()) {
        let value = text.parse::<u8>().ok()?;
        if id != PERCENT || (1..=100).contains(&value) {
            return Some(u32::from(value));
        }
    }
    None
}

impl State {
    fn new(rgb: u32, opacity: Option<u8>, colors: Palette) -> Self {
        let rgb = rgb & 0xffffff;
        let alpha = opacity.unwrap_or(255);
        let mut hsv = Hsv::default();
        hsv.set(rgb);
        Self {
            colors,
            original: (rgb, alpha),
            rgb,
            alpha,
            has_alpha: opacity.is_some(),
            hsv,
            invalid: 0,
            updating: true,
        }
    }

    fn set(&mut self, rgb: u32) {
        self.rgb = rgb;
        self.hsv.set(rgb);
    }

    fn channel(self, id: i32) -> String {
        match id {
            HEX => format!("#{:06X}", self.rgb),
            PERCENT => percent(self.alpha).to_string(),
            _ => ((self.rgb >> (8 * (BLUE - id))) & 255).to_string(),
        }
    }

    fn edit(&mut self, id: i32, text: &str) {
        self.invalid = 0;
        let Some(value) = parse(id, text) else {
            self.invalid = id;
            return;
        };
        match id {
            HEX => self.set(value),
            PERCENT => self.alpha = opacity(value),
            _ => {
                let shift = 8 * (BLUE - id);
                self.set((self.rgb & !(255 << shift)) | (value << shift));
            }
        }
    }

    fn point(self, id: i32) -> (f32, f32) {
        match id {
            PLANE => (self.hsv.s, 1. - self.hsv.v),
            HUE => (0.5, self.hsv.h / 360.),
            _ => ((percent(self.alpha) - 1) as f32 / 99., 0.5),
        }
    }

    fn move_to(&mut self, id: i32, x: f32, y: f32) {
        let x = x.clamp(0., 1.);
        let y = y.clamp(0., 1.);
        match id {
            PLANE => {
                self.hsv.s = x;
                self.hsv.v = 1. - y;
            }
            HUE => self.hsv.h = y * 360.,
            _ => {
                self.alpha = opacity(1 + (99. * x).round() as u32);
                return;
            }
        }
        self.rgb = self.hsv.rgb();
    }

    fn arrow(&mut self, id: i32, key: u16, large: bool) -> bool {
        let (mut x, mut y) = self.point(id);
        let step = (if large { 10. } else { 1. })
            / match id {
                HUE => 360.,
                OPACITY => 99.,
                _ => 100.,
            };
        match (id, key) {
            (PLANE, VK_UP) => y -= step,
            (PLANE, VK_DOWN) => y += step,
            (HUE, VK_LEFT | VK_UP) => y -= step,
            (HUE, VK_RIGHT | VK_DOWN) => y += step,
            (_, VK_LEFT | VK_DOWN) => x -= step,
            (_, VK_RIGHT | VK_UP) => x += step,
            _ => return false,
        }
        self.move_to(id, x, y);
        true
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn scale(hwnd: HWND, value: i32) -> i32 {
    // SAFETY: this window is a live child of our dialog on the UI thread.
    (value * unsafe { GetDpiForWindow(hwnd) }.max(96) as i32 + 48) / 96
}

fn inset(mut area: RECT, amount: i32) -> RECT {
    area.left += amount;
    area.right -= amount;
    area.top += amount;
    area.bottom -= amount;
    area
}

fn track(hwnd: HWND, area: RECT, id: i32) -> RECT {
    if id == PREVIEW {
        area
    } else {
        inset(area, scale(hwnd, 9))
    }
}

fn blend(a: u32, b: u32, weight: u32) -> u32 {
    let c = |shift: u32| {
        (((a >> shift) & 255) * (255 - weight) + ((b >> shift) & 255) * weight + 127) / 255
    };
    (c(16) << 16) | (c(8) << 8) | c(0)
}

// Draw a fully opaque RGB DIB for each native control. The preview shows
// the original and new colors on the same checkerboard for comparison.
fn gradient(item: &DRAWITEMSTRUCT, state: State, id: i32) {
    let dc = item.hDC;
    let hwnd = item.hwndItem;
    let area = track(hwnd, item.rcItem, id);
    let w = area.right - area.left;
    let h = area.bottom - area.top;
    if w < 2 || h < 2 || i64::from(w) * i64::from(h) > 2 * 1024 * 1024 {
        return;
    }
    let bg = theme::native(state.colors.background);
    let cell = scale(hwnd, 6);
    let radius = cell.min(w / 2).min(h / 2) as f32;
    let hue = |h| Hsv { h, s: 1., v: 1. }.rgb();
    let color = hue(state.hsv.h);
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let a = (y * 255 / (h - 1)) as u32;
        let row = if id == HUE {
            hue(360. * y as f32 / (h - 1) as f32)
        } else {
            0
        };
        let dy = radius - y.min(h - 1 - y) as f32 - 0.5;
        for x in 0..w {
            let t = (x * 255 / (w - 1)) as u32;
            let mut rgb = match id {
                PLANE => blend(blend(0xffffff, color, t), 0, a),
                HUE => row,
                _ => {
                    let checker = if (x / cell + y / cell) % 2 == 0 {
                        0xffffff
                    } else {
                        0xc3c8cc
                    };
                    let (rgb, alpha) = if id == OPACITY {
                        (state.rgb, t as u8)
                    } else if x < w / 2 {
                        state.original
                    } else {
                        (state.rgb, state.alpha)
                    };
                    blend(checker, rgb, u32::from(alpha))
                }
            };
            let dx = radius - x.min(w - 1 - x) as f32 - 0.5;
            if dx > 0. && dy > 0. {
                let coverage = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
                rgb = blend(bg, rgb, (coverage * 255.).round() as u32);
            }
            pixels.push(rgb);
        }
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: WM_DRAWITEM lends a clipped UI-thread DC. Exactly w by h
    // initialized top-down BGRX pixels remain live through the synchronous blit.
    unsafe {
        SetDIBitsToDevice(
            dc,
            area.left,
            area.top,
            w as u32,
            h as u32,
            0,
            0,
            0,
            h as u32,
            pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
        if id != PREVIEW {
            let (u, v) = state.point(id);
            let x = area.left + (u * (w - 1) as f32).round() as i32;
            let y = area.top + (v * (h - 1) as f32).round() as i32;
            let r = scale(hwnd, 7);
            let marker = RECT {
                left: x - r,
                right: x + r + 1,
                top: y - r,
                bottom: y + r + 1,
            };
            let fill = if id == HUE { color } else { state.rgb };
            smooth::round(dc, marker, r + 1, 0xffffff, 0x171717, scale(hwnd, 1));
            smooth::round(
                dc,
                inset(marker, scale(hwnd, 2)),
                r,
                theme::native(fill),
                0xffffff,
                scale(hwnd, 1),
            );
        }
    }
}

fn draw(item: &DRAWITEMSTRUCT, state: State) {
    let dc = item.hDC;
    let id = item.CtlID as i32;
    let hwnd = item.hwndItem;
    let px = |v| scale(hwnd, v);
    let p = state.colors;
    // SAFETY: the dialog manager lends the current control and its DC until
    // WM_DRAWITEM returns. The stock brush remains owned by the system.
    unsafe {
        let saved = SaveDC(dc);
        if saved == 0 {
            return;
        }
        let r = item.rcItem;
        let focus = GetFocus() == hwnd;
        SetDCBrushColor(dc, p.background);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
        match id {
            PLANE..=PREVIEW => {
                if focus {
                    smooth::round(dc, r, px(9), p.background, p.text, px(2));
                }
                gradient(item, state, id);
            }
            FIRST..=LAST => {
                let rgb = PRESETS[(id - FIRST) as usize];
                let fill = theme::native(rgb);
                let active = state.rgb == rgb;
                let pressed = item.itemState & ODS_SELECTED != 0;
                let frame = inset(r, px(1));
                if focus || active {
                    smooth::round(
                        dc,
                        frame,
                        px(9),
                        p.background,
                        p.text,
                        px(if focus { 2 } else { 1 }),
                    );
                }
                let tile = inset(frame, px(if pressed { 6 } else { 4 }));
                let edge = blend(fill, p.text, 52);
                smooth::round(dc, tile, px(5), fill, edge, px(1));
                if active {
                    let x = (tile.left + tile.right) / 2;
                    let y = (tile.top + tile.bottom) / 2;
                    smooth::line(
                        dc,
                        &[
                            (x - px(5), y),
                            (x - px(1), y + px(4)),
                            (x + px(6), y - px(4)),
                        ],
                        theme::ink(fill),
                        px(2),
                    );
                }
            }
            IDOK if item.itemState & ODS_DISABLED == 0 => {
                notice::draw_button(
                    item,
                    Palette {
                        surface: p.accent,
                        text: theme::ink(p.accent),
                        muted: blend(p.text, p.accent, 180),
                        ..p
                    },
                );
            }
            IDOK => notice::draw_button(
                item,
                Palette {
                    text: p.muted,
                    surface: p.background,
                    ..p
                },
            ),
            _ => notice::draw_button(item, p),
        }
        RestoreDC(dc, saved);
    }
}

fn frames(hwnd: HWND, state: State) {
    let p = state.colors;
    let px = |v| scale(hwnd, v);
    // SAFETY: begin and finish the same paint request. The dialog clips all
    // child windows, so the frame cannot paint over the native caret or text.
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        if !dc.is_null() {
            SetDCBrushColor(dc, p.background);
            FillRect(dc, &ps.rcPaint, GetStockObject(DC_BRUSH));
            for id in HEX..=PERCENT {
                let child = GetDlgItem(hwnd, id);
                let mut area = RECT::default();
                if child.is_null() || GetWindowRect(child, &mut area) == 0 {
                    continue;
                }
                // RECT consists of two consecutive POINT pairs.
                MapWindowPoints(null_mut(), hwnd, ptr::from_mut(&mut area).cast(), 2);
                InflateRect(&mut area, px(6), px(6));
                let focus = child == GetFocus();
                let edge = if state.invalid == id {
                    theme::native(if p.dark { 0xff9189 } else { 0xb1242c })
                } else if focus {
                    p.text
                } else {
                    blend(p.surface, p.text, 78)
                };
                smooth::round(
                    dc,
                    area,
                    px(7),
                    p.surface,
                    edge,
                    px(if focus { 2 } else { 1 }),
                );
            }
        }
        EndPaint(hwnd, &ps);
    }
}

fn sync(hwnd: HWND, mut state: State, source: i32) {
    state.updating = true;
    let old = ACTIVE.replace(Some(state)).unwrap_or(state);
    let init = old.updating;
    let color_changed = init || state.rgb != old.rgb;
    let opacity_changed = init || state.alpha != old.alpha;
    let error = match state.invalid {
        HEX => tr(("Use six HEX digits", "Нужно 6 цифр HEX")),
        PERCENT => tr(("Opacity from 1 to 100%", "Непрозрачность от 1 до 100%")),
        RED..=BLUE => tr(("RGB from 0 to 255", "RGB от 0 до 255")),
        _ => "",
    };
    // SAFETY: the dialog owns all controls. SetDlgItemTextW copies its input
    // synchronously. Guard recursive EN_CHANGE without moving the active caret.
    unsafe {
        for id in HEX..=PERCENT {
            let changed = if id == PERCENT {
                opacity_changed
            } else {
                color_changed
            };
            if source != id && (id != PERCENT || state.has_alpha) && (changed || old.invalid == id)
            {
                SetDlgItemTextW(hwnd, id, wide(&state.channel(id)).as_ptr());
            }
        }
        if init || old.invalid != state.invalid {
            SetDlgItemTextW(hwnd, STATUS, wide(error).as_ptr());
            EnableWindow(GetDlgItem(hwnd, IDOK), i32::from(state.invalid == 0));
            InvalidateRect(hwnd, null(), 0);
        }
        // A drag only invalidates artwork that actually changed. Moving an
        // opacity thumb never rerasterizes the saturation plane, for example.
        for id in (PLANE..=PREVIEW).chain(FIRST..=LAST) {
            let changed = match id {
                PLANE => {
                    color_changed || old.hsv.h != state.hsv.h || old.point(id) != state.point(id)
                }
                HUE => init || old.hsv.h != state.hsv.h,
                OPACITY | PREVIEW => color_changed || opacity_changed,
                _ => init || [old.rgb, state.rgb].contains(&PRESETS[(id - FIRST) as usize]),
            };
            if !changed {
                continue;
            }
            let child = GetDlgItem(hwnd, id);
            if !child.is_null() {
                InvalidateRect(child, null(), 0);
            }
        }
    }
    state.updating = false;
    ACTIVE.set(Some(state));
}

unsafe extern "system" fn slider(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    token: usize,
    _: usize,
) -> isize {
    // SAFETY: installed only on the three owned, same-thread color controls.
    // No Rust pointers are stored by the subclass. Pointer capture is released
    // only if still ours, including after a modal interruption.
    unsafe {
        let id = GetDlgCtrlID(hwnd);
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(slider), token);
        } else if let Some(mut state) = ACTIVE.get() {
            match msg {
                WM_GETDLGCODE => {
                    return DefSubclassProc(hwnd, msg, wp, lp) | DLGC_WANTARROWS as isize;
                }
                WM_KEYDOWN if state.arrow(id, wp as u16, GetKeyState(VK_SHIFT as i32) < 0) => {
                    state.invalid = 0;
                    sync(GetParent(hwnd), state, 0);
                    return 0;
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MOUSEMOVE | WM_LBUTTONUP => {
                    if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
                        SetFocus(hwnd);
                        SetCapture(hwnd);
                    }
                    if GetCapture() == hwnd {
                        let mut rect = RECT::default();
                        if GetClientRect(hwnd, &mut rect) != 0 {
                            let r = track(hwnd, rect, id);
                            let x = lp as i16 as i32 - r.left;
                            let y = (lp >> 16) as i16 as i32 - r.top;
                            state.move_to(
                                id,
                                x as f32 / (r.right - r.left - 1).max(1) as f32,
                                y as f32 / (r.bottom - r.top - 1).max(1) as f32,
                            );
                            state.invalid = 0;
                            sync(GetParent(hwnd), state, 0);
                        }
                        if msg == WM_LBUTTONUP && GetCapture() == hwnd {
                            ReleaseCapture();
                        }
                        return 0;
                    }
                }
                WM_SETFOCUS | WM_KILLFOCUS => {
                    InvalidateRect(hwnd, null(), 0);
                }
                _ => {}
            }
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

unsafe extern "system" fn dialog(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    let Some(mut state) = ACTIVE.get() else {
        return 0;
    };
    let colors = state.colors;
    // SAFETY: callbacks run on the creating thread inside DialogBox. All
    // borrowed HDC and DRAWITEMSTRUCT values expire before returning to Windows.
    // DWM copies the BOOL synchronously. DialogBox owns destruction of children.
    unsafe {
        match msg {
            WM_DPICHANGED => {
                crate::identity::resize(hwnd, wp as u16 as u32);
                return 0;
            }
            WM_INITDIALOG => {
                crate::identity::attach(hwnd);
                let dark = i32::from(colors.dark);
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                    ptr::from_ref(&dark).cast(),
                    4,
                );
                let last_slider = if state.has_alpha { OPACITY } else { HUE };
                for id in PLANE..=last_slider {
                    if SetWindowSubclass(GetDlgItem(hwnd, id), Some(slider), 1, 0) == 0 {
                        EndDialog(hwnd, IDCANCEL as isize);
                        return 1;
                    }
                }
                let last_edit = if state.has_alpha { PERCENT } else { BLUE };
                for id in HEX..=last_edit {
                    // Allow extra characters to detect overlong pasted text.
                    SendDlgItemMessageW(hwnd, id, EM_SETLIMITTEXT, 16, 0);
                }
                sync(hwnd, state, 0);
                SetFocus(GetDlgItem(hwnd, HEX));
                SendDlgItemMessageW(hwnd, HEX, EM_SETSEL, 0, -1);
                return 0;
            }
            WM_PAINT => frames(hwnd, state),
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
                let dc = wp as HDC;
                let bg = if msg == WM_CTLCOLOREDIT {
                    colors.surface
                } else {
                    colors.background
                };
                SetTextColor(
                    dc,
                    if msg == WM_CTLCOLORSTATIC {
                        colors.muted
                    } else {
                        colors.text
                    },
                );
                SetBkColor(dc, bg);
                SetDCBrushColor(dc, bg);
                return GetStockObject(DC_BRUSH) as isize;
            }
            WM_DRAWITEM if lp != 0 => draw(&*(lp as *const DRAWITEMSTRUCT), state),
            WM_CLOSE => {
                EndDialog(hwnd, IDCANCEL as isize);
            }
            WM_COMMAND => {
                let mut id = (wp & 0xffff) as i32;
                let event = (wp >> 16) as u32;
                // Dialog navigation can send an implicit IDOK for an
                // owner-drawn button. Honor the user's focused choice.
                if wp == IDOK as usize && lp == 0 {
                    let focused = GetDlgCtrlID(GetFocus());
                    if matches!(focused, IDCANCEL | FIRST..=LAST) {
                        id = focused;
                    }
                }
                match (id, event) {
                    (HEX..=PERCENT, EN_CHANGE) if !state.updating => {
                        let mut buf = [0; 17];
                        let n = GetDlgItemTextW(hwnd, id, buf.as_mut_ptr(), buf.len() as i32);
                        state.edit(id, &String::from_utf16_lossy(&buf[..n as usize]));
                        sync(hwnd, state, id);
                    }
                    (HEX..=PERCENT, EN_SETFOCUS | EN_KILLFOCUS) => {
                        InvalidateRect(hwnd, null(), 0);
                    }
                    (FIRST..=LAST, 0) => {
                        state.set(PRESETS[(id - FIRST) as usize]);
                        state.invalid = 0;
                        sync(hwnd, state, 0);
                    }
                    (IDCANCEL, 0) => {
                        EndDialog(hwnd, IDCANCEL as isize);
                    }
                    (IDOK, 0) if state.invalid == 0 => {
                        EndDialog(hwnd, IDOK as isize);
                    }
                    _ => return 0,
                }
            }
            _ => return 0,
        }
    }
    1
}

fn template(alpha: bool) -> Vec<u32> {
    // Use dialog units throughout. Font scaling and native tab order are
    // handled by Windows. The editor adds one row for opacity.
    let extra: u16 = if alpha { 28 } else { 0 };
    let style = WS_POPUP
        | WS_CAPTION
        | WS_SYSMENU
        | WS_CLIPCHILDREN
        | (DS_SETFONT | DS_MODALFRAME | DS_CENTER) as u32;
    let mut words = vec![
        style as u16,
        (style >> 16) as u16,
        0,
        0,
        0,
        0,
        0,
        294,
        197 + extra,
        0,
        0,
    ];
    words.extend(wide(tr((
        "Kirizen · Choose color",
        "Kirizen · Выбор цвета",
    ))));
    words.push(10);
    words.extend(wide("Segoe UI"));
    let mut add = |id: i32, class: u16, flags: u32, rect: [u16; 4], label: &str| {
        if !words.len().is_multiple_of(2) {
            words.push(0);
        }
        words[4] += 1;
        let style = WS_CHILD | WS_VISIBLE | flags;
        words.extend([style as u16, (style >> 16) as u16, 0, 0]);
        words.extend(rect);
        words.extend([id as u16, 0xffff, class]);
        words.extend(wide(label));
        words.push(0);
    };
    let button = WS_TABSTOP | BS_OWNERDRAW as u32;
    let edit = WS_TABSTOP | (ES_CENTER | ES_AUTOHSCROLL) as u32;
    let number = edit | ES_NUMBER as u32;
    add(
        PLANE,
        0x80,
        button,
        [6, 6, 150, 118],
        tr((
            "Saturation and brightness, arrow keys",
            "Насыщенность и яркость, клавиши со стрелками",
        )),
    );
    add(
        HUE,
        0x80,
        button,
        [156, 6, 22, 118],
        tr(("Hue, up and down", "Оттенок, вверх и вниз")),
    );
    add(
        PREVIEW,
        0x82,
        13, /* SS_OWNERDRAW */
        [185, 10, 97, 32],
        tr(("Color preview", "Просмотр цвета")),
    );
    add(-1, 0x82, 1, [185, 44, 48, 11], tr(("Before", "Было")));
    add(-1, 0x82, 1, [234, 44, 48, 11], tr(("After", "Стало")));
    add(-1, 0x82, 0, [185, 58, 97, 11], "HEX");
    add(HEX, 0x81, edit, [189, 73, 89, 10], "");
    for (id, label) in [(RED, "R"), (GREEN, "G"), (BLUE, "B")] {
        let x = 185 + 34 * (id - RED) as u16;
        add(-1, 0x82, 1, [x, 91, 29, 11], label);
        add(id, 0x81, number, [x + 4, 105, 21, 10], "");
    }
    if alpha {
        let label = tr(("Opacity, %", "Непрозрачность, %"));
        add(
            OPACITY,
            0x80,
            button,
            [90, 129, 145, 20],
            tr(("Opacity, left and right", "Непрозрачность, влево и вправо")),
        );
        add(-1, 0x82, 0, [12, 134, 78, 12], label);
        add(PERCENT, 0x81, number, [247, 134, 31, 10], "");
    }
    for (i, rgb) in PRESETS.into_iter().enumerate() {
        add(
            FIRST + i as i32,
            0x80,
            button,
            [9 + i as u16 * 23, 131 + extra, 23, 20],
            &format!("#{rgb:06X}"),
        );
    }
    add(STATUS, 0x82, 0, [12, 166 + extra, 136, 24], "");
    add(
        IDCANCEL,
        0x80,
        button,
        [153, 163 + extra, 61, 22],
        tr(("Cancel", "Отмена")),
    );
    add(
        IDOK,
        0x80,
        button,
        [221, 163 + extra, 61, 22],
        tr(("Apply", "Применить")),
    );
    if !words.len().is_multiple_of(2) {
        words.push(0);
    }
    words
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| u32::from(a) | (u32::from(b) << 16))
        .collect()
}

fn modal(owner: HWND, alpha: bool) -> isize {
    let data = template(alpha);
    // SAFETY: the owner is an opaque window handle. DialogBox is synchronous
    // and borrows the DWORD-aligned template, with one complete terminated
    // record per counted control, only until the modal loop exits.
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            data.as_ptr().cast(),
            owner,
            Some(dialog),
            0,
        )
    }
}

/// Choose an RRGGBB color. Pass None for an opaque setting. For ink colors
/// the dialog edits opacity in 1–100% steps, preserving the exact incoming
/// byte until the user edits opacity. Cancel leaves all caller state alone.
pub fn choose(owner: HWND, rgb: u32, opacity: Option<u8>, colors: Palette) -> Option<(u32, u8)> {
    let previous = ACTIVE.replace(Some(State::new(rgb, opacity, colors)));
    let result = modal(owner, opacity.is_some());
    let state = ACTIVE.replace(previous)?;
    (result == IDOK as isize && state.invalid == 0).then_some((state.rgb, state.alpha))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hue_sectors_match_rgb_and_wrap_at_red() {
        for (i, rgb) in [
            0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                Hsv {
                    h: i as f32 * 60.,
                    s: 1.,
                    v: 1.
                }
                .rgb(),
                rgb
            );
        }
        let mut hsv = Hsv::default();
        for rgb in PRESETS
            .into_iter()
            .chain([0x0080ff, 0, 0x191919, 0x7d1e40, 0xff0104])
        {
            hsv.set(rgb);
            assert_eq!(hsv.rgb(), rgb);
        }
    }

    #[test]
    fn numeric_entries_are_exact_and_bounded() {
        assert_eq!(parse(HEX, "#abcdef"), Some(0xabcdef));
        assert_eq!(parse(HEX, "00FF00"), Some(0xff00));
        for text in ["", "#123", "+12345", "##000000", "0000001", "zzzzzz"] {
            assert_eq!(parse(HEX, text), None);
        }
        for id in [RED, GREEN, BLUE] {
            assert_eq!(parse(id, "255"), Some(255));
            assert_eq!(parse(id, "0"), Some(0));
            assert_eq!(parse(id, "256"), None);
            assert_eq!(parse(id, "-1"), None);
        }
        for n in 1..=100 {
            assert_eq!(percent(opacity(n)), n);
        }
        assert_eq!(parse(PERCENT, "0"), None);
        assert_eq!(parse(PERCENT, "101"), None);
    }

    #[test]
    fn edits_and_arrows_share_one_color_without_mutating_the_original() {
        let colors = Palette {
            background: 0,
            surface: 0,
            text: 0xffffff,
            muted: 0,
            accent: 0,
            dark: true,
        };
        let mut state = State::new(0xff0000, Some(127), colors);
        state.edit(GREEN, "255");
        assert_eq!(state.channel(HEX), "#FFFF00");
        assert_eq!(state.hsv.h, 60.);
        state.edit(HEX, "#0000FF");
        assert_eq!(state.channel(BLUE), "255");
        state.edit(BLUE, "256");
        assert_eq!(state.invalid, BLUE);
        assert_eq!(state.rgb, 0x0000ff);
        state.edit(BLUE, "0");
        state.move_to(PLANE, 1., 0.);
        assert_eq!(state.rgb, 0x0000ff);
        state.arrow(HUE, VK_DOWN, true);
        assert_eq!(state.hsv.h.round(), 250.);
        assert_eq!(state.alpha, 127);
        state.edit(PERCENT, "40");
        state.arrow(OPACITY, VK_LEFT, false);
        assert_eq!(state.channel(PERCENT), "39");
        assert_eq!(state.original, (0xff0000, 127));
        assert_eq!(State::new(0, None, colors).alpha, 255);
    }
}
