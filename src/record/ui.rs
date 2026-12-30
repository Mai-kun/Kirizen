//! Thread-owned recorder console. Native combo boxes retain keyboard, popup
//! placement and accessibility. Owner drawing changes their contents only.
use crate::{
    audio,
    engine::{self, Control, PAUSE, Plan, STOP},
    prefs::{Preferences, Store},
    request::{self, Request},
    select,
};
use kirizen::{
    config::Settings,
    locale::{error, tr},
    smooth::round,
    theme::{Palette, palette},
    windows::{Desktop, discover},
};
use std::{
    cell::Cell,
    ptr::null_mut,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Instant,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{
                DRAWITEMSTRUCT, EM_SETLIMITTEXT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED,
                WM_MOUSELEAVE,
            },
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};
#[cfg_attr(all(test, feature = "timing"), allow(dead_code))]
#[path = "destination.rs"]
mod destination;
#[path = "strip.rs"]
mod strip;

const START: i32 = 100;
const PAUSE_ID: i32 = 101;
const END: i32 = 102;
const STATUS: i32 = 103;
const EXPAND: i32 = 109;
const LAYOUT_LABELS: [kirizen::locale::Message; 2] = [
    ("Collapse controls", "Свернуть панель"),
    ("Expand controls", "Развернуть панель"),
];
const MEDIA: i32 = 104;
const FILES: i32 = 105;
const APPLY: i32 = 106;
const DELIVERY: i32 = 107;
const BROWSE: i32 = 110;
const OPEN_FOLDER: i32 = 111;
const STORAGE: i32 = 112;
const COPY_FILE: i32 = 28;
const AUTO_SAVE: i32 = 29;
const REMEMBER: i32 = 30;
const OUTLINE: i32 = 31;
const PANEL: i32 = 32;
const OPACITY: i32 = 33;
const ALPHAS: [usize; 5] = [35, 40, 45, 50, 60];
const DESTINATION: i32 = 24;
const FOLDER: i32 = 26;
const TEMPLATE: i32 = 27;
const EVENT: u32 = WM_APP + 10;
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
const WIDTH: i32 = 698;
const HEIGHT: i32 = 532;
const ROW: i32 = 63;
const AUDIO_HEIGHT: i32 = 160;
const FOOTER: i32 = 94;

fn field_top(i: i32, gif: bool, files: bool) -> Option<i32> {
    match i {
        0..=5 if !files => Some(90 + i / 2 * ROW),
        6..=9 if !files && !gif => Some(313 + (i - 6) / 2 * ROW),
        10..=13 if files => Some(313 + (i - 10) / 2 * ROW),
        _ => None,
    }
}

fn work_area(h: HWND) -> Option<RECT> {
    // SAFETY: the recorder owns this window and borrows its monitor handle.
    strip::area(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) })
}

fn fit_dpi(dpi: u32, available_width: i32, available_height: i32) -> u32 {
    // Use the full MP4 size for both formats so switching never changes
    // the text scale. Keep at least the 100% font on tiny desktops.
    let fit = (available_width * 96 / WIDTH).min(available_height * 96 / HEIGHT);
    dpi.min(fit.max(96) as u32)
}

// Use the already active UI timer. Allow the writer's startup/finalization
// deadlines to report first. Only an acknowledged pause suspends this limit.
struct Watchdog {
    millis: u64,
    changed: Instant,
}

impl Watchdog {
    fn stalled(&mut self, millis: u64, mode: u8, now: Instant) -> bool {
        if self.millis != millis || mode == engine::PAUSED {
            self.millis = millis;
            self.changed = now;
        }
        now.duration_since(self.changed).as_secs() >= 35
    }
}
thread_local! {static PANEL_DPI:Cell<u32>=const{Cell::new(96)};}
thread_local! {static THEME:Cell<Option<(Palette,HBRUSH)>>=const{Cell::new(None)};}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn fail() -> String {
    tr((
        "Cannot open recording controls.",
        "Не удалось открыть панель записи.",
    ))
    .into()
}
fn scale(v: i32, dpi: u32) -> i32 {
    (v * dpi as i32 + 48) / 96
}

// Replace the entire closed combo, including its non-themed arrow.
// Keep the system-owned popup, type search, focus and accessibility.
thread_local! {
    static HOT: Cell<HWND> = const {Cell::new(null_mut())};
}

fn repeat_click((time, pt): (u32, POINT), msg: &MSG, interval: u32, dx: u32, dy: u32) -> bool {
    msg.time.wrapping_sub(time) <= interval
        && msg.pt.x.abs_diff(pt.x) <= dx
        && msg.pt.y.abs_diff(pt.y) <= dy
}

fn border(p: Palette) -> u32 {
    if p.surface == p.background {
        return p.text;
    }
    let c = |shift: u32| (((p.surface >> shift & 255) * 3 + (p.text >> shift & 255)) / 4) << shift;
    c(0) | c(8) | c(16)
}

fn tint(p: Palette) -> u32 {
    let c =
        |shift: u32| (((p.background >> shift & 255) * 5 + (p.accent >> shift & 255)) / 6) << shift;
    c(0) | c(8) | c(16)
}

fn button(id: i32) -> bool {
    matches!(id, START..=END | MEDIA..=APPLY | DELIVERY | EXPAND | BROWSE..=STORAGE)
}

unsafe extern "system" fn combo(
    h: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _: usize,
) -> isize {
    // SAFETY: installed only on this thread's dropdowns and buttons. All borrowed
    // drawing resources and text are consumed within the message.
    unsafe {
        match msg {
            WM_NCHITTEST if id == 4 => return -1, // draggable status
            WM_LBUTTONDOWN if id == 2 => strip::activity(GetParent(h), Some(false)),
            WM_NCDESTROY => {
                if HOT.get() == h {
                    HOT.set(null_mut());
                }
                RemoveWindowSubclass(h, Some(combo), id);
            }
            WM_MOUSEMOVE if HOT.get() != h => {
                let mut watch = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut watch) != 0 {
                    HOT.set(h);
                    InvalidateRect(h, null_mut(), 0);
                    strip::activity(GetParent(h), None);
                }
            }
            WM_MOUSELEAVE => {
                if HOT.get() == h {
                    HOT.set(null_mut());
                }
                InvalidateRect(h, null_mut(), 0);
                strip::activity(GetParent(h), None);
            }
            WM_PAINT | WM_PRINTCLIENT if id == 1 => {
                let Some((p, brush)) = THEME.get() else {
                    return DefSubclassProc(h, msg, wp, lp);
                };
                let mut ps = PAINTSTRUCT::default();
                let dc = if msg == WM_PAINT {
                    BeginPaint(h, &mut ps)
                } else {
                    wp as HDC
                };
                if !dc.is_null() {
                    let state = SaveDC(dc);
                    let mut r = RECT::default();
                    GetClientRect(h, &mut r);
                    let px = |n| scale(n, PANEL_DPI.get());
                    let enabled = IsWindowEnabled(h) != 0;
                    let focused = h == GetFocus();
                    let ink = if enabled { p.text } else { p.muted };
                    FillRect(dc, &r, brush);
                    round(
                        dc,
                        r,
                        px(7),
                        p.surface,
                        if focused {
                            ink
                        } else if enabled && HOT.get() == h {
                            p.accent
                        } else {
                            border(p)
                        },
                        px(if focused { 2 } else { 1 }),
                    );
                    let x = r.right - px(16);
                    let y = r.bottom / 2;
                    kirizen::smooth::line(
                        dc,
                        &[
                            (x - px(4), y - px(2)),
                            (x, y + px(2)),
                            (x + px(4), y - px(2)),
                        ],
                        ink,
                        px(2),
                    );
                    let mut text = [0u16; 512];
                    let len = GetWindowTextW(h, text.as_mut_ptr(), 512);
                    r.left += px(10);
                    r.right -= px(29);
                    SelectObject(dc, SendMessageW(h, WM_GETFONT, 0, 0) as HGDIOBJ);
                    SetBkMode(dc, TRANSPARENT as _);
                    SetTextColor(dc, ink);
                    DrawTextW(
                        dc,
                        text.as_ptr(),
                        len,
                        &mut r,
                        DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                    if state != 0 {
                        RestoreDC(dc, state);
                    }
                }
                if msg == WM_PAINT {
                    EndPaint(h, &ps);
                }
                return 0;
            }
            WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE | CB_SETCURSEL | WM_KEYUP | WM_LBUTTONUP
            | CB_SHOWDROPDOWN => {
                InvalidateRect(h, null_mut(), 0);
                if id == 3 {
                    InvalidateRect(GetParent(h), null_mut(), 1);
                }
            }
            _ => {}
        }
        DefSubclassProc(h, msg, wp, lp)
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    // SAFETY: HWND and synchronous message data are lent by the UI thread.
    // No mutable application state crosses nested window messages.
    unsafe {
        if let Some((p, brush)) = THEME.get() {
            match msg {
                WM_ERASEBKGND => {
                    let mut rect = RECT::default();
                    GetClientRect(h, &mut rect);
                    FillRect(wp as _, &rect, brush);
                    if strip::is_strip(h) {
                        let dpi = PANEL_DPI.get();
                        round(wp as _, rect, scale(14, dpi), p.background, p.muted, 1);
                    } else {
                        let px = |n| scale(n, PANEL_DPI.get());
                        for id in [FOLDER, TEMPLATE] {
                            let edit = GetDlgItem(h, id);
                            if !edit.is_null()
                                && GetWindowLongW(edit, GWL_STYLE) as u32 & WS_VISIBLE != 0
                            {
                                let mut bounds = RECT::default();
                                GetWindowRect(edit, &mut bounds);
                                MapWindowPoints(
                                    null_mut(),
                                    h,
                                    (&mut bounds as *mut RECT).cast(),
                                    2,
                                );
                                InflateRect(&mut bounds, px(10), px(6));
                                let focused = GetFocus() == edit;
                                round(
                                    wp as _,
                                    bounds,
                                    px(7),
                                    p.surface,
                                    if focused { p.accent } else { border(p) },
                                    px(if focused { 2 } else { 1 }),
                                );
                            }
                        }
                    }
                    return 1;
                }
                WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLOREDIT => {
                    let id = GetDlgCtrlID(lp as HWND);
                    SetTextColor(
                        wp as _,
                        if matches!(id, 50..=67) {
                            p.muted
                        } else {
                            p.text
                        },
                    );
                    if msg == WM_CTLCOLOREDIT || matches!(id, FOLDER | TEMPLATE) {
                        SetBkColor(wp as _, p.surface);
                        SetDCBrushColor(wp as _, p.surface);
                        return GetStockObject(DC_BRUSH) as isize;
                    }
                    SetBkColor(wp as _, p.background);
                    return brush as isize;
                }
                WM_DRAWITEM if lp != 0 => {
                    let item = &*(lp as *const DRAWITEMSTRUCT);
                    let dc = item.hDC;
                    let mut r = item.rcItem;
                    let mut caption = [0u16; 4096];
                    let id = item.CtlID as i32;
                    if id >= START {
                        GetWindowTextW(item.hwndItem, caption.as_mut_ptr(), caption.len() as i32);
                    } else if item.itemID != u32::MAX
                        && (SendMessageW(item.hwndItem, CB_GETLBTEXTLEN, item.itemID as usize, 0)
                            as usize)
                            < caption.len()
                    {
                        SendMessageW(
                            item.hwndItem,
                            CB_GETLBTEXT,
                            item.itemID as usize,
                            caption.as_mut_ptr() as _,
                        );
                    }
                    let state = item.itemState;
                    let selected = state & ODS_SELECTED != 0;
                    let disabled = state & ODS_DISABLED != 0 || IsWindowEnabled(item.hwndItem) == 0;
                    let focus = state & ODS_FOCUS != 0;
                    let dpi = PANEL_DPI.get();
                    let px = |v| scale(v, dpi);
                    FillRect(dc, &r, brush);
                    let active = strip::is_strip(h);
                    if id == STATUS {
                        strip::status(item, &caption, active, p, dpi);
                        return 1;
                    }
                    let tab = matches!(id, MEDIA | FILES | DELIVERY);
                    let current = tab
                        && [MEDIA, FILES, DELIVERY]
                            .get(GetWindowLongPtrW(h, GWLP_USERDATA) as usize)
                            == Some(&id);
                    let in_menu = id < START;
                    let chosen = in_menu
                        && GetWindowLongPtrW(item.hwndItem, GWLP_USERDATA)
                            == item.itemID as isize + 1;
                    let primary = (id == START || (active && id == END)) && !disabled;
                    let hot = HOT.get() == item.hwndItem && !disabled;
                    let fill = if disabled {
                        p.background
                    } else if chosen {
                        p.accent
                    } else if selected && in_menu
                        || current
                        || !in_menu && hot && !primary && !selected
                    {
                        tint(p)
                    } else if in_menu || tab && !selected {
                        p.background
                    } else if selected && id >= START {
                        p.text
                    } else if primary {
                        p.accent
                    } else {
                        p.surface
                    };
                    let ink = if selected && !in_menu || primary || chosen {
                        kirizen::theme::ink(fill)
                    } else if disabled {
                        p.muted
                    } else {
                        p.text
                    };
                    let stroke = if in_menu || tab && !focus {
                        0
                    } else if focus || hot {
                        px(2)
                    } else if id >= START {
                        px(1)
                    } else {
                        0
                    };
                    let edge = if focus || hot && primary {
                        p.text
                    } else if hot {
                        p.accent
                    } else if primary {
                        fill
                    } else {
                        border(p)
                    };
                    if in_menu {
                        InflateRect(&mut r, -px(3), -px(2));
                    }
                    round(dc, r, px(8), fill, edge, stroke);
                    if current {
                        let mut mark = r;
                        mark.top = r.bottom - px(3);
                        mark.left = (r.right + r.left) / 2 - px(18);
                        mark.right = mark.left + px(36);
                        round(dc, mark, px(2), p.accent, p.accent, 0);
                    }
                    SetTextColor(dc, ink);
                    SetBkMode(dc, TRANSPARENT as _);
                    r.left += px(7);
                    r.right -= px(7);
                    if selected && id >= START {
                        r.top += px(2);
                    }
                    if active && id == EXPAND {
                        let direction = if GetWindowLongPtrW(item.hwndItem, GWLP_USERDATA) != 0 {
                            1
                        } else {
                            -1
                        };
                        let x = (r.left + r.right) / 2;
                        let y = (r.top + r.bottom) / 2;
                        for dx in [-px(4), px(3)] {
                            kirizen::smooth::line(
                                dc,
                                &[
                                    (x + dx - direction * px(2), y - px(5)),
                                    (x + dx + direction * px(3), y),
                                    (x + dx - direction * px(2), y + px(5)),
                                ],
                                ink,
                                px(2),
                            );
                        }
                        return 1;
                    }
                    if active
                        && matches!(id, PAUSE_ID | END)
                        && !caption.starts_with(&wide(tr(("Close", "Закрыть"))))
                    {
                        strip::icon(dc, &mut r, id, &caption, ink, dpi);
                    }
                    DrawTextW(
                        dc,
                        caption.as_ptr(),
                        -1,
                        &mut r,
                        DT_VCENTER
                            | DT_SINGLELINE
                            | DT_END_ELLIPSIS
                            | DT_NOPREFIX
                            | if id >= START { DT_CENTER } else { 0 },
                    );
                    return 1;
                }
                WM_COMMAND => {
                    if wp >> 16 == CBN_DROPDOWN as usize && lp != 0 {
                        let combo = lp as HWND;
                        if GetParent(combo) == h {
                            SetWindowLongPtrW(
                                combo,
                                GWLP_USERDATA,
                                SendMessageW(combo, CB_GETCURSEL, 0, 0) + 1,
                            );
                        }
                    }
                    if wp >> 16 == 0 || wp >> 16 == CBN_SELCHANGE as usize {
                        PostMessageW(h, EVENT, wp & 65535, 0);
                    }
                    return 0;
                }
                WM_HOTKEY => {
                    PostMessageW(h, EVENT, wp, 0);
                    return 0;
                }
                WM_CLOSE => {
                    PostMessageW(h, EVENT, IDCANCEL as _, 0);
                    return 0;
                }
                WM_ACTIVATE => strip::activity(h, Some((wp & 0xffff) == WA_ACTIVE as usize)),
                WM_SETCURSOR if wp as HWND == h && strip::is_strip(h) && !strip::pinned() => {
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL));
                    return 1;
                }
                WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_CANCELMODE
                | WM_CAPTURECHANGED
                    if strip::is_strip(h) =>
                {
                    strip::mouse(h, msg)
                }
                WM_WINDOWPOSCHANGING if lp != 0 => {
                    // This synchronous system message lends a writable
                    // WINDOWPOS only for the duration of this callback.
                    strip::constrain(&mut *(lp as *mut WINDOWPOS));
                    return 0;
                }
                WM_DPICHANGED if strip::pinned() => return 0,
                WM_DPICHANGED => {
                    kirizen::identity::resize(h, wp as u32 & 0xffff);
                    let rect = *(lp as *const RECT);
                    SetWindowPos(
                        h,
                        null_mut(),
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER,
                    );
                    PostMessageW(h, EVENT, 300, 0);
                    return 0;
                }
                _ => {}
            }
        }
        DefWindowProcW(h, msg, wp, lp)
    }
}

// A preferred mic is a hint in the menu only. The live selection starts
// at Off even on an exact match and after every recording attempt.
fn restore_endpoint(id: &mut String, devices: &[(String, String)], mic: bool) -> (usize, bool) {
    if id.is_empty() {
        return (0, false);
    }
    if let Some(i) = devices.iter().position(|(key, _)| key == id.as_str()) {
        (if mic { 0 } else { i + 1 }, false)
    } else {
        id.clear();
        (0, true)
    }
}

fn audio_status(enabled: u8, receiving: u8, signal: u8, live: bool) -> String {
    let source = |bit: u8, name: &str, off: &str| {
        if enabled & bit == 0 {
            return off.to_owned();
        }
        if !live {
            return name.to_owned();
        }
        let state = if receiving & bit == 0 {
            tr(("no data", "нет данных"))
        } else if signal & bit == 0 {
            tr(("silent", "тишина"))
        } else {
            tr(("signal", "сигнал"))
        };
        format!("{name} · {state}")
    };
    format!(
        "{}   {}",
        source(1, tr(("System", "Звук")), tr(("S−", "Зв−"))),
        source(2, tr(("Mic", "Мик.")), tr(("M−", "Мк−")))
    )
}

fn format_hint(gif: bool) -> &'static str {
    if gif {
        tr((
            "GIF records without sound. Recording stops at the selected time limit.",
            "GIF записывается без звука. Запись остановится через выбранное время.",
        ))
    } else {
        tr((
            "Auto lets Windows choose hardware or software H.264. Review audio devices before starting.",
            "В режиме «Авто» Windows выбирает аппаратный или программный H.264. Проверьте источники звука.",
        ))
    }
}

struct Console {
    h: HWND,
    brush: HBRUSH,
    font: HFONT,
    heading: HFONT,
    panel_dpi: u32,
    desk: Desktop,
    request: Option<Request>,
    // Toolbar defaults are a draft, not permission to change recorder.ini.
    edited: [bool; 3],
    review_mic: bool,
    active_area: Option<[i32; 4]>,
    outline: Option<strip::Outline>,
    mini: bool,
    layout_tip: HWND,
    layout_labels: [Vec<u16>; 2],
    motion: bool,
    restore: Option<RECT>,
    files: bool,
    delivery_page: bool,
    session_save: Option<bool>,
    result_label: &'static str,
    store: Option<Store>,
    prefs: Preferences,
    system: Vec<(String, String)>,
    mic: Vec<(String, String)>,
}
impl Drop for Console {
    fn drop(&mut self) {
        // SAFETY: all controls are children, release their borrowed font last.
        unsafe {
            DestroyWindow(self.h);
            THEME.set(None);
            DeleteObject(self.font);
            DeleteObject(self.heading);
            DeleteObject(self.brush);
        }
    }
}
impl Console {
    fn direct(&self) -> bool {
        self.request.is_some_and(|r| r.direct)
    }

    fn child(&self, id: i32) -> HWND {
        // SAFETY: controls belong to our live window.
        unsafe { GetDlgItem(self.h, id) }
    }
    fn text(&self, id: i32, label: &str) {
        // SAFETY: system copies this terminated temporary string. Query
        // only our own control, using a bounded writable UTF-16 buffer.
        unsafe {
            let h = self.child(id);
            let next = wide(label);
            if id == STATUS {
                let mut old = [0u16; 512];
                let n = GetWindowTextW(h, old.as_mut_ptr(), old.len() as i32);
                if old.get(..=n as usize) == Some(next.as_slice()) {
                    return;
                }
            }
            SetWindowTextW(h, next.as_ptr());
        }
    }
    fn index(&self, id: i32) -> usize {
        // SAFETY: synchronous, dropdown list selections installed at creation.
        unsafe { SendMessageW(self.child(id), CB_GETCURSEL, 0, 0).max(0) as usize }
    }
    fn add(&self, id: i32, text: &str) -> Result<(), String> {
        // SAFETY: built-in controls copy captions synchronously. IDs are local to the parent.
        unsafe {
            let (class, style) = if matches!(id, 10..=DESTINATION | COPY_FILE..=OPACITY) {
                (
                    w!("COMBOBOX"),
                    WS_TABSTOP
                        | WS_VSCROLL
                        | if matches!(id, 16 | 18) { WS_HSCROLL } else { 0 }
                        | CBS_DROPDOWNLIST as u32
                        | CBS_OWNERDRAWFIXED as u32
                        | CBS_HASSTRINGS as u32,
                )
            } else if button(id) {
                (w!("BUTTON"), WS_TABSTOP | BS_OWNERDRAW as u32)
            } else if matches!(id, FOLDER | TEMPLATE) {
                (w!("EDIT"), WS_TABSTOP | ES_AUTOHSCROLL as u32)
            } else if id == STATUS {
                (w!("STATIC"), 0x0d /* SS_OWNERDRAW */)
            } else {
                (w!("STATIC"), 0x80 /* SS_NOPREFIX */)
            };
            let child = CreateWindowExW(
                0,
                class,
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                1,
                1,
                self.h,
                id as _,
                GetModuleHandleW(null_mut()),
                null_mut(),
            );
            if child.is_null()
                || (matches!(id, 10..=DESTINATION | COPY_FILE..=OPACITY)
                    && SetWindowSubclass(child, Some(combo), 1, 0) == 0)
                || (button(id) && SetWindowSubclass(child, Some(combo), 2, 0) == 0)
                || (id == STATUS && SetWindowSubclass(child, Some(combo), 4, 0) == 0)
                || (matches!(id, FOLDER | TEMPLATE)
                    && SetWindowSubclass(child, Some(combo), 3, 0) == 0)
            {
                return Err(fail());
            }
            if matches!(id, FOLDER | TEMPLATE) {
                SendMessageW(
                    child,
                    EM_SETLIMITTEXT,
                    if id == FOLDER { 4096 } else { 320 },
                    0,
                );
            }
        }
        Ok(())
    }
    fn choices(&self, id: i32, options: &[&str], index: usize) -> Result<(), String> {
        let h = self.child(id);
        // SAFETY: CBS_HASSTRINGS copies strings synchronously.
        unsafe {
            SendMessageW(h, CB_RESETCONTENT, 0, 0);
            for &s in options {
                if SendMessageW(h, CB_ADDSTRING, 0, wide(s).as_ptr() as _) < 0 {
                    return Err(fail());
                }
            }
            if SendMessageW(h, CB_SETCURSEL, index, 0) < 0 {
                return Err(fail());
            }
        }
        Ok(())
    }
    fn layout(&mut self) -> Result<(), String> {
        // SAFETY: all positions are DPI-scaled bounded design units. WM_SETFONT
        // borrows the new font until replacement or window teardown.
        unsafe {
            let dpi = GetDpiForWindow(self.h);
            self.panel_dpi = work_area(self.h).map_or(dpi, |area| {
                let mut frame = RECT::default();
                AdjustWindowRectExForDpi(&mut frame, STYLE, 0, 0, dpi);
                fit_dpi(
                    dpi,
                    area.right - area.left - (frame.right - frame.left),
                    area.bottom - area.top - (frame.bottom - frame.top),
                )
            });
            PANEL_DPI.set(self.panel_dpi);
            let make_font = |size, weight| {
                CreateFontW(
                    -scale(size, self.panel_dpi),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    CLEARTYPE_QUALITY as _,
                    0,
                    w!("Segoe UI"),
                )
            };
            let font = make_font(15, 400);
            if font.is_null() {
                return Err(fail());
            }
            let heading = make_font(18, 600);
            if heading.is_null() {
                DeleteObject(font);
                return Err(fail());
            }
            for id in (10..=DESTINATION)
                .chain([FOLDER, TEMPLATE])
                .chain(50..=64)
                .chain([66, 67])
                .chain(START..=DELIVERY)
                .chain([EXPAND])
                .chain(BROWSE..=STORAGE)
                .chain(COPY_FILE..=OPACITY)
                .chain(80..=85)
            {
                SendMessageW(self.child(id), WM_SETFONT, font as _, 1);
            }
            for id in 70..=75 {
                SendMessageW(self.child(id), WM_SETFONT, heading as _, 1);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
                DeleteObject(self.heading);
            }
            self.font = font;
            self.heading = heading;
        }
        Ok(())
    }

    fn folder_action(&self, id: i32) -> Result<(), String> {
        use windows_sys::Win32::UI::Shell::*;
        let folder_error = || {
            tr((
                "Cannot open this folder. Choose an existing writable local directory.",
                "Не удалось открыть папку. Выберите доступную для записи локальную папку.",
            ))
            .to_owned()
        };
        if id == STORAGE {
            let (path, count, bytes) = crate::delivery::usage().map_err(|_| {
                tr((
                    "Cannot inspect temporary recordings.",
                    "Не удалось проверить временные записи.",
                ))
            })?;
            let label = tr(("Temporary recordings", "Временные записи"));
            let question = tr((
                "Delete eligible copies now? Active, changed and undelivered files are kept.",
                "Удалить доступные копии? Активные, изменённые и недоставленные файлы останутся.",
            ));
            let prompt = wide(&format!(
                "{}\n{count} · {:.2} MiB\n\n{question}",
                path.display(),
                bytes as f64 / 1048576.0
            ));
            // SAFETY: owner and both strings remain valid for the modal call.
            if unsafe {
                MessageBoxW(
                    self.h,
                    prompt.as_ptr(),
                    wide(label).as_ptr(),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                )
            } == IDYES
                && !crate::delivery::uninstall()
            {
                return Err(tr(("Some files remain. Active, busy, changed or undelivered recordings are protected.","Часть файлов осталась. Активные, занятые, изменённые или недоставленные записи защищены.")).into());
            }
            return Ok(());
        }
        let mut buf = [0u16; 4097];
        if id == BROWSE {
            let info = BROWSEINFOW {
                hwndOwner: self.h,
                ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
                ..Default::default()
            };
            // SAFETY: dialog runs on the UI STA, buffer exceeds MAX_PATH,
            // and the sole shell allocation is freed after conversion.
            unsafe {
                let item = SHBrowseForFolderW(&info);
                if item.is_null() {
                    return Ok(());
                }
                let ok = SHGetPathFromIDListW(item, buf.as_mut_ptr());
                windows::Win32::System::Com::CoTaskMemFree(Some(item.cast()));
                if ok == 0 {
                    return Err(folder_error());
                }
                SetWindowTextW(self.child(FOLDER), buf.as_ptr());
            }
            return Ok(());
        }
        // SAFETY: bounded read from the live path edit.
        let len = unsafe { GetWindowTextW(self.child(FOLDER), buf.as_mut_ptr(), buf.len() as i32) };
        let dir = if len == 0 {
            destination::videos()?
        } else {
            std::path::PathBuf::from(
                String::from_utf16(&buf[..len as usize]).map_err(|_| folder_error())?,
            )
        };
        let _pins = kirizen::export::recording_directory(&dir.join("Recording.mp4"), false)
            .map_err(|_| folder_error())?;
        let path = wide(dir.to_str().ok_or_else(folder_error)?);
        // SAFETY: validated local directory, no user-controlled arguments or verb.
        unsafe {
            let hr = ShellExecuteW(
                self.h,
                w!("open"),
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            ) as isize;
            if hr <= 32 {
                return Err(folder_error());
            }
        }
        Ok(())
    }

    fn output(&mut self) -> Result<(), String> {
        // SAFETY: the two edit controls are UI-thread children with a bounded
        // input limit. Reject invalid UTF-16 instead of redirecting a path.
        let value = |id| unsafe {
            let mut field = [0; 4097];
            let n = GetWindowTextW(self.child(id), field.as_mut_ptr(), field.len() as i32);
            String::from_utf16(&field[..n as usize]).ok()
        };
        let fields = (value(FOLDER), value(TEMPLATE));
        let mut next = self.prefs.clone();
        next.manual = self.index(DESTINATION) == 1;
        next.copy = self.index(COPY_FILE) == 1;
        let default_save = self.index(AUTO_SAVE) == 1;
        let remember = self.index(REMEMBER) == 1;
        if default_save != next.autosave || remember != next.remember {
            next.last = default_save;
            self.session_save = None;
        }
        next.autosave = default_save;
        next.remember = remember;
        next.indicator = self.index(OUTLINE) == 1;
        next.panel = self.index(PANEL);
        next.opacity = ALPHAS[self.index(OPACITY)];
        if !next.safe_controls() {
            return Err(tr((
                "Hidden controls require an outline and both pause and stop shortcuts.",
                "Для скрытой панели включите рамку и назначьте клавиши паузы и остановки.",
            ))
            .into());
        }
        if let (Some(folder), Some(template)) = fields {
            next.directory = folder;
            next.template = template;
            if next.valid_output() {
                self.prefs = next;
                return Ok(());
            }
        }
        Err(tr((
            "Check the local folder path and filename template. Leave the folder blank to use Videos.",
            "Проверьте путь к локальной папке и шаблон имени. Для сохранения в «Видео» оставьте папку пустой.",
        )).into())
    }
    fn snapshot(&mut self) {
        // The format control may already show the new value while controls
        // 12–15 still contain the previous format's choices.
        let video = [
            self.index(12),
            self.index(13),
            self.index(14),
            self.index(15),
        ];
        if self.prefs.format == 1 {
            self.prefs.gif = video;
        } else {
            self.prefs.mp4 = video;
        }
        self.prefs.format = self.index(11);
        self.prefs.cursor = self.index(20);
        self.prefs.countdown = self.index(21);
        self.prefs.pause = self.index(22);
        self.prefs.stop = self.index(23);
        self.prefs.gain = [self.index(17), self.index(19)];
        self.prefs.system = self.endpoint(16, &self.system).unwrap_or_default();
        if let Some(mic) = self.endpoint(18, &self.mic) {
            self.prefs.preferred_mic = mic;
        }
    }

    fn endpoint(&self, id: i32, devices: &[(String, String)]) -> Option<String> {
        let index = self.index(id).checked_sub(1)?;
        devices.get(index).map(|(key, _)| key.clone())
    }

    fn persist(&mut self) {
        if let Some(store) = &self.store
            && store.restore_conflicting_shortcuts(&mut self.prefs)
        {
            kirizen::notice::show(
                tr((
                    "Pause and stop use the same shortcut. The previous shortcuts will be kept.",
                    "Для паузы и остановки выбрано одно сочетание клавиш. Прежние сочетания сохранятся.",
                )),
                MB_ICONWARNING,
            );
        }
        let mut next = self.prefs.clone();
        if let Some(store) = &self.store {
            let saved = store.preferences();
            if self.request.is_some() && !self.edited[0] {
                next.format = saved.format;
            }
            // Removing a USB device must not forget a saved ID on the next
            // unrelated preference edit. Only a source selection changes it.
            if !self.edited[1] {
                next.system = saved.system;
            }
            if !self.edited[2] {
                next.preferred_mic = saved.preferred_mic;
            }
        }
        if let Some(store) = &mut self.store
            && store.save(&next).is_err()
        {
            self.store = None;
            kirizen::notice::show(
                tr((
                    "Recording settings could not be saved. Check recorder.ini and reopen the recorder.",
                    "Не удалось сохранить параметры записи. Проверьте recorder.ini и заново откройте окно записи.",
                )),
                MB_ICONWARNING,
            );
        }
    }

    fn audio_choices(
        &self,
        id: i32,
        devices: &[(String, String)],
        selected: usize,
    ) -> Result<(), String> {
        let mut names = vec![if devices.is_empty() {
            tr(("Unavailable", "Недоступно")).to_owned()
        } else {
            tr(("Off", "Выкл.")).to_owned()
        }];
        for (i, (key, name)) in devices.iter().enumerate() {
            let name = if devices
                .iter()
                .any(|(other, label)| other != key && name == label)
            {
                format!("#{} · {name}", i + 1)
            } else {
                name.clone()
            };
            if id == 18 && key == &self.prefs.preferred_mic {
                names.push(format!("{} · {name}", tr(("Preferred", "Выбран ранее"))));
            } else {
                names.push(name);
            }
        }
        self.choices(
            id,
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
            selected,
        )
    }

    fn restore_audio(&mut self) -> Result<Option<&'static str>, String> {
        let (playback, lost_playback) =
            restore_endpoint(&mut self.prefs.system, &self.system, false);
        let (mic, lost_mic) = restore_endpoint(&mut self.prefs.preferred_mic, &self.mic, true);
        self.audio_choices(16, &self.system, playback)?;
        self.audio_choices(18, &self.mic, mic)?;
        Ok(match (lost_playback, lost_mic) {
            (true, true) => Some(tr((
                "Saved audio devices unavailable. Both inputs are off.",
                "Сохранённые аудиоустройства недоступны. Оба источника выключены.",
            ))),
            (true, false) => Some(tr((
                "Saved playback device unavailable. System audio is off.",
                "Устройство воспроизведения недоступно. Системный звук выключен.",
            ))),
            (false, true) => Some(tr((
                "Preferred microphone unavailable. Microphone is off.",
                "Выбранный ранее микрофон недоступен. Микрофон выключен.",
            ))),
            (false, false) => None,
        })
    }

    fn format(&mut self) -> Result<(), String> {
        let gif = self.prefs.format == 1;
        if gif {
            let [fps, size, palette, duration] = self.prefs.gif;
            self.choices(12, &["5 FPS", "10 FPS", "15 FPS"], fps)?;
            self.choices(13, &["360p", "480p", "720p"], size)?;
            self.choices(
                14,
                &[
                    tr(("Fast palette", "Быстрая палитра")),
                    tr(("Fine palette", "Точная палитра")),
                ],
                palette,
            )?;
            self.choices(
                15,
                &[
                    tr(("5 s", "5 с")),
                    tr(("10 s", "10 с")),
                    tr(("20 s", "20 с")),
                    tr(("30 s", "30 с")),
                ],
                duration,
            )?;
        } else {
            let [fps, size, bitrate, encoder] = self.prefs.mp4;
            self.choices(12, &["30 FPS", "60 FPS"], fps)?;
            self.choices(
                13,
                &[
                    "720p",
                    "1080p",
                    tr(("Source · ≤ 4096 × 2160", "Исходное · ≤ 4096 × 2160")),
                ],
                size,
            )?;
            self.choices(
                14,
                &[
                    tr(("4 Mbps", "4 Мбит/с")),
                    tr(("8 Mbps", "8 Мбит/с")),
                    tr(("16 Mbps", "16 Мбит/с")),
                    tr(("32 Mbps", "32 Мбит/с")),
                ],
                bitrate,
            )?;
            self.choices(
                15,
                &[
                    tr(("Auto · H.264", "Авто · H.264")),
                    tr(("Software · H.264", "Программный · H.264")),
                ],
                encoder,
            )?;
        }
        self.text(
            54,
            if gif {
                tr(("Palette", "Палитра"))
            } else {
                tr(("Video bitrate", "Битрейт видео"))
            },
        );
        self.text(
            55,
            if gif {
                tr(("Time limit", "Длительность"))
            } else {
                tr(("Encoder", "Кодировщик"))
            },
        );
        self.compact(false);
        self.enable(false);
        // Refresh on both draft restore and a live format switch. Leave the
        // persistent configuration warning intact when saving is unavailable.
        if self.store.is_some() {
            self.text(STATUS, format_hint(gif));
        }
        Ok(())
    }
    fn enable(&self, active: bool) {
        let gif = self.prefs.format == 1;
        // SAFETY: these are existing local controls only.
        unsafe {
            for id in 10..=DESTINATION {
                EnableWindow(
                    self.child(id),
                    (!active && (!gif || !(16..20).contains(&id))) as i32,
                );
            }
            for id in [
                FOLDER,
                TEMPLATE,
                MEDIA,
                FILES,
                APPLY,
                DELIVERY,
                BROWSE,
                OPEN_FOLDER,
                STORAGE,
            ]
            .into_iter()
            .chain(COPY_FILE..=OPACITY)
            {
                EnableWindow(self.child(id), (!active) as _);
            }
            EnableWindow(
                self.child(OPACITY),
                (!active && self.index(PANEL) == 0) as i32,
            );
            EnableWindow(self.child(START), (!active) as i32);
            EnableWindow(self.child(PAUSE_ID), active as _);
            EnableWindow(self.child(END), active as _);
        }
    }

    fn init(&mut self) -> Result<(), String> {
        let area = self.request.and_then(|r| r.rect);
        // Resolve an explicit toolbar source to the stored endpoint or,
        // only in the absence of a preference, the Windows multimedia default.
        // No endpoint is activated here. A missing ID is not substituted.
        let mut requested_mic = None;
        if let Some(r) = self.request {
            self.prefs.format = usize::from(r.gif);
            if !r.system {
                self.prefs.system.clear();
            } else if self.prefs.system.is_empty() {
                self.prefs.system = audio::default_id(false).unwrap_or_default();
            }
            if r.mic {
                requested_mic = if self.prefs.preferred_mic.is_empty() {
                    audio::default_id(true)
                } else {
                    Some(self.prefs.preferred_mic.clone())
                };
            }
        }
        self.add(MEDIA, tr(("Video and audio", "Видео и звук")))?;
        self.add(FILES, tr(("Files and shortcuts", "Файлы и клавиши")))?;
        self.add(DELIVERY, tr(("Delivery and panel", "Результат и панель")))?;
        for (i, key) in [
            ("Capture area", "Область записи"),
            ("Format", "Формат"),
            ("Frame rate", "Частота кадров"),
            ("Resolution limit", "Максимальное разрешение"),
            ("Video bitrate", "Битрейт видео"),
            ("Encoder", "Кодировщик"),
            ("System audio", "Системный звук"),
            ("Playback gain", "Громкость звука"),
            (
                "Microphone · this recording only",
                "Микрофон · на одну запись",
            ),
            ("Microphone gain", "Громкость микрофона"),
            ("Cursor", "Курсор"),
            ("Countdown", "Обратный отсчёт"),
            ("Pause / Resume", "Пауза / Продолжить"),
            ("Stop", "Стоп"),
        ]
        .into_iter()
        .enumerate()
        {
            match i {
                0 => self.add(70, tr(("Video", "Видео")))?,
                6 => self.add(71, tr(("Audio", "Звук")))?,
                10 => {
                    self.add(73, tr(("Recording files", "Файлы записи")))?;
                    self.add(64, tr(("When saving to a file", "При сохранении в файл")))?;
                    self.add(DESTINATION, "")?;
                    self.choices(
                        DESTINATION,
                        &[
                            tr(("Automatically", "Автоматически")),
                            tr((
                                "Ask for a file before recording",
                                "Спрашивать перед записью",
                            )),
                        ],
                        self.prefs.manual as usize,
                    )?;
                    self.add(
                        66,
                        tr((
                            r"Local folder · leave blank for Videos\Kirizen",
                            r"Локальная папка · по умолчанию Видео\Kirizen",
                        )),
                    )?;
                    self.add(FOLDER, &self.prefs.directory)?;
                    self.add(BROWSE, tr(("Browse…", "Обзор…")))?;
                    self.add(OPEN_FOLDER, tr(("Open folder", "Открыть")))?;
                    self.add(STORAGE, tr(("Temporary files…", "Временные файлы…")))?;
                    if let Ok(root) = destination::videos_root() {
                        let cue = wide(&root.join("Kirizen").to_string_lossy());
                        // SAFETY: edit copies the terminated cue on the UI thread.
                        unsafe {
                            SendMessageW(
                                self.child(FOLDER),
                                windows_sys::Win32::UI::Controls::EM_SETCUEBANNER,
                                1,
                                cue.as_ptr() as _,
                            );
                        }
                    }
                    self.add(
                        67,
                        tr((
                            "Filename template · {date} {time} {seq} {mode} {width} {height}",
                            "Шаблон имени · {date} {time} {seq} {mode} {width} {height}",
                        )),
                    )?;
                    self.add(TEMPLATE, &self.prefs.template)?;
                    self.add(72, tr(("Controls", "Управление")))?;
                }
                _ => {}
            }
            self.add(50 + i as i32, tr(key))?;
            self.add(10 + i as i32, "")?;
        }
        self.add(74, tr(("Completed recordings", "Готовые записи")))?;
        self.add(75, tr(("During recording", "Во время записи")))?;
        let toggle = [tr(("Off", "Выкл.")), tr(("On", "Вкл."))];
        for (id, label, value) in [
            (
                COPY_FILE,
                ("Copy file to clipboard", "Копировать файл в буфер обмена"),
                self.prefs.copy,
            ),
            (
                AUTO_SAVE,
                ("Auto-save by default", "Автосохранение по умолчанию"),
                self.prefs.autosave,
            ),
            (
                REMEMBER,
                ("Remember auto-save", "Запоминать автосохранение"),
                self.prefs.remember,
            ),
            (
                OUTLINE,
                ("Show recording outline", "Показывать рамку записи"),
                self.prefs.indicator,
            ),
        ] {
            self.add(id + 52, tr(label))?;
            self.add(id, "")?;
            self.choices(id, &toggle, usize::from(value))?;
        }
        self.add(84, tr(("Recording controls", "Панель записи")))?;
        self.add(PANEL, "")?;
        self.choices(
            PANEL,
            &[
                tr(("Adaptive", "Адаптивная")),
                tr(("Always visible", "Всегда видна")),
                tr(("Compact", "Компактная")),
                tr(("Hidden · hotkeys", "Скрытая · горячие клавиши")),
            ],
            self.prefs.panel,
        )?;
        self.add(85, tr(("Idle opacity", "Непрозрачность в покое")))?;
        self.add(OPACITY, "")?;
        self.choices(
            OPACITY,
            &["35%", "40%", "45%", "50%", "60%"],
            ALPHAS
                .iter()
                .position(|v| *v == self.prefs.opacity)
                .unwrap_or(1),
        )?;
        self.add(APPLY, tr(("Save and close", "Сохранить и закрыть")))?;
        self.add(START, tr(("Start recording", "Начать запись")))?;
        self.add(PAUSE_ID, tr(("Pause", "Пауза")))?;
        self.add(END, tr(("Stop", "Стоп")))?;
        self.add(EXPAND, tr(LAYOUT_LABELS[0]))?;
        self.layout_tip = strip::layout_tip(self.h, self.child(EXPAND));
        self.add(STATUS, "")?;
        let mut labels = vec![
            tr(("Drag a region…", "Выбрать область…")).to_owned(),
            tr(("Entire desktop", "Весь рабочий стол")).into(),
        ];
        for (i, o) in self.desk.outputs().iter().enumerate() {
            let [l, t, r, b] = o.bounds;
            labels.push(format!(
                "{} {} · {}×{} ({l}, {t})",
                tr(("Monitor", "Экран")),
                i + 1,
                r - l,
                b - t
            ));
        }
        let selected = if let Some(rect @ [l, t, r, b]) = area {
            if let Some(index) = self.desk.outputs().iter().position(|o| o.bounds == rect) {
                index + 2
            } else {
                labels.push(format!(
                    "{} · {}×{} ({l}, {t})",
                    tr(("Region", "Область")),
                    r - l,
                    b - t
                ));
                labels.len() - 1
            }
        } else {
            0
        };
        self.choices(
            10,
            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
            selected,
        )?;
        self.choices(11, &["MP4 · H.264", "GIF"], self.prefs.format)?;
        let unavailable = self.restore_audio()?;
        if let Some(id) = requested_mic
            && let Some(index) = self.mic.iter().position(|(key, _)| *key == id)
        {
            self.audio_choices(18, &self.mic, index + 1)?;
        }
        for (id, gain) in [(17, self.prefs.gain[0]), (19, self.prefs.gain[1])] {
            self.choices(id, &["25%", "50%", "75%", "100%"], gain)?;
        }
        self.choices(
            20,
            &[
                tr(("Include pointer", "С указателем")),
                tr(("Exclude if supported", "Без указателя, если возможно")),
            ],
            self.prefs.cursor,
        )?;
        self.choices(
            21,
            &[tr(("0 s", "0 с")), tr(("3 s", "3 с")), tr(("5 s", "5 с"))],
            self.prefs.countdown,
        )?;
        for (id, chord) in [(22, self.prefs.pause), (23, self.prefs.stop)] {
            self.choices(
                id,
                &[
                    tr(("Off", "Выкл.")),
                    "Ctrl + Alt + F6",
                    "Ctrl + Alt + F7",
                    "Ctrl + Alt + F10",
                    "Ctrl + Alt + F11",
                ],
                chord,
            )?;
        }
        self.layout()?;
        self.format()?;
        if self.store.is_none() {
            self.text(STATUS, tr((
                "Cannot read recorder.ini. Using defaults without saving changes.",
                "Не удалось прочитать recorder.ini. Используются исходные настройки без сохранения изменений.",
            )));
        } else if self.missing_audio() {
            self.text(STATUS, tr((
                "A requested audio device is unavailable. Check the audio choices before starting.",
                "Запрошенное аудиоустройство недоступно. Проверьте источники звука перед записью.",
            )));
        } else if let Some(message) = unavailable {
            self.text(STATUS, message);
        }
        Ok(())
    }
    fn missing_audio(&self) -> bool {
        self.request.is_some_and(|r| {
            self.index(11) == 0
                && (r.system && !self.edited[1] && self.index(16) == 0
                    || self.review_mic && !self.edited[2] && self.index(18) == 0)
        })
    }

    fn plan(&mut self) -> Result<Option<Plan>, String> {
        if let Some(store) = &mut self.store {
            store.ensure_profile().map_err(|_| {
                tr((
                    "Cannot save recorder.ini. Check the recording profile.",
                    "Не удалось сохранить recorder.ini. Проверьте профиль записи.",
                ))
                .to_owned()
            })?;
        }
        self.snapshot();
        // Keep the live choice visible while picking a file, then consume
        // it once, even when a dialog is canceled or the start fails.
        let result = self.output().and_then(|()| self.choose_destination());
        self.review_mic = false;
        if self.index(18) != 0 {
            self.audio_choices(18, &self.mic, 0)?;
        }
        result
    }

    fn save_enabled(&self) -> bool {
        self.session_save
            .unwrap_or_else(|| self.prefs.effective_save())
    }

    #[cfg(not(all(test, feature = "timing")))]
    fn temporary(&self) -> bool {
        self.prefs.copy && !self.save_enabled()
    }

    fn choose_destination(&self) -> Result<Option<Plan>, String> {
        if self.prefs.shortcut_conflict() {
            return Err(tr((
                "Choose different pause and stop shortcuts.",
                "Выберите разные сочетания клавиш для паузы и остановки.",
            ))
            .into());
        }
        // Consent comes only from the current dropdown, never preferred_mic.
        let system = self.endpoint(16, &self.system);
        let mic = self.endpoint(18, &self.mic);
        if self.missing_audio()
            && !kirizen::notice::confirm(
                tr((
                    "A requested audio device is unavailable. Continue without that source?",
                    "Запрошенное аудиоустройство недоступно. Продолжить без этого источника?",
                )),
                tr(("Missing audio source", "Источник звука недоступен")),
                tr(("Continue", "Продолжить")),
                tr(("Cancel", "Отмена")),
            )
        {
            return Ok(None);
        }
        // A command line cannot grant microphone access. Ask on this one
        // request even if it matches the previously preferred microphone.
        if self.review_mic
            && mic.is_some()
            && self.index(11) == 0
            && !kirizen::notice::confirm(
                tr((
                    "Use the selected microphone for this recording?",
                    "Использовать выбранный микрофон для этой записи?",
                )),
                tr(("Microphone access", "Доступ к микрофону")),
                tr(("Use microphone", "Включить")),
                tr(("Cancel", "Отмена")),
            )
        {
            return Ok(None);
        }
        let desk = discover().map_err(|_| fail())?;
        if self.desk != desk {
            return Err(tr((
                "Displays changed. Reopen recorder.",
                "Экраны изменились. Откройте запись заново.",
            ))
            .into());
        }
        let rect = match self.index(10) {
            0 => {
                // SAFETY: parent hidden only during the synchronous region picker.
                unsafe {
                    ShowWindow(self.h, SW_HIDE);
                }
                let picked = select::pick(&desk);
                // SAFETY: the parent remains alive until this event loop exits.
                unsafe {
                    ShowWindow(self.h, SW_SHOW);
                    SetForegroundWindow(self.h);
                }
                let Some(r) = picked? else { return Ok(None) };
                r
            }
            1 => {
                let (x, y) = desk.origin();
                [
                    x,
                    y,
                    x + desk.layout().width() as i32,
                    y + desk.layout().height() as i32,
                ]
            }
            i => desk
                .outputs()
                .get(i - 2)
                .map(|o| o.bounds)
                .or_else(|| self.request.and_then(|r| r.rect))
                .ok_or_else(fail)?,
        };
        let gif = self.index(11) == 1;
        let fps = if gif {
            [5, 10, 15][self.index(12)]
        } else {
            [30, 60][self.index(12)]
        };
        let limit = if gif {
            [360, 480, 720]
        } else {
            [720, 1080, 2160]
        }[self.index(13)];
        let (width, height) = engine::size(rect, limit, gif)?;
        #[cfg(all(test, feature = "timing"))]
        let path = {
            let output = std::env::var_os("KIRIZEN_RECORD_PATH").ok_or_else(fail)?;
            let (x, y) = desk.origin();
            let target = std::env::current_exe()
                .map_err(|_| fail())?
                .with_file_name("fixture.gif");
            if output != target.as_os_str()
                || target.exists()
                || !gif
                || (width, height, fps) != (480, 272, 10)
                || rect != [x, y, x + 480, y + 272]
                || self.index(20) != 1
                || system.is_some()
                || mic.is_some()
                || self.prefs.pause != 0
                || self.prefs.stop != 0
            {
                return Err(fail());
            }
            target
        };
        #[cfg(not(all(test, feature = "timing")))]
        let path = if self.temporary() {
            crate::delivery::temporary(gif)?
        } else {
            let mut output = self.prefs.clone();
            output.manual |= !self.save_enabled();
            let Some(path) = destination::choose(self.h, &output, (width, height), gif)? else {
                return Ok(None);
            };
            path
        };
        let source = |id, endpoint: Option<String>| {
            if gif {
                None
            } else {
                endpoint.map(|key| (key, 25 * (self.index(id + 1) + 1) as u8))
            }
        };
        Ok(Some(Plan {
            desktop: desk,
            rect,
            width,
            height,
            gif,
            fps,
            bitrate: 4_000_000 << self.index(14),
            hardware: self.index(15) == 0,
            palette: self.index(14) == 1,
            seconds: if gif {
                [5, 10, 20, 30][self.index(15)]
            } else {
                7200
            },
            cursor: self.index(20) == 0,
            system: source(16, system),
            mic: source(18, mic),
            path,
            #[cfg(all(feature = "timing", test))]
            pattern: false,
            #[cfg(test)]
            check_scene: true,
        }))
    }
    fn compact(&mut self, active: bool) {
        // SAFETY: private HWND and control IDs, scaled once at the current DPI.
        // While recording keep the indicator and commands visible above normal windows.
        unsafe {
            let dpi = GetDpiForWindow(self.h);
            let px = |v| scale(v, self.panel_dpi);
            let mini = active && self.mini;
            let gif = self.prefs.format == 1;
            let height = HEIGHT
                - if gif && !self.files && !self.delivery_page {
                    AUDIO_HEIGHT
                } else {
                    0
                };
            let mut r = RECT {
                left: 0,
                top: 0,
                right: px(if mini {
                    strip::MINI_WIDTH
                } else if active {
                    strip::WIDTH
                } else {
                    WIDTH
                }),
                bottom: px(if mini {
                    strip::MINI_HEIGHT
                } else if active {
                    strip::HEIGHT
                } else {
                    height
                }),
            };
            if !active {
                AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi);
            }
            let place = |id, x, y: Option<i32>, w, h| {
                let control = self.child(id);
                if let Some(y) = y {
                    MoveWindow(control, px(x), px(y), px(w), px(h), 1);
                    ShowWindow(control, SW_SHOW);
                } else {
                    ShowWindow(control, SW_HIDE);
                }
            };
            SetWindowLongPtrW(
                self.h,
                GWLP_USERDATA,
                if self.delivery_page {
                    2
                } else {
                    self.files as isize
                },
            );
            let visible = |y| (!active).then_some(y);
            let files = |y| (self.files && !active).then_some(y);
            let top = |i| field_top(i, gif, self.files).filter(|_| !active && !self.delivery_page);
            let combo = |id, x, y: Option<i32>, w| {
                let h = self.child(id);
                place(id, x, y.map(|v| v + 22), w, 286);
                if y.is_some() {
                    SendMessageW(h, CB_SETITEMHEIGHT, usize::MAX, px(27) as _);
                    SendMessageW(h, CB_SETITEMHEIGHT, 0, px(35) as _);
                    if matches!(id, 16 | 18) {
                        // Give endpoints the available popup width and retain
                        // horizontal keyboard/scroll access beyond that limit.
                        let dc = GetDC(h);
                        if !dc.is_null() {
                            let old = SelectObject(dc, self.font);
                            let mut extent = px(w);
                            let mut text = [0; 4096];
                            for item in 0..SendMessageW(h, CB_GETCOUNT, 0, 0).max(0) as usize {
                                let len = SendMessageW(h, CB_GETLBTEXTLEN, item, 0) as usize;
                                if len < text.len() {
                                    SendMessageW(h, CB_GETLBTEXT, item, text.as_mut_ptr() as isize);
                                    let mut size = SIZE::default();
                                    if GetTextExtentPoint32W(
                                        dc,
                                        text.as_ptr(),
                                        len as i32,
                                        &mut size,
                                    ) != 0
                                    {
                                        extent = extent.max(size.cx + px(42));
                                    }
                                }
                            }
                            SelectObject(dc, old);
                            ReleaseDC(h, dc);
                            SendMessageW(
                                h,
                                CB_SETDROPPEDWIDTH,
                                extent.min(px(WIDTH - 44)) as usize,
                                0,
                            );
                            SendMessageW(h, CB_SETHORIZONTALEXTENT, extent as usize, 0);
                        }
                    }
                }
            };
            place(MEDIA, 22, visible(14), 168, 36);
            place(FILES, 196, visible(14), 192, 36);
            place(DELIVERY, 394, visible(14), 214, 36);
            let delivery = |y| (self.delivery_page && !active).then_some(y);
            place(STORAGE, 358, delivery(181), 318, 36);
            place(74, 22, delivery(62), 400, 24);
            place(75, 22, delivery(230), 400, 24);
            for (id, x, y, w) in [
                (COPY_FILE, 22, 94, 318),
                (AUTO_SAVE, 358, 94, 318),
                (REMEMBER, 22, 161, 318),
                (OUTLINE, 22, 262, 318),
                (PANEL, 22, 329, 318),
                (OPACITY, 358, 329, 318),
            ] {
                place(id + 52, x, delivery(y), w, 21);
                combo(id, x, delivery(y), w);
            }
            EnableWindow(
                self.child(OPACITY),
                (!active && self.index(PANEL) == 0) as i32,
            );
            for (id, first) in [(70, 0), (71, 6), (72, 10)] {
                place(id, 22, top(first).map(|y| y - 28), 400, 24);
            }
            place(73, 22, files(62), 400, 24);
            for i in 0..14 {
                let (x, w) = match i {
                    6 | 8 => (22, 450),
                    7 | 9 => (488, 188),
                    _ => (22 + (i % 2) * 336, 318),
                };
                let y = top(i);
                place(50 + i, x, y, w, 21);
                combo(10 + i, x, y, w);
            }
            place(64, 22, files(90), WIDTH - 44, 21);
            combo(DESTINATION, 22, files(90), WIDTH - 44);
            for (id, y) in [(FOLDER, 153), (TEMPLATE, 216)] {
                place(id + 40, 22, files(y), WIDTH - 44, 21);
                place(
                    id,
                    32,
                    files(y + 28),
                    if id == FOLDER { 350 } else { WIDTH - 64 },
                    20,
                );
            }
            place(BROWSE, 402, files(174), 122, 34);
            place(OPEN_FOLDER, 532, files(174), 144, 34);
            let buttons = height - 52;
            place(APPLY, 284, visible(buttons), 198, 36);
            place(START, 492, visible(buttons), 184, 36);
            place(PAUSE_ID, 302, (active && !mini).then_some(15), 128, 38);
            place(END, 438, (active && !mini).then_some(15), 94, 38);
            if active {
                use windows_sys::Win32::UI::Controls::{
                    TTF_IDISHWND, TTM_POP, TTM_UPDATETIPTEXTW, TTTOOLINFOW,
                };
                let button = self.child(EXPAND);
                SetWindowLongPtrW(button, GWLP_USERDATA, mini as isize);
                self.text(EXPAND, tr(LAYOUT_LABELS[mini as usize]));
                if !self.layout_tip.is_null() {
                    // SAFETY: both immutable text buffers live until after
                    // the owning recorder window and popup are destroyed.
                    let info = TTTOOLINFOW {
                        cbSize: std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32,
                        uFlags: TTF_IDISHWND,
                        hwnd: self.h,
                        uId: button as usize,
                        lpszText: self.layout_labels[mini as usize].as_ptr().cast_mut(),
                        ..Default::default()
                    };
                    SendMessageW(self.layout_tip, TTM_POP, 0, 0);
                    SendMessageW(
                        self.layout_tip,
                        TTM_UPDATETIPTEXTW,
                        0,
                        std::ptr::from_ref(&info) as isize,
                    );
                }
            }
            place(
                EXPAND,
                if mini { 102 } else { 258 },
                active.then_some(if mini { 7 } else { 16 }),
                36,
                36,
            );
            if mini {
                place(STATUS, 12, Some(12), 86, 26);
            } else if active {
                place(STATUS, 14, Some(9), 236, 50);
            } else {
                place(STATUS, 22, Some(height - FOOTER), WIDTH - 44, 40);
            }
            // The smaller strip or GIF panel may have been moved against
            // a screen edge. Keep Start reachable after expanding again.
            let width = r.right - r.left;
            let height = r.bottom - r.top;
            let mut pos = RECT::default();
            let mut flags = SWP_NOACTIVATE | SWP_NOMOVE;
            if GetWindowRect(self.h, &mut pos) != 0 {
                if active
                    && self.restore.is_none()
                    && let Some(rect) = self.active_area
                {
                    self.restore = Some(pos);
                    if let Some((x, y)) =
                        strip::initial(self.prefs.position, rect, width, height, px(16))
                    {
                        (pos.left, pos.top) = (x, y);
                    }
                } else if !active && let Some(old) = self.restore.take() {
                    pos = old;
                }
                // A manual drag, saved origin or restored advanced form can
                // be on a different monitor than the window before resizing.
                let monitor = MonitorFromPoint(
                    POINT {
                        x: pos.left,
                        y: pos.top,
                    },
                    MONITOR_DEFAULTTONEAREST,
                );
                if let Some(area) = strip::area(monitor) {
                    (pos.left, pos.top) = strip::clamp(area, (pos.left, pos.top), width, height);
                    flags = SWP_NOACTIVATE;
                }
            }
            if active || strip::is_strip(self.h) {
                strip::frame(self.h, active, width, height, px(14));
                flags |= SWP_FRAMECHANGED;
            }
            SetWindowPos(
                self.h,
                if active { HWND_TOPMOST } else { HWND_NOTOPMOST },
                pos.left,
                pos.top,
                width,
                height,
                flags,
            );
            InvalidateRect(self.h, null_mut(), 1);
        }
    }
    fn disarm(&mut self) {
        self.outline = None;
        if let Some(pos) = strip::finish(self.h, self.direct()) {
            self.prefs.position = Some(pos);
            if let Some(store) = &mut self.store {
                // Adopt only an intentional drag. Direct controls can contain
                // one-session media choices or device permissions.
                let mut next = store.preferences();
                next.position = Some(pos);
                let _ = store.save(&next);
            }
        }
        if self.mini {
            self.mini = false;
            if self.direct() {
                self.compact(true);
            }
        }
        // SAFETY: unregister only IDs on this thread's recorder window.
        unsafe {
            for id in [PAUSE_ID, END] {
                UnregisterHotKey(self.h, id);
            }
            KillTimer(self.h, 1);
            ShowWindow(self.child(EXPAND), SW_HIDE);
            // The success receipt can overlap an immediately repeated recording.
            // Keep it excluded until its own HWND is destroyed.
            if !self.direct() {
                SetWindowDisplayAffinity(self.h, WDA_NONE);
            }
            if self.active_area.is_some() && self.prefs.panel == 3 {
                ShowWindow(self.h, SW_SHOWNOACTIVATE);
            }
        }
        self.active_area = None;
        if self.direct() {
            return;
        }
        self.compact(false);
        self.text(PAUSE_ID, tr(("Pause", "Пауза")));
        self.enable(false);
        // SAFETY: restore keyboard navigation only while we own foreground.
        unsafe {
            if GetForegroundWindow() == self.h {
                SetFocus(self.child(START));
            }
        }
    }

    // Only the joined encoder's success path can export or notify. Keep the
    // publishing worker alive through the MTA call without delaying file paste.
    #[cfg(not(all(test, feature = "timing")))]
    fn deliver(&mut self, path: &std::path::Path, control: &Control) {
        use crate::{
            delivery,
            notification::{Message, cache},
        };
        if cfg!(test) {
            return;
        }
        let permanent = !self.temporary();
        let (_parents, file) = match delivery::pin(path, &control.recovery) {
            Ok(pin) => pin,
            Err(e) => {
                self.result_label = tr(("Recording unavailable", "Запись недоступна"));
                kirizen::notice::show(&format!("{e}\n{}", path.display()), MB_ICONWARNING);
                return;
            }
        };
        let mut copied = false;
        if self.prefs.copy {
            match delivery::copy(path, &file) {
                Ok(()) => copied = true,
                Err(e) => {
                    kirizen::notice::show(&format!("{e}\n{}", path.display()), MB_ICONWARNING);
                }
            }
        }
        let message = match (permanent, copied) {
            (true, true) => {
                self.result_label = tr(("Copied and saved", "Скопировано и сохранено"));
                Message::Both
            }
            (true, false) => {
                self.result_label = tr(("Saved", "Сохранено"));
                Message::Saved
            }
            (false, true) => {
                self.result_label = tr(("Copied", "Скопировано"));
                Message::Copied
            }
            (false, false) => {
                self.result_label = tr(("File retained", "Файл сохранён"));
                return;
            }
        };
        if let Err(e) = delivery::completed(path, !permanent, copied, &file) {
            kirizen::notice::show(&format!("{e}\n{}", path.display()), MB_ICONWARNING);
        }
        if kirizen::config::load().is_ok_and(|s| s.notifications) {
            std::thread::scope(|scope| {
                if let Ok(sender) = std::thread::Builder::new()
                    .spawn_scoped(scope, || cache::recording(path, &file, message))
                {
                    let _ = sender.join();
                }
            });
        }
    }

    fn saved(&self, path: &std::path::Path) -> Result<(), String> {
        let px = |n| scale(n, self.panel_dpi);
        self.text(
            STATUS,
            &format!("{}\r\n{}", self.result_label, path.display()),
        );
        self.text(END, tr(("Close", "Закрыть")));
        // SAFETY: the worker has joined, shortcuts and acquisition timers
        // are released. Only the local success strip can still receive input.
        unsafe {
            ShowWindow(self.child(PAUSE_ID), SW_HIDE);
            MoveWindow(self.child(STATUS), px(14), px(9), px(410), px(50), 1);
            EnableWindow(self.child(END), 1);
            if GetForegroundWindow() == self.h {
                SetFocus(self.child(END));
            }
            if SetTimer(self.h, 2, 3000, None) == 0 {
                return Ok(());
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.hwnd == self.h
                    && (msg.message == WM_TIMER && msg.wParam == 2
                        || msg.message == EVENT && matches!(msg.wParam as i32, END | IDCANCEL))
                    || msg.message == WM_KEYDOWN
                        && matches!(msg.wParam as u16, VK_ESCAPE | VK_RETURN)
                {
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            KillTimer(self.h, 2);
        }
        Ok(())
    }

    fn arm(&mut self, rect: [i32; 4]) -> Result<(), String> {
        if self.prefs.panel == 3
            && (!self.prefs.indicator || self.index(22) == 0 || self.index(23) == 0)
        {
            return Err(tr((
                "Hidden controls require a visible recording outline and both shortcuts.",
                "Для скрытой панели включите рамку записи и обе горячие клавиши.",
            ))
            .into());
        }
        // SAFETY: registration and capture exclusion target only the recorder HWND.
        unsafe {
            for id in [PAUSE_ID, END] {
                let which = self.index(id - PAUSE_ID + 22);
                if which != 0
                    && RegisterHotKey(
                        self.h,
                        id,
                        MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                        [0, 117, 118, 121, 122][which],
                    ) == 0
                {
                    return Err(tr((
                        "Shortcut in use. Change it or select Off.",
                        "Клавиши заняты. Измените их или выберите «Выкл.»",
                    ))
                    .into());
                }
            }
            if SetTimer(self.h, 1, 125, None) == 0 {
                return Err(tr((
                    "Cannot exclude recording controls.",
                    "Не удалось исключить панель записи.",
                ))
                .into());
            }
            self.active_area = Some(rect);
            self.text(STATUS, tr(("Preparing…", "Подготовка…")));
            self.compact(true);
            self.enable(true);
            EnableWindow(self.child(PAUSE_ID), 0);
            if self.direct() {
                ShowWindow(self.h, SW_SHOWNOACTIVATE);
            } else {
                SetFocus(self.child(END));
            }
        }
        Ok(())
    }
    fn events(
        &mut self,
        instance: &mut Option<std::os::windows::io::OwnedHandle>,
    ) -> Result<(), String> {
        let h = self.h;
        let mut job: Option<std::thread::JoinHandle<Result<engine::Stats, String>>> = None;
        let mut waiting = None;
        let mut control = Arc::new(Control::default());
        let mut watchdog = Watchdog {
            millis: 0,
            changed: Instant::now(),
        };
        let mut closing = false;
        let mut expanded_at: Option<(u32, POINT)> = None;
        let mut label = String::new();
        let mut enabled_audio = 0;
        let mut output = std::path::PathBuf::new();
        loop {
            let mut msg = MSG::default();
            // SAFETY: synchronous pump on owning thread. EVENT data are scalar IDs.
            unsafe {
                if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                    if job.is_some() {
                        return Err(control.abort_stalled_job());
                    }
                    return Err(fail());
                }
                if msg.hwnd == h && msg.message == WM_TIMER && msg.wParam == strip::TRANSITION {
                    strip::transition(h);
                    continue;
                }
                if msg.message == WM_KEYDOWN && (msg.hwnd == h || GetParent(msg.hwnd) == h) {
                    strip::activity(h, Some(true));
                }
                if msg.hwnd != h || !matches!(msg.message, WM_TIMER | EVENT) {
                    // Right-edge clamping can move Stop beneath the second
                    // click of a double click. Never swallow a hotkey.
                    if matches!(msg.message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK)
                        && let Some(previous) = expanded_at.take()
                        && msg.hwnd == self.child(END)
                        && repeat_click(
                            previous,
                            &msg,
                            GetDoubleClickTime(),
                            GetSystemMetrics(SM_CXDOUBLECLK) as u32,
                            GetSystemMetrics(SM_CYDOUBLECLK) as u32,
                        )
                    {
                        continue;
                    }
                    // Enter follows the focused owner-drawn button only.
                    // Leave open lists and native Space handling to Windows.
                    if msg.message == WM_KEYDOWN
                        && msg.wParam == VK_RETURN as usize
                        && !msg.hwnd.is_null()
                        && GetFocus() == msg.hwnd
                        && GetParent(msg.hwnd) == h
                        && button(GetDlgCtrlID(msg.hwnd))
                    {
                        if msg.lParam & (1 << 30) == 0 {
                            SendMessageW(msg.hwnd, BM_CLICK, 0, 0);
                        }
                        continue;
                    }
                    if IsDialogMessageW(h, &msg) == 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    continue;
                }
            }
            let id = if msg.message == EVENT {
                msg.wParam as i32
            } else {
                0
            };
            match id {
                EXPAND
                    if job.is_some() && !strip::pinned() && control.mode.load(Relaxed) != STOP =>
                {
                    self.mini = !self.mini;
                    expanded_at = (!self.mini).then_some((msg.time, msg.pt));
                    self.compact(true);
                    // SAFETY: this button belongs to the recorder. Do not
                    // steal focus from the captured desktop application.
                    unsafe {
                        if GetForegroundWindow() == h {
                            SetFocus(self.child(EXPAND));
                        }
                    }
                }
                300 if strip::pinned() => continue,
                300 => {
                    if let Err(e) = self.layout() {
                        if job.is_some() {
                            return Err(control.abort_stalled_job());
                        }
                        return Err(e);
                    }
                    self.compact(job.is_some() || waiting.is_some())
                }
                BROWSE | OPEN_FOLDER | STORAGE if job.is_none() && waiting.is_none() => {
                    if let Err(e) = self.folder_action(id) {
                        error(&e);
                    }
                }
                PANEL if job.is_none() && waiting.is_none() => {
                    // SAFETY: this is a live child of the settings form.
                    unsafe {
                        EnableWindow(self.child(OPACITY), (self.index(PANEL) == 0) as i32);
                    }
                }
                MEDIA | FILES | DELIVERY if job.is_none() && waiting.is_none() => {
                    self.delivery_page = id == DELIVERY;
                    self.files = id == FILES;
                    self.compact(false);
                    if self.store.is_some() {
                        self.text(STATUS, if self.delivery_page {
                            tr(("Clipboard-only files are temporary. If both outputs are off, choose a file before recording.",
                                "Файлы в буфере временные. Если оба варианта выключены, выберите файл перед записью."))
                        } else if self.files {
                            tr(("Use {seq} for numbered filenames. Microphone permission lasts one recording.",
                                "Добавьте {seq} для нумерации файлов. Разрешение на микрофон действует одну запись."))
                        } else {
                            format_hint(self.prefs.format == 1)
                        });
                    }
                }
                APPLY if job.is_none() && waiting.is_none() => {
                    self.snapshot();
                    if let Err(e) = self.output() {
                        error(&e);
                        continue;
                    }
                    // This explicit action adopts the displayed format,
                    // including a temporary choice made in the overlay.
                    self.edited[0] = true;
                    self.persist();
                    if self.store.is_some() {
                        return Ok(());
                    }
                    self.text(
                        STATUS,
                        tr((
                            "Check recorder.ini before saving.",
                            "Проверьте recorder.ini перед сохранением.",
                        )),
                    );
                }
                11 if job.is_none() && waiting.is_none() => {
                    self.edited[0] = true;
                    self.snapshot();
                    self.review_mic = false;
                    self.audio_choices(18, &self.mic, 0)?;
                    self.format()?;
                }
                16 | 18 if job.is_none() && waiting.is_none() => {
                    self.edited[if id == 16 { 1 } else { 2 }] = true;
                    if id == 18 && self.index(18) == 0 && !self.prefs.preferred_mic.is_empty() {
                        self.prefs.preferred_mic.clear();
                        self.audio_choices(18, &self.mic, 0)?;
                    }
                }
                START if job.is_none() && waiting.is_none() => match self.plan() {
                    Ok(Some(p)) => {
                        if self.prefs.remember {
                            self.prefs.last = self.save_enabled();
                        }
                        if !self.direct() || self.prefs.remember {
                            self.persist();
                        }
                        if !self
                            .store
                            .as_ref()
                            .is_some_and(|s| s.check_current().is_ok())
                        {
                            return Err(tr(("Recording preferences changed. Reopen recording settings before starting.", "Параметры записи изменились. Откройте настройки записи заново.")).into());
                        }
                        if let Err(e) = self.arm(p.rect) {
                            self.disarm();
                            if self.direct() {
                                return Err(e);
                            }
                            error(&e);
                            continue;
                        }
                        let delay = [0, 3, 5][self.index(21)];
                        enabled_audio =
                            u8::from(p.system.is_some()) | (u8::from(p.mic.is_some()) << 1);
                        label = format!("{}×{}  {} FPS", p.width, p.height, p.fps);
                        output = p.path.clone();
                        waiting = Some((Instant::now() + std::time::Duration::from_secs(delay), p));
                        control = Arc::new(Control::default());
                    }
                    Ok(None) if self.direct() => return Ok(()),
                    Err(e) if self.direct() => return Err(e),
                    Ok(None) => {}
                    Err(e) => error(&e),
                },
                END | IDCANCEL => {
                    if job.is_none() {
                        if self.direct() {
                            self.disarm();
                            return Ok(());
                        }
                        if waiting.take().is_none() || id == IDCANCEL {
                            self.snapshot();
                            if let Err(e) = self.output() {
                                error(&e);
                            }
                            self.persist();
                            self.disarm();
                            return Ok(());
                        }
                        self.disarm();
                        self.text(STATUS, tr(("Canceled", "Отменено")));
                        continue;
                    }
                    closing |= id == IDCANCEL;
                    control.mode.store(STOP, Relaxed);
                    self.outline = None;
                    // SAFETY: both buttons are live children until the
                    // worker joins and disarm restores the idle form.
                    unsafe {
                        EnableWindow(self.child(PAUSE_ID), 0);
                        EnableWindow(self.child(END), 0);
                    }
                }
                PAUSE_ID if job.is_some() && control.mode.load(Relaxed) != STOP => {
                    let pause = match control.mode.load(Relaxed) {
                        0 => {
                            control.mode.store(PAUSE, Relaxed);
                            true
                        }
                        engine::PAUSED => {
                            control.mode.store(0, Relaxed);
                            false
                        }
                        _ => continue,
                    };
                    self.text(
                        PAUSE_ID,
                        if pause {
                            tr(("Resume", "Продолжить"))
                        } else {
                            tr(("Pause", "Пауза"))
                        },
                    );
                }
                _ => {}
            }
            if let Some((deadline, _)) = &waiting {
                if *deadline > Instant::now() {
                    self.text(
                        STATUS,
                        &format!(
                            "{} {}  ·  {}\r\n{}",
                            tr(("Starting in", "Начало через")),
                            deadline.saturating_duration_since(Instant::now()).as_secs() + 1,
                            label,
                            audio_status(enabled_audio, 0, 0, false)
                        ),
                    );
                    continue;
                }
                if let Some((_, plan)) = waiting.take() {
                    // Revalidate after the destination dialog and countdown, then
                    // exclude the actual strip before either acquisition starts.
                    if discover().as_ref() != Ok(&plan.desktop) {
                        self.disarm();
                        error(tr((
                            "Displays changed. Reopen recorder.",
                            "Экраны изменились. Откройте запись заново.",
                        )));
                        if self.direct() {
                            return Ok(());
                        }
                        continue;
                    }
                    if self.prefs.panel == 0 {
                        strip::adaptive(h, self.prefs.opacity, self.motion);
                    }
                    if !strip::exclude(h, plan.rect) {
                        self.disarm();
                        error(tr((
                            "Cannot exclude recording controls.",
                            "Не удалось исключить панель записи.",
                        )));
                        if self.direct() {
                            return Ok(());
                        }
                        continue;
                    }
                    if self.prefs.indicator {
                        self.outline = strip::Outline::show(plan.rect, self.panel_dpi);
                        if self.outline.is_none() {
                            self.disarm();
                            error(tr((
                                "Windows could not exclude the recording outline. In recording settings, choose visible controls and disable the outline.",
                                "Windows не удалось исключить рамку записи. Выберите видимую панель и отключите рамку в настройках записи.",
                            )));
                            if self.direct() {
                                return Ok(());
                            }
                            continue;
                        }
                    }
                    // A disjoint-only pinned strip must retain its exact
                    // geometry. Never shrink it if expansion could overlap.
                    if self.prefs.panel == 2 && !strip::pinned() {
                        self.mini = true;
                        self.compact(true);
                        // SAFETY: the owner-drawn button remains a native
                        // tab stop. Its keyboard label describes the action.
                        unsafe {
                            if GetForegroundWindow() == h {
                                SetFocus(self.child(EXPAND));
                            }
                        }
                    } else if self.prefs.panel == 3 {
                        // SAFETY: both hotkeys and the visible boundary are
                        // active. Hiding this HWND keeps WM_HOTKEY delivery.
                        unsafe { ShowWindow(h, SW_HIDE) };
                    }
                    let c = control.clone();
                    watchdog = Watchdog {
                        millis: 0,
                        changed: Instant::now(),
                    };
                    match std::thread::Builder::new().spawn(move || engine::run(plan, c)) {
                        Ok(worker) => {
                            job = Some(worker);
                            // SAFETY: the recorder owns this child on the UI thread.
                            unsafe {
                                EnableWindow(self.child(PAUSE_ID), 1);
                                EnableWindow(self.child(EXPAND), (!strip::pinned()) as _);
                            }
                        }
                        Err(_) => {
                            self.disarm();
                            error(tr((
                                "Could not start the recording worker.",
                                "Не удалось запустить поток записи.",
                            )));
                            if self.direct() {
                                return Ok(());
                            }
                            continue;
                        }
                    }
                }
            }
            if job.as_ref().is_some_and(|j| j.is_finished())
                && let Some(j) = job.take()
            {
                self.disarm();
                match j.join().unwrap_or_else(|_| Err(fail())) {
                    Ok(s) => {
                        #[cfg(not(all(test, feature = "timing")))]
                        self.deliver(&output, &control);
                        let summary = format!(
                            "{} · {} · {:.2} s · {} {} · {} {} · {} {} ms",
                            self.result_label,
                            control.encoder.get().copied().unwrap_or("—"),
                            s.duration_ms as f64 / 1000.,
                            s.dropped,
                            tr(("dropped", "пропущено")),
                            s.duplicate,
                            tr(("duplicates", "повторов")),
                            tr(("finalization", "завершение")),
                            s.finalize_ms
                        );
                        if let Some(warning) = s.warning {
                            let status = format!("{} · {}", self.result_label, warning);
                            self.text(STATUS, &status);
                            kirizen::notice::show(
                                &format!("{summary}\n{}\n\n{warning}", output.display()),
                                MB_ICONWARNING,
                            );
                        } else {
                            self.text(STATUS, &summary);
                        }
                        if self.direct() {
                            // No capture, active endpoints or registered
                            // hotkeys remain while the status is dismissed.
                            if !strip::pinned() {
                                drop(instance.take());
                            }
                            return self.saved(&output);
                        }
                    }
                    Err(mut e) => {
                        // Never probe the disk while a timed-out writer may
                        // still be blocked there. Otherwise name only a real
                        // nonempty partial file belonging to this recording.
                        let retained = if control.publish.load(Relaxed) == 2 {
                            None
                        } else {
                            control.recovery.retained(&output)
                        };
                        if let Some(path) = &retained {
                            e.push_str(tr((
                                "\n\nIncomplete recording\n",
                                "\n\nНезавершённая запись\n",
                            )));
                            e.push_str(&path.to_string_lossy());
                        }
                        if self.direct() {
                            return Err(e);
                        }
                        if enabled_audio != 0 && control.publish.load(Relaxed) != 2 {
                            // Refresh after the acquisition thread has released
                            // its clients. Never move a request to another ID.
                            self.system = audio::devices(false).unwrap_or_default();
                            self.mic = audio::devices(true).unwrap_or_default();
                            if let Some(message) = self.restore_audio()? {
                                e.push_str("\n\n");
                                e.push_str(message);
                                self.persist();
                            }
                        }
                        self.text(
                            STATUS,
                            if retained.is_some() {
                                tr((
                                    "Stopped · check incomplete file",
                                    "Остановлено · проверьте незавершённый файл",
                                ))
                            } else {
                                tr(("Recording stopped", "Запись остановлена"))
                            },
                        );
                        error(&e)
                    }
                }
                if closing || control.publish.load(Relaxed) == 2 {
                    return Ok(());
                }
            } else if job.is_some() {
                let mode = control.mode.load(Relaxed);
                if mode == STOP {
                    self.outline = None;
                } else if let Some(outline) = &mut self.outline {
                    outline.paused(mode == engine::PAUSED);
                }
                if watchdog.stalled(control.millis.load(Relaxed), mode, Instant::now()) {
                    // Keep the indicator visible until acknowledgement. Exit
                    // this recorder process instead of waiting on a stuck join.
                    error(&control.abort_stalled_job());
                    return Ok(());
                }
                let state = match mode {
                    STOP => tr(("Finishing…", "Завершение…")),
                    PAUSE => tr(("Pausing…", "Пауза…")),
                    engine::PAUSED => tr(("Ⅱ Paused", "Ⅱ Пауза")),
                    _ if control.encoder.get().is_none() => {
                        tr(("Starting encoder…", "Запуск кодировщика…"))
                    }
                    _ if control.millis.load(Relaxed) == 0 => {
                        tr(("Starting capture…", "Начало захвата…"))
                    }
                    _ => tr(("● Recording", "● Запись")),
                };
                self.text(
                    STATUS,
                    &format!(
                        "{}  {:02}:{:02} · {}\r\n{}   ↓ {}",
                        state,
                        control.millis.load(Relaxed) / 60000,
                        (control.millis.load(Relaxed) / 1000) % 60,
                        control.encoder.get().copied().unwrap_or(&label),
                        audio_status(
                            enabled_audio,
                            control.receiving.load(Relaxed),
                            control.signal.load(Relaxed),
                            mode == 0,
                        ),
                        control.dropped.load(Relaxed)
                    ),
                );
            }
        }
    }
}
pub fn run(
    settings: Settings,
    request: Option<Request>,
    instance_guard: &mut Option<std::os::windows::io::OwnedHandle>,
) -> Result<(), String> {
    let desk = discover().map_err(|_| {
        tr(kirizen::locale::key::UNSUPPORTED_DISPLAY_CONFIGURATION_KIRIZEN_NEEDS).to_owned()
    })?;
    if let Some(area) = request.and_then(|r| r.rect)
        && !request::on_screen(area, &desk)
    {
        return Err(tr((
            "The selected area is no longer on screen. Select the area again.",
            "Выбранная область за пределами экрана. Выберите область заново.",
        ))
        .into());
    }
    // SAFETY: initialize the UI thread STA for common dialogs, balanced on exit.
    unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
    }
    .ok()
    .map_err(|_| fail())?;
    struct Sta;
    impl Drop for Sta {
        fn drop(&mut self) {
            // SAFETY: matches successful STA initialization on this same stack.
            unsafe { windows::Win32::System::Com::CoUninitialize() }
        }
    }
    let _sta = Sta;
    // windows-rs caches agile WinRT factories across requests. Keep MTA
    // support active between workers without changing this UI thread's STA.
    struct MtaLifetime(windows::Win32::System::Com::CO_MTA_USAGE_COOKIE);
    impl Drop for MtaLifetime {
        fn drop(&mut self) {
            // SAFETY: balance exactly one successful increment before teardown.
            unsafe {
                let _ = windows::Win32::System::Com::CoDecrementMTAUsage(self.0);
            }
        }
    }
    // SAFETY: the STA has been initialized and no worker has started.
    let _mta = MtaLifetime(
        unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() }.map_err(|_| fail())?,
    );
    let colors = palette(settings.theme, settings.accent);
    let store = Store::load().ok();
    let prefs = store.as_ref().map(Store::preferences).unwrap_or_default();
    // SAFETY: process-local class and controls live on this thread, no retained
    // pointers into stack state. Console owns all window and brush cleanup.
    let mut app = unsafe {
        let class = w!("KirizenRecorder");
        let instance = GetModuleHandleW(null_mut());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(fail());
        }
        let dpi = GetDpiForSystem();
        let mut r = RECT {
            left: 0,
            top: 0,
            right: scale(WIDTH, dpi),
            bottom: scale(HEIGHT, dpi),
        };
        AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi);
        let h = CreateWindowExW(
            0,
            class,
            wide(tr((
                "Kirizen · Screen recording",
                "Kirizen · Запись экрана",
            )))
            .as_ptr(),
            STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            r.right - r.left,
            r.bottom - r.top,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if h.is_null() {
            return Err(fail());
        }
        kirizen::identity::attach(h);
        let dark = i32::from(colors.dark);
        DwmSetWindowAttribute(
            h,
            DWMWA_USE_IMMERSIVE_DARK_MODE as _,
            (&dark as *const i32).cast(),
            4,
        );
        let brush = CreateSolidBrush(colors.background);
        THEME.set(Some((colors, brush)));
        Console {
            h,
            brush,
            font: null_mut(),
            heading: null_mut(),
            panel_dpi: dpi,
            desk,
            request,
            edited: [false; 3],
            review_mic: request.is_some_and(|r| r.mic),
            active_area: None,
            outline: None,
            mini: false,
            layout_tip: null_mut(),
            layout_labels: LAYOUT_LABELS.map(|label| wide(tr(label))),
            motion: kirizen::theme::motion(settings.animations),
            restore: None,
            files: false,
            delivery_page: false,
            session_save: request.and_then(|r| r.autosave),
            result_label: tr(("Saved", "Сохранено")),
            prefs,
            store,
            system: if request.is_some_and(|r| r.direct && !r.system) {
                Vec::new()
            } else {
                audio::devices(false).unwrap_or_default()
            },
            mic: if request.is_some_and(|r| r.direct && !r.mic) {
                Vec::new()
            } else {
                audio::devices(true).unwrap_or_default()
            },
        }
    };
    app.init()?;
    if app.direct() {
        if app.store.is_none() {
            return Err(tr((
                "Cannot read recorder.ini. Check recording settings before starting.",
                "Не удалось прочитать recorder.ini. Проверьте параметры записи перед началом.",
            ))
            .into());
        }
        // SAFETY: send a scalar event to this thread's hidden window. Only
        // arm() shows it after compacting, never as the advanced form.
        if unsafe { PostMessageW(app.h, EVENT, START as _, 0) } == 0 {
            return Err(fail());
        }
        return app.events(instance_guard);
    }
    // SAFETY: all controls initialized before showing.
    unsafe {
        ShowWindow(app.h, SW_SHOW);
        if request.is_some() {
            // The overlay grants this companion foreground permission. Make
            // the draft accessible to the keyboard if Windows accepts it.
            SetForegroundWindow(app.h);
        }
        SetFocus(app.child(if request.is_some_and(|r| r.rect.is_some()) {
            START
        } else {
            10
        }));
    }
    #[cfg(test)]
    if let Some(state) = std::env::var_os("KIRIZEN_STRIP_GALLERY") {
        // No capture, endpoints, global shortcuts or output. The receipt
        // exercises the real saved-strip layout and its own dismissal timer.
        let frame = [128, 132, 928, 582];
        app.mini = state == "compact";
        app.active_area = Some(frame);
        app.compact(true);
        app.enable(true);
        if state == "receipt" {
            return app.saved(std::path::Path::new(r"C:\Videos\Kirizen\Demo-002.mp4"));
        }
        let paused = state == "paused";
        app.outline = strip::Outline::preview(frame, paused);
        if state == "adaptive" {
            strip::adaptive(app.h, 40, false);
        }
        let status = if paused {
            tr(("Ⅱ Paused", "Ⅱ Пауза"))
        } else {
            tr(("● Recording", "● Запись"))
        };
        if paused {
            app.text(PAUSE_ID, tr(("Resume", "Продолжить")));
        }
        app.text(
            STATUS,
            &format!(
                "{status}  00:17 · H.264\r\n{}   ↓ 0",
                audio_status(3, 3, 3, !paused)
            ),
        );
        // SAFETY: only paint this process's recorder, never dispatch input.
        unsafe {
            if state != "adaptive" && !app.mini {
                SetFocus(app.child(PAUSE_ID));
            }
            RedrawWindow(
                app.h,
                null_mut(),
                null_mut(),
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
            );
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 && msg.message != EVENT {
                DispatchMessageW(&msg);
            }
        }
        return Ok(());
    }
    app.events(instance_guard)
}

#[cfg(test)]
mod tests {
    #[test]
    fn expansion_guards_only_nearby_repeat_clicks_across_tick_wrap() {
        let previous = (u32::MAX - 20, POINT { x: -30, y: 40 });
        let mut msg = MSG {
            time: 80,
            pt: POINT { x: -31, y: 41 },
            ..Default::default()
        };
        assert!(repeat_click(previous, &msg, 500, 4, 4));
        msg.pt.x = -60;
        assert!(!repeat_click(previous, &msg, 500, 4, 4));
        msg.pt.x = -30;
        msg.time = 600;
        assert!(!repeat_click(previous, &msg, 500, 4, 4));
    }

    #[test]
    fn format_guidance_tracks_audio_support() {
        assert!(super::format_hint(true).contains("GIF"));
        assert!(!super::format_hint(true).contains("H.264"));
        assert!(super::format_hint(false).contains("H.264"));
    }

    use super::*;

    #[test]
    fn advanced_pages_keep_their_controls_disjoint() {
        for gif in [false, true] {
            for files in [false, true] {
                let status = HEIGHT - FOOTER - if gif && !files { AUDIO_HEIGHT } else { 0 };
                for i in 0..14 {
                    let y = field_top(i, gif, files);
                    assert_eq!(
                        y.is_some(),
                        files == (i >= 10) && (!gif || !(6..10).contains(&i))
                    );
                    if let Some(top) = y {
                        assert!(top + 58 < status);
                    }
                }
            }
        }
    }

    #[test]
    fn recorder_keeps_requested_scale_unless_the_work_area_is_smaller() {
        for dpi in [96, 120, 144, 192] {
            assert_eq!(fit_dpi(dpi, 1920, 1080), dpi);
            for (width, height) in [(1280, 630), (980, 900), (1890, 920)] {
                let fit = fit_dpi(dpi, width, height);
                assert!((96..=dpi).contains(&fit));
                assert!(scale(WIDTH, fit) <= width);
                assert!(scale(HEIGHT, fit) <= height);
            }
        }
        assert_eq!(fit_dpi(192, 640, 480), 96);
    }

    #[test]
    fn watchdog_tracks_media_and_ignores_only_acknowledged_pauses() {
        use std::time::Duration;
        let start = Instant::now();
        let mut watch = Watchdog {
            millis: 0,
            changed: start,
        };
        let at = |s| start + Duration::from_secs(s);
        assert!(!watch.stalled(0, 0, at(34)));
        assert!(!watch.stalled(1000, 0, at(35)));
        assert!(!watch.stalled(1000, PAUSE, at(69)));
        assert!(watch.stalled(1000, PAUSE, at(70)));
        assert!(!watch.stalled(1000, engine::PAUSED, at(120)));
        assert!(!watch.stalled(1000, STOP, at(154)));
        assert!(watch.stalled(1000, STOP, at(155)));
    }

    #[test]
    fn exact_id_restore_never_arms_the_mic_or_substitutes_a_device() {
        let mut devices = vec![
            ("one".to_owned(), "Fixture".to_owned()),
            ("two".to_owned(), "Fixture".to_owned()),
        ];
        let mut id = String::from("two");
        assert_eq!(restore_endpoint(&mut id, &devices, false), (2, false));
        devices.reverse();
        assert_eq!(restore_endpoint(&mut id, &devices, false), (1, false));
        assert_eq!(restore_endpoint(&mut id, &devices, true), (0, false));
        assert_eq!(id, "two");
        devices.remove(0);
        assert_eq!(restore_endpoint(&mut id, &devices, true), (0, true));
        assert!(id.is_empty());
        id = "TWO".into();
        assert_eq!(restore_endpoint(&mut id, &devices, false), (0, true));
        assert!(id.is_empty());
        assert_eq!(restore_endpoint(&mut id, &devices, false), (0, false));
    }

    #[test]
    fn strip_distinguishes_packets_from_signal_and_hides_stale_data() {
        let off = audio_status(0, 0, 0, true);
        assert_eq!(audio_status(0, 3, 3, true), off);
        let idle = audio_status(3, 0, 0, false);
        assert_eq!(audio_status(3, 3, 3, false), idle);
        let no_data = audio_status(3, 0, 0, true);
        assert_ne!(no_data, idle);
        assert_eq!(audio_status(3, 0, 3, true), no_data);
        let mixed = audio_status(3, 3, 1, true);
        assert!(mixed.contains(tr(("silent", "тишина"))));
        assert!(mixed.contains(tr(("signal", "сигнал"))));
        assert_ne!(mixed, audio_status(3, 3, 2, true));
        assert_ne!(mixed, audio_status(3, 1, 1, true));
        assert_ne!(mixed, audio_status(1, 3, 1, true));
    }
}
