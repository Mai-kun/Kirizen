//! Short-lived native settings UI. No capture, hotkey or clipboard ownership.
#![windows_subsystem = "windows"]
#![deny(unsafe_op_in_unsafe_fn)]

use kirizen::locale::key;
use kirizen::{
    config::{self, Action, CaptureFormat, CaptureMode, Hotkey, Language, Settings, Theme},
    integration::{self, Startup},
    locale::{error, set_language, tr},
    smooth::{line, round},
    theme,
};
use std::{
    cell::Cell,
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::PathBuf,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmFlush, DwmSetWindowAttribute},
            Gdi::*,
        },
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            Controls::{
                DRAWITEMSTRUCT, EM_SETLIMITTEXT, EM_SETMARGINS, MEASUREITEMSTRUCT,
                ODS_COMBOBOXEDIT, ODS_SELECTED, ODT_COMBOBOX, WM_MOUSELEAVE,
            },
            HiDpi::*,
            Input::KeyboardAndMouse::{
                EnableWindow, GetFocus, GetKeyState, IsWindowEnabled, SetFocus, TME_LEAVE,
                TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_RETURN, VK_SHIFT, VK_TAB,
            },
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

#[path = "../home.rs"]
mod home;
#[path = "../settings_geometry.rs"]
mod settings_geometry;
#[path = "../settings_layout.rs"]
mod settings_layout;
#[path = "../shortcut_ui.rs"]
mod shortcut_ui;
#[path = "../wizard.rs"]
mod wizard;
use wizard::{REVIEW, Setup, WELCOME};

const CLASS: PCWSTR = w!("KirizenSettings");
const STYLE: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
const HOME_STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
const COMMAND: u32 = WM_APP + 1;
const RETHEME: u32 = WM_APP + 2;
const RESCALE: u32 = WM_APP + 3;
const REFRESH: u32 = WM_APP + 4;
const LISTENER_STATE: i32 = 196;
const RECOVER_LISTENER: i32 = 217;
const STARTUP_HELP: i32 = 197;
const GENERAL: i32 = 100;
const CAPTURE: i32 = 101;
const BINDINGS: i32 = 102;
const APPEARANCE: i32 = 103;
const PRIVACY: i32 = 104;
const ABOUT: i32 = 105;
const FILES: i32 = 106;
const TEMPLATE: i32 = 160;
const QUALITY: i32 = 161;
const HISTORY: i32 = 162;
const LIMIT: i32 = 163;
const BROWSE: i32 = 164;
const SETUP: i32 = 170;
const CHECK_UPDATES: i32 = 171;
const SKIP: i32 = 172;
const BACK: i32 = 173;
const TOUR: i32 = 174;
const RESTORE: i32 = 175;
const CLIP_HISTORY: i32 = 176;
const CLIP_CLOUD: i32 = 177;
const EARLY: i32 = 207;
const UPDATE_STATUS: i32 = 208;
const UPDATES: i32 = 178;
const PRINT: i32 = 180;
const OPTIONS: i32 = 181;
const SNIPPING: i32 = 182;
const SNIPPING_HELP: i32 = 198;
const SNIPPING_STATE: i32 = 199;
const TEST_SHORTCUT: i32 = 209;
const REFRESH_SHORTCUT: i32 = 210;
const SNIPPING_TITLE: i32 = 211;
const SNIPPING_ICON: i32 = 212;
const SELECTION_HELP: i32 = 179;
const LANGUAGE: i32 = 110;
const RESIDENT: i32 = 111;
const TRAY: i32 = 112;
const STARTUP: i32 = 113;
const OPEN: i32 = 125;
const ISOLATED: i32 = 183;
const HDR_MONITOR: i32 = 184;
const REMEMBER_ACTION: i32 = 185;
const NEW_CAPTURE: i32 = 186;
const CHOOSE: i32 = 187;
const SWATCH: i32 = 188;
const PRESETS: [u32; 7] = [
    0x14796c, 0x1673c9, 0x5652be, 0x9543af, 0xb93e68, 0xc35520, 0x54762b,
];

fn preset(id: i32) -> Option<u32> {
    PRESETS.get((id - SWATCH) as usize).copied()
}

#[test]
fn swatches_round_trip_through_windows_colors_without_claiming_other_commands() {
    assert_eq!(preset(CHOOSE), None);
    assert_eq!(preset(WELCOME), None);
    assert_eq!(preset(SWATCH), Some(Settings::default().accent));
    for (i, &color) in PRESETS.iter().enumerate() {
        assert_eq!(preset(SWATCH + i as i32), Some(color));
        assert_eq!(theme::native(theme::native(color)), color);
    }
    assert_eq!(theme::native(0x1673C9), 0xC97316);
}
const RECORDER: i32 = 126;
const ACTION: i32 = 120;
const FOLDER: i32 = 121;
const HINTS: i32 = 122;
const NOTICES: i32 = 123;
const MODE: i32 = 127;
const AUTO_SAVE: i32 = 128;
const REMEMBER_AUTO_SAVE: i32 = 129;
const MODIFIER: i32 = 130;
const KEY: i32 = 131;
const FORMAT: i32 = 132;
const THEME: i32 = 140;
const ACCENT: i32 = 141;
const ANIMATIONS: i32 = 142;
const SOUND: i32 = 143;
const STATUS: i32 = 150;
const TITLE: i32 = 10;
const HELP: i32 = 11;
const BRAND: i32 = 12;
const MODIFIERS: [(u32, &str); 6] = [
    (3, "Ctrl + Alt"),
    (6, "Ctrl + Shift"),
    (5, "Alt + Shift"),
    (7, "Ctrl + Alt + Shift"),
    (2, "Ctrl"),
    (1, "Alt"),
];
const LANGUAGES: [Language; 3] = [Language::System, Language::English, Language::Russian];
const THEMES: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];
const ACTIONS: [Action; 2] = [Action::Copy, Action::Edit];
const MODES: [CaptureMode; 5] = [
    CaptureMode::Region,
    CaptureMode::Window,
    CaptureMode::Monitor,
    CaptureMode::All,
    CaptureMode::Lasso,
];
const FORMATS: [CaptureFormat; 3] = [CaptureFormat::Png, CaptureFormat::Jpeg, CaptureFormat::Webp];
const DELAY: i32 = 124;
const DELAYS: [u8; 4] = [0, 3, 5, 10];

fn keys() -> impl Iterator<Item = u32> {
    (0x70..=0x7a).chain(65..=90).chain(48..=57)
}

fn action_labels() -> [&'static str; 2] {
    [tr(key::COPY_LABEL), tr(key::EDIT_LABEL)]
}

fn update_labels() -> [&'static str; 3] {
    [
        tr(("Manual checks only", "Только вручную")),
        tr(("Check automatically", "Автопроверка")),
        tr(("Auto-install (Portable)", "Автоустановка (Portable)")),
    ]
}

fn russian() -> bool {
    tr(key::GENERAL) == key::GENERAL.1
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

fn ask(_hwnd: HWND, message: &str) -> bool {
    kirizen::notice::show(message, MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) == IDYES
}

fn startup_help(state: Startup, setup: bool) -> &'static str {
    match state {
        Startup::Foreign => tr((
            "The Windows startup entry belongs to another copy of Kirizen or was changed outside this app. This copy leaves it untouched. Manage startup from the original installation.",
            "Запись автозапуска Windows относится к другой копии Kirizen или изменена вручную. Эта копия её не меняет. Настройте автозапуск в исходной установке.",
        )),
        Startup::Unavailable => tr((
            "Startup status is unavailable. Check your Windows permissions and the location of kirizen-listener.exe.",
            "Состояние автозапуска недоступно. Проверьте права в Windows и расположение файла kirizen-listener.exe.",
        )),
        _ if setup => tr((
            "Finish starts or stops background mode now. Windows sign-in is independent and changes only after confirmation. Press Ctrl+Alt+F9 to quit the listener.",
            "При завершении настройки фоновый режим включится или выключится. Изменение автозапуска требует отдельного подтверждения. Для выхода нажмите Ctrl+Alt+F9.",
        )),
        _ => tr(key::APPLY_STARTS_OR_STOPS_THE),
    }
}

// No application pointers cross into the reentrant callback. The paint snapshot
// is copied before calling Windows. The outer message pump owns the form.
#[derive(Clone, Copy, Default)]
struct Paint {
    background: u32,
    surface: u32,
    text: u32,
    muted: u32,
    accent: u32,
    section: i32,
    indicator: i32,
    dpi: u32,
    hover: i32,
}

thread_local! { static PAINT: Cell<Paint> = Cell::new(Paint::default()); }

fn toggle(id: i32) -> bool {
    matches!(
        id,
        RESIDENT
            ..=STARTUP
                | HINTS
                | NOTICES
                | ANIMATIONS
                | SOUND
                | HISTORY
                | CLIP_HISTORY
                | CLIP_CLOUD
                | PRINT
                | EARLY
                | REMEMBER_ACTION
                | AUTO_SAVE
                | REMEMBER_AUTO_SAVE
    )
}

fn combo(id: i32) -> bool {
    matches!(
        id,
        LANGUAGE | ACTION | MODE | FORMAT | DELAY | MODIFIER | KEY | THEME | UPDATES | SNIPPING
    )
}

fn field(id: i32) -> bool {
    matches!(id, FOLDER | ACCENT | QUALITY | LIMIT | TEMPLATE)
}

// Keep native input, accessibility providers and the OS-managed popup. This
// subclass only changes the closed field, toggle and edit presentation.
unsafe extern "system" fn field_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    token: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: installed only on children in this thread. No application pointers
    // cross the subclass boundary. WM_PRINTCLIENT borrows its caller's DC.
    unsafe {
        let id = GetDlgCtrlID(hwnd);
        if msg == WM_SETFOCUS {
            settings_layout::reveal(GetParent(hwnd), hwnd);
        }
        match msg {
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(field_proc), token);
            }
            WM_MOUSEMOVE if PAINT.get().hover != id => {
                let mut watch = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut watch) != 0 {
                    PAINT.set(Paint {
                        hover: id,
                        ..PAINT.get()
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            WM_MOUSELEAVE if PAINT.get().hover == id => {
                PAINT.set(Paint {
                    hover: 0,
                    ..PAINT.get()
                });
                InvalidateRect(hwnd, null(), 0);
            }
            WM_PAINT | WM_PRINTCLIENT if combo(id) || toggle(id) || field(id) => {
                let printing = msg == WM_PRINTCLIENT;
                let edit = field(id);
                if edit {
                    DefSubclassProc(hwnd, msg, wp, lp);
                }
                let mut ps = PAINTSTRUCT::default();
                let dc = if printing {
                    wp as HDC
                } else if edit {
                    GetDC(hwnd)
                } else {
                    BeginPaint(hwnd, &mut ps)
                };
                if !dc.is_null() {
                    PAINT.get().draw_field(hwnd, dc, id);
                }
                if !printing {
                    if edit {
                        ReleaseDC(hwnd, dc);
                    } else {
                        EndPaint(hwnd, &ps);
                    }
                }
                return 0;
            }
            WM_SETFOCUS | WM_KILLFOCUS | BM_SETCHECK | CB_SETCURSEL | WM_LBUTTONUP
            | WM_LBUTTONDOWN | WM_ENABLE => {
                InvalidateRect(hwnd, null(), 0);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

fn mix(a: u32, b: u32, weight: u32) -> u32 {
    let c =
        |shift: u32| (((a >> shift) & 255) * (100 - weight) + ((b >> shift) & 255) * weight) / 100;
    c(0) | (c(8) << 8) | (c(16) << 16)
}

fn contrasting(color: u32) -> u32 {
    theme::ink(color)
}

impl Paint {
    fn draw_field(self, hwnd: HWND, dc: HDC, id: i32) {
        // SAFETY: all queried controls are native children. Text is copied into
        // a bounded stack buffer. Restore stock objects before returning.
        unsafe {
            let saved = SaveDC(dc);
            if saved == 0 {
                return;
            }
            let mut r = RECT::default();
            GetClientRect(hwnd, &mut r);
            let px = |n| scale(n, self.dpi.max(96));
            let brush = GetStockObject(DC_BRUSH);
            let focused = GetFocus() == hwnd;
            let enabled = IsWindowEnabled(hwnd) != 0;
            let hot = self.hover == id && enabled;
            let edge = if focused {
                self.text
            } else if hot {
                self.accent
            } else {
                mix(self.surface, self.text, 22)
            };
            let ink = if enabled { self.text } else { self.muted };
            let border = px(if focused { 2 } else { 1 });
            if field(id) {
                // Preserve the native edit's text, selection and caret. Both
                // horizontal margins are reserved for this rounded frame.
                if ExcludeClipRect(dc, px(6), px(2), r.right - px(6), r.bottom - px(2)) == 0 {
                    RestoreDC(dc, saved);
                    return;
                }
            }
            SelectObject(dc, SendMessageW(hwnd, WM_GETFONT, 0, 0) as HGDIOBJ);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, ink);
            SetDCBrushColor(dc, self.background);
            FillRect(dc, &r, brush);
            if field(id) {
                round(dc, r, px(6), self.surface, edge, border);
                RestoreDC(dc, saved);
                return;
            }
            let mut area = r;
            if toggle(id) {
                let checked = SendMessageW(hwnd, BM_GETCHECK, 0, 0) == 1;
                let center = r.bottom / 2;
                let base = if !checked {
                    self.surface
                } else if !enabled {
                    self.muted
                } else {
                    self.accent
                };
                let knob = if checked {
                    contrasting(base)
                } else {
                    self.muted
                };
                let track = RECT {
                    left: px(4),
                    top: center - px(10),
                    right: px(42),
                    bottom: center + px(10),
                };
                if focused {
                    let mut ring = track;
                    InflateRect(&mut ring, px(4), px(4));
                    round(dc, ring, px(14), self.background, self.text, px(2));
                }
                round(
                    dc,
                    track,
                    px(10),
                    base,
                    if hot { self.text } else { self.muted },
                    px(1),
                );
                let x = px(if checked { 32 } else { 14 });
                let thumb = RECT {
                    left: x - px(6),
                    top: center - px(6),
                    right: x + px(6),
                    bottom: center + px(6),
                };
                round(dc, thumb, px(6), knob, knob, 0);
                area.left = px(54);
            } else {
                round(dc, r, px(7), self.surface, edge, border);
                let (x, y) = (r.right - px(17), r.bottom / 2);
                line(
                    dc,
                    &[
                        (x - px(5), y - px(2)),
                        (x, y + px(3)),
                        (x + px(5), y - px(2)),
                    ],
                    ink,
                    px(2),
                );
                area.left = px(11);
                area.right -= px(32);
            }
            let mut label = [0u16; 160];
            let n = GetWindowTextW(hwnd, label.as_mut_ptr(), label.len() as i32);
            DrawTextW(
                dc,
                label.as_ptr(),
                n,
                &mut area,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            RestoreDC(dc, saved);
        }
    }

    fn popup_item(self, item: DRAWITEMSTRUCT) {
        if item.itemID == u32::MAX {
            return;
        }
        // SAFETY: The combo owns immutable strings inserted by populate.
        // Bound each item by its native length before the synchronous copy.
        unsafe {
            let mut label = [0u16; 128];
            let idx = item.itemID as usize;
            let len = SendMessageW(item.hwndItem, CB_GETLBTEXTLEN, idx, 0);
            if len < 0 || len as usize >= label.len() {
                return;
            }
            if SendMessageW(
                item.hwndItem,
                CB_GETLBTEXT,
                idx,
                label.as_mut_ptr() as LPARAM,
            ) != len
            {
                return;
            }
            let dc = item.hDC;
            let saved = SaveDC(dc);
            if saved == 0 {
                return;
            }
            let mut area = item.rcItem;
            let active =
                item.itemState & ODS_SELECTED != 0 && item.itemState & ODS_COMBOBOXEDIT == 0;
            SetDCBrushColor(dc, if active { self.accent } else { self.surface });
            FillRect(dc, &area, GetStockObject(DC_BRUSH));
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(
                dc,
                if active {
                    contrasting(self.accent)
                } else {
                    self.text
                },
            );
            area.left += scale(10, self.dpi);
            DrawTextW(
                dc,
                label.as_ptr(),
                len as i32,
                &mut area,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            RestoreDC(dc, saved);
        }
    }

    fn draw_button(self, item: DRAWITEMSTRUCT) {
        let id = item.CtlID as i32;
        let active = self.section == id;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let mut area = item.rcItem;
        // SAFETY: WM_DRAWITEM borrows the button and its DC for this call only.
        // Select stock brushes without ownership and restore the DC after drawing.
        unsafe {
            let dc = item.hDC;
            let saved = SaveDC(dc);
            if saved == 0 {
                return;
            }
            let px = |n| scale(n, self.dpi.max(96));
            let brush = GetStockObject(DC_BRUSH);
            let navigation = matches!(id, GENERAL..=FILES | WELCOME..=REVIEW);
            let base = if navigation || id == RECORDER {
                self.surface
            } else {
                self.background
            };
            let hot = self.hover == id;
            let primary = id == IDOK || id == home::REGION;
            let color = if primary {
                mix(
                    self.accent,
                    self.text,
                    if pressed {
                        28
                    } else if hot {
                        12
                    } else {
                        0
                    },
                )
            } else if active || pressed || hot {
                mix(
                    self.surface,
                    self.accent,
                    if pressed {
                        32
                    } else if active {
                        21
                    } else {
                        10
                    },
                )
            } else {
                self.surface
            };
            SetDCBrushColor(dc, base);
            FillRect(dc, &area, brush);
            let focused = GetFocus() == item.hwndItem;
            if let Some(rgb) = preset(id) {
                let fill = theme::native(rgb);
                let ring = if focused {
                    self.text
                } else if hot || pressed {
                    self.accent
                } else {
                    base
                };
                round(dc, area, px(9), base, ring, px(2));
                InflateRect(&mut area, -px(4), -px(4));
                round(dc, area, px(6), fill, mix(fill, self.text, 25), px(1));
                if self.accent == fill {
                    let x = (area.left + area.right) / 2;
                    let y = (area.top + area.bottom) / 2;
                    let ink = theme::ink(fill);
                    line(
                        dc,
                        &[
                            (x - px(6), y),
                            (x - px(2), y + px(4)),
                            (x + px(6), y - px(4)),
                        ],
                        ink,
                        px(2),
                    );
                }
                RestoreDC(dc, saved);
                return;
            }
            let (edge, width) = if focused {
                (self.text, px(2))
            } else if !navigation && !primary {
                (mix(self.surface, self.text, 28), px(1))
            } else {
                (color, 0)
            };
            round(dc, area, px(8), color, edge, width);
            let mut label = [0u16; 96];
            let len = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
            SetTextColor(
                dc,
                if IsWindowEnabled(item.hwndItem) == 0 {
                    self.muted
                } else if primary {
                    contrasting(color)
                } else {
                    self.text
                },
            );
            SetBkMode(dc, TRANSPARENT as i32);
            let action = home::icon(id, dc, &mut area, self.dpi);
            if self.section == home::PAGE {
                SelectObject(dc, SendMessageW(item.hwndItem, WM_GETFONT, 0, 0) as HGDIOBJ);
            }
            if navigation {
                area.left += px(14);
            } else if id == RECORDER {
                let y = (area.top + area.bottom) / 2;
                let mut icon = RECT {
                    left: area.left + px(12),
                    right: area.left + px(30),
                    top: y - px(9),
                    bottom: y + px(9),
                };
                round(dc, icon, px(9), color, self.text, px(2));
                InflateRect(&mut icon, -px(5), -px(5));
                round(dc, icon, px(4), self.text, self.text, 0);
                area.left += px(30);
            }
            let align = if navigation || action {
                DT_LEFT
            } else {
                DT_CENTER
            };
            DrawTextW(
                dc,
                label.as_ptr(),
                len,
                &mut area,
                DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | align,
            );
            RestoreDC(dc, saved);
        }
    }

    fn draw_background(self, hwnd: HWND) {
        // SAFETY: client painting uses one BeginPaint/EndPaint pair. Window
        // clips its children and DC_BRUSH remains owned by Windows.
        unsafe {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut paint);
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(dc, self.background);
            FillRect(dc, &paint.rcPaint, brush);
            if self.section == home::PAGE {
                EndPaint(hwnd, &paint);
                return;
            }
            let mut rail = RECT::default();
            GetClientRect(hwnd, &mut rail);
            let pan = settings_layout::pan();
            rail.right = scale(202 - pan, self.dpi);
            SetDCBrushColor(dc, self.surface);
            FillRect(dc, &rail, brush);
            settings_layout::paint(hwnd, dc, self);
            let indicator = settings_layout::indicator(hwnd, self.indicator);
            let bar = RECT {
                left: scale(12 - pan, self.dpi),
                right: scale(16 - pan, self.dpi),
                top: scale(indicator, self.dpi),
                bottom: scale(indicator + 32, self.dpi),
            };
            round(dc, bar, scale(2, self.dpi), self.accent, self.accent, 0);
            EndPaint(hwnd, &paint);
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let style = PAINT.get();
    // SAFETY: Win32 supplies the window, live painting handles and message-
    // specific pointers for this synchronous invocation only. Posted commands
    // carry scalar IDs only and are validated in the outer loop.
    unsafe {
        match msg {
            WM_GETMINMAXINFO
                if lp != 0 && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME != 0 =>
            {
                settings_geometry::min_size(hwnd, &mut *(lp as *mut MINMAXINFO));
            }
            WM_SIZE if wp != SIZE_MINIMIZED as usize => settings_layout::resize(hwnd),
            WM_VSCROLL if lp == 0 => settings_layout::scroll(hwnd, SB_VERT, (wp & 0xffff) as i32),
            WM_HSCROLL if lp == 0 => settings_layout::scroll(hwnd, SB_HORZ, (wp & 0xffff) as i32),
            WM_MOUSEWHEEL => settings_layout::wheel(hwnd, wp),
            WM_DESTROY => {
                if (GENERAL..=FILES).contains(&style.section) {
                    settings_geometry::save(hwnd);
                }
                settings_layout::clear();
                PostQuitMessage(0);
            }
            kirizen::updates::DONE => {
                kirizen::updates::finish(true);
                if kirizen::updates::progress(russian()).is_none() {
                    SetDlgItemTextW(hwnd, UPDATE_STATUS, w!(""));
                    SetDlgItemTextW(
                        hwnd,
                        CHECK_UPDATES,
                        wide(tr(("Check for updates", "Проверить обновления"))).as_ptr(),
                    );
                }
            }
            WM_TIMER if wp == kirizen::updates::UPDATE_TIMER => {
                if let Some(text) = kirizen::updates::progress(russian()) {
                    SetDlgItemTextW(hwnd, UPDATE_STATUS, wide(&text).as_ptr());
                    SetDlgItemTextW(hwnd, CHECK_UPDATES, wide(tr(("Cancel", "Отмена"))).as_ptr());
                }
            }
            WM_COMMAND => {
                PostMessageW(hwnd, COMMAND, wp, 0);
            }
            WM_ACTIVATE if wp & 0xffff != WA_INACTIVE as usize => {
                PostMessageW(hwnd, REFRESH, 0, 0);
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_THEMECHANGED | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
                PostMessageW(hwnd, RETHEME, 0, 0);
            }
            WM_DPICHANGED if lp != 0 => {
                kirizen::identity::resize(hwnd, wp as u32 & 0xffff);
                let bounds = *(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    bounds.left,
                    bounds.top,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                PostMessageW(hwnd, RESCALE, 0, 0);
            }
            WM_PAINT => style.draw_background(hwnd),
            WM_ERASEBKGND => return 1,
            WM_MEASUREITEM if lp != 0 && combo(wp as i32) => {
                let info = &mut *(lp as *mut MEASUREITEMSTRUCT);
                info.itemHeight = scale(32, GetDpiForWindow(hwnd).max(96)) as u32;
                return 1;
            }
            WM_DRAWITEM if lp != 0 => {
                let item = *(lp as *const DRAWITEMSTRUCT);
                if matches!(item.CtlID as i32, SNIPPING_ICON | shortcut_ui::TEST_ICON) {
                    shortcut_ui::icon(item, style);
                } else if item.CtlType == ODT_COMBOBOX {
                    style.popup_item(item);
                } else {
                    style.draw_button(item);
                }
                return 1;
            }
            WM_CTLCOLORBTN | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let dc = wp as HDC;
                let id = GetDlgCtrlID(lp as HWND);
                let color = if id == SNIPPING_TITLE
                    || (style.section == BINDINGS
                        && matches!(
                            id,
                            SNIPPING_STATE | shortcut_ui::TEST_TITLE | shortcut_ui::TEST_DETAIL
                        )) {
                    shortcut_ui::band(lp as HWND, style)
                } else if id == BRAND || matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX) {
                    style.surface
                } else {
                    style.background
                };
                SetDCBrushColor(dc, color);
                SetBkColor(dc, color);
                SetTextColor(
                    dc,
                    if id == STATUS && (GENERAL..=FILES).contains(&style.section) {
                        shortcut_ui::saved_color(style)
                    } else if matches!(id, HELP | STARTUP_HELP | SNIPPING_HELP) || home::muted(id) {
                        style.muted
                    } else {
                        style.text
                    },
                );
                return GetStockObject(DC_BRUSH) as LRESULT;
            }

            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
    0
}

#[derive(Clone, Copy)]
struct Control {
    hwnd: HWND,
    id: i32,
    section: i32,
    bounds: [i32; 4],
}

struct Form {
    shortcut_test: Option<shortcut_ui::Trial>,
    hwnd: HWND,
    current: Settings,
    startup: Startup,
    controls: Vec<Control>,
    // On a language change, replay the fixed page definitions over their
    // existing HWNDs. The wizard has its own changing set of controls.
    relabel_at: Option<usize>,
    fonts: [HFONT; 4],
    initial_resident: bool,
    resident_edited: bool,
    retry_listener: bool,
    setup: Option<Setup>,
    slide: Option<(Instant, i32)>,
}

impl Drop for Form {
    fn drop(&mut self) {
        // SAFETY: this is the creating GUI thread. Tear down any surviving
        // children before deleting the private fonts that they borrow.
        unsafe {
            if IsWindow(self.hwnd) != 0 {
                DestroyWindow(self.hwnd);
            }
            for font in self.fonts {
                if !font.is_null() {
                    DeleteObject(font);
                }
            }
        }
    }
}

impl Form {
    fn child(
        &mut self,
        section: i32,
        id: i32,
        class: PCWSTR,
        label: &str,
        style: u32,
        bounds: [i32; 4],
    ) -> Result<HWND, ()> {
        if let Some(index) = &mut self.relabel_at {
            let control = self.controls.get(*index).ok_or(())?;
            if (control.section, control.id, control.bounds) != (section, id, bounds) {
                return Err(());
            }
            *index += 1;
            // Never replace edit text, even with an equivalent value. The
            // native edit owns its caret, selection, scroll and undo stack.
            if !field(id) && !combo(id) {
                // SAFETY: this live child copies the label synchronously.
                if unsafe { SetWindowTextW(control.hwnd, wide(label).as_ptr()) } == 0 {
                    return Err(());
                }
            }
            return Ok(control.hwnd);
        }
        // SAFETY: the parent lives on this thread. Native controls copy their
        // text, use an integer child ID and never borrow application state.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class,
                wide(label).as_ptr(),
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
        if hwnd.is_null() {
            return Err(());
        }
        // SAFETY: all controls are thread-local. The subclass has static
        // lifetime and drops its registration as the child is destroyed.
        if style & WS_TABSTOP != 0
            && unsafe { SetWindowSubclass(hwnd, Some(field_proc), 1, 0) } == 0
        {
            return Err(());
        }
        self.controls.push(Control {
            hwnd,
            id,
            section,
            bounds,
        });
        Ok(hwnd)
    }

    fn text(&mut self, page: i32, id: i32, label: &str, y: i32, height: i32) -> Result<(), ()> {
        self.child(page, id, w!("STATIC"), label, 0, [236, y, 478, height])?;
        Ok(())
    }

    fn check(&mut self, page: i32, id: i32, label: &str, y: i32, value: bool) -> Result<(), ()> {
        let hwnd = self.child(
            page,
            id,
            w!("BUTTON"),
            label,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [236, y, 478, 30],
        )?;
        // SAFETY: this HWND is a checkbox and the message takes a scalar.
        unsafe {
            SendMessageW(hwnd, BM_SETCHECK, value as usize, 0);
        }
        Ok(())
    }

    fn combo(
        &mut self,
        page: i32,
        id: i32,
        labels: &[&str],
        index: usize,
        x: i32,
        y: i32,
    ) -> Result<(), ()> {
        let width = match id {
            UPDATES | SNIPPING => 470,
            ACTION if page == CAPTURE => 184,
            MODE => 156,
            DELAY => 106,
            _ => 210,
        };
        let hwnd = self.child(
            page,
            id,
            w!("COMBOBOX"),
            "",
            WS_TABSTOP
                | WS_VSCROLL
                | (CBS_DROPDOWNLIST | CBS_HASSTRINGS | CBS_OWNERDRAWFIXED) as u32,
            [x, y, width, 270],
        )?;
        // SAFETY: this owned dropdown copies each string synchronously. Its
        // long key list and other language-independent lists stay untouched.
        unsafe {
            if self.relabel_at.is_some() {
                if matches!(id, MODIFIER | KEY | FORMAT) {
                    return Ok(());
                }
                SendMessageW(hwnd, CB_RESETCONTENT, 0, 0);
            }
            for label in labels {
                if SendMessageW(hwnd, CB_ADDSTRING, 0, wide(label).as_ptr() as LPARAM) < 0 {
                    return Err(());
                }
            }
            if SendMessageW(hwnd, CB_SETCURSEL, index, 0) < 0 {
                return Err(());
            }
        }
        Ok(())
    }

    fn edit(
        &mut self,
        page: i32,
        id: i32,
        label: &str,
        x: i32,
        y: i32,
        width: i32,
    ) -> Result<(), ()> {
        let hwnd = self.child(
            page,
            id,
            w!("EDIT"),
            label,
            WS_TABSTOP | ES_AUTOHSCROLL as u32,
            [x, y, width, 28],
        )?;
        // SAFETY: scalar limit, in UTF-16 code units.
        unsafe {
            SendMessageW(
                hwnd,
                EM_SETLIMITTEXT,
                if id == ACCENT { 8 } else { 32768 },
                0,
            );
        }
        Ok(())
    }

    fn language(&mut self, page: i32, cfg: &Settings) -> Result<(), ()> {
        self.text(page, 0, tr(key::LANGUAGE), 87, 23)?;
        self.combo(
            page,
            LANGUAGE,
            &[tr(key::SYSTEM), "English", "Русский"],
            LANGUAGES
                .iter()
                .position(|v| *v == cfg.language)
                .ok_or(())?,
            236,
            114,
        )?;
        Ok(())
    }

    fn modes(
        &mut self,
        page: i32,
        running: bool,
        tray: bool,
        startup: Option<bool>,
    ) -> Result<(), ()> {
        self.check(
            page,
            RESIDENT,
            tr(key::KEEP_THE_HOTKEY_LISTENER_RUNNING),
            164,
            running,
        )?;
        self.check(page, TRAY, tr(key::SHOW_A_TRAY_ICON_WHILE), 205, tray)?;
        self.check(
            page,
            STARTUP,
            tr(key::START_THE_LISTENER_WHEN_I),
            246,
            startup.unwrap_or(false),
        )?;
        // SAFETY: this live child is owned by our GUI thread.
        unsafe {
            EnableWindow(GetDlgItem(self.hwnd, STARTUP), startup.is_some() as i32);
        }
        self.text(
            page,
            STARTUP_HELP,
            startup_help(self.startup, page != GENERAL),
            292,
            86,
        )
    }

    fn action(&mut self, page: i32, cfg: &Settings) -> Result<(), ()> {
        self.child(
            page,
            0,
            w!("STATIC"),
            if page == CAPTURE {
                tr(("Default action", "Действие"))
            } else {
                tr(key::DEFAULT_ACTION)
            },
            0,
            [236, 87, if page == CAPTURE { 184 } else { 220 }, 23],
        )?;
        self.combo(
            page,
            ACTION,
            &action_labels(),
            ACTIONS.iter().position(|v| *v == cfg.action).ok_or(())?,
            236,
            114,
        )?;
        Ok(())
    }

    fn auto_save(&mut self, page: i32, cfg: &Settings, top: i32) -> Result<(), ()> {
        self.check(
            page,
            AUTO_SAVE,
            tr((
                "Auto-save by default on Copy",
                "Автосохранение при копировании по умолчанию",
            )),
            top,
            cfg.auto_save,
        )?;
        self.check(
            page,
            REMEMBER_AUTO_SAVE,
            tr(match cfg.last_auto_save {
                Some(true) => (
                    "Remember auto-save · last on",
                    "Помнить автосохранение · включено",
                ),
                Some(false) => (
                    "Remember auto-save · last off",
                    "Помнить автосохранение · выключено",
                ),
                None => ("Remember auto-save", "Помнить автосохранение"),
            }),
            top + 31,
            cfg.remember_auto_save,
        )
    }

    fn bindings(&mut self, page: i32, cfg: &Settings) -> Result<(), ()> {
        self.text(page, 0, tr(key::CAPTURE_SHORTCUT), 69, 21)?;
        let labels = MODIFIERS.map(|(_, v)| v);
        self.combo(
            page,
            MODIFIER,
            &labels,
            MODIFIERS
                .iter()
                .position(|(m, _)| *m == cfg.hotkey.modifiers)
                .ok_or(())?,
            236,
            92,
        )?;
        let labels: Vec<_> = keys()
            .map(|k| {
                if k >= 0x70 {
                    format!("F{}", k - 0x6f)
                } else {
                    (k as u8 as char).to_string()
                }
            })
            .collect();
        self.combo(
            page,
            KEY,
            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
            keys().position(|k| k == cfg.hotkey.key).ok_or(())?,
            464,
            92,
        )?;
        self.check(
            page,
            PRINT,
            tr((
                "Also try Print Screen · experimental",
                "Также пробовать Print Screen · эксперимент",
            )),
            132,
            cfg.print_screen,
        )?;
        self.snipping_controls(page, cfg)?;
        self.child(
            page,
            RESTORE,
            w!("BUTTON"),
            tr(("Reset Kirizen shortcuts", "Сбросить сочетания Kirizen")),
            WS_TABSTOP | BS_OWNERDRAW as u32,
            [236, 396, 275, 36],
        )?;
        if page == BINDINGS {
            self.child(
                page,
                SELECTION_HELP,
                w!("BUTTON"),
                tr(key::DURING_SELECTION),
                WS_TABSTOP | BS_OWNERDRAW as u32,
                [523, 396, 187, 36],
            )?;
        }
        Ok(())
    }

    fn clipboard(&mut self, page: i32, cfg: &Settings, top: i32) -> Result<(), ()> {
        self.text(page, 0, tr(key::CLIPBOARD_ACCESS), top, 24)?;
        self.check(
            page,
            CLIP_HISTORY,
            tr((
                "Allow screenshots in clipboard history (Win+V)",
                "Разрешить снимки в журнале буфера обмена (Win+V)",
            )),
            top + 28,
            cfg.clipboard_history,
        )?;
        self.check(
            page,
            CLIP_CLOUD,
            tr((
                "Allow cloud sync across Windows devices",
                "Разрешить синхронизацию снимков через облако",
            )),
            top + 65,
            cfg.clipboard_cloud,
        )?;
        self.text(page, HELP, tr((
            "Windows settings stay unchanged. Kirizen asks Windows to exclude text from both. Other apps can read the clipboard. With sync off, CopyQ may treat images as secret.",
            "Параметры Windows не меняются. Для текста запрашиваем исключение из журнала и облака. Буфер доступен другим программам. Без синхронизации CopyQ может считать снимок секретным.",
        )), top+103, 80)
    }

    fn updates(&mut self, page: i32, cfg: &Settings, top: i32) -> Result<(), ()> {
        self.text(page, 0, tr(("Updates", "Обновления")), top, 24)?;
        self.combo(
            page,
            UPDATES,
            &update_labels(),
            cfg.updates.into(),
            236,
            top + 28,
        )?;
        self.check(
            page,
            EARLY,
            tr((
                "Early access (Stable + prereleases)",
                "Ранний доступ (стабильные и тестовые версии)",
            )),
            top + 67,
            cfg.early_access,
        )?;
        self.text(page, HELP, tr((
            "Off selects Stable. Apply changes before checking. Launch checks only notify. Setup always requires manual installation.",
            "Без флажка — стабильные версии. Сначала примените изменения. При запуске — только уведомление. Setup запускается вручную.",
        )), top+102, 68)
    }

    fn appearance(&mut self, page: i32, cfg: &Settings) -> Result<(), ()> {
        let system = tr(key::SYSTEM_LABEL);
        self.text(page, 0, tr(key::THEME), 87, 23)?;
        self.combo(
            page,
            THEME,
            &[system, tr(key::LIGHT), tr(key::DARK)],
            THEMES.iter().position(|v| *v == cfg.theme).ok_or(())?,
            236,
            114,
        )?;
        self.text(page, 0, tr(key::ACCENT_COLOR_RRGGBB), 165, 23)?;
        self.edit(page, ACCENT, &format!("#{:06X}", cfg.accent), 236, 194, 210)?;
        let button = WS_TABSTOP | BS_OWNERDRAW as u32;
        self.child(
            page,
            CHOOSE,
            w!("BUTTON"),
            tr(("Choose color…", "Выбрать цвет…")),
            button,
            [458, 191, 248, 34],
        )?;
        for (index, rgb) in PRESETS.iter().enumerate() {
            let i = index as i32;
            self.child(
                page,
                SWATCH + i,
                w!("BUTTON"),
                &format!("#{rgb:06X}"),
                button,
                [232 + i * 69, 232, 64, 36],
            )?;
        }
        self.check(
            page,
            ANIMATIONS,
            tr(("Animate toolbar and settings", "Анимация панели и настроек")),
            277,
            cfg.animations,
        )?;
        self.check(
            page,
            SOUND,
            tr(key::PLAY_A_SYSTEM_SOUND_AFTER),
            316,
            cfg.sound,
        )?;
        self.text(
            page,
            HELP,
            tr(key::ANIMATIONS_RESPECT_REDUCED_MOTION_IN),
            356,
            64,
        )?;

        Ok(())
    }

    fn populate(&mut self) -> Result<(), ()> {
        let cfg = self.current.clone();
        let status = integration::listener_status();
        let running = matches!(status, Ok(Some(_)));
        self.initial_resident = running;
        self.resident_edited = false;
        self.retry_listener = status.is_err();
        let pages = [
            tr(key::GENERAL),
            tr(key::CAPTURE),
            tr(key::HOTKEYS),
            tr(key::APPEARANCE),
            tr(key::PRIVACY),
            tr(key::ABOUT),
            tr(("History and files", "История и файлы")),
        ];
        let button = WS_TABSTOP | BS_OWNERDRAW as u32;
        self.child(0, BRAND, w!("STATIC"), "Kirizen", 0, [32, 28, 155, 40])?;
        for (index, title) in pages.into_iter().enumerate() {
            let id = GENERAL + index as i32;
            self.child(
                0,
                id,
                w!("BUTTON"),
                title,
                button,
                [20, 88 + index as i32 * 48, 164, 42],
            )?;
            self.text(id, TITLE, title, 27, 42)?;
        }
        self.child(
            0,
            RECORDER,
            w!("BUTTON"),
            tr(("Recording", "Видеозапись")),
            button,
            [20, 439, 164, 40],
        )?;
        self.language(GENERAL, &cfg)?;
        self.child(
            GENERAL,
            NEW_CAPTURE,
            w!("BUTTON"),
            tr(("Take screenshot", "Сделать снимок")),
            button,
            [478, 114, 232, 36],
        )?;
        self.modes(GENERAL, running, cfg.tray, self.startup.editable())?;
        self.child(
            GENERAL,
            LISTENER_STATE,
            w!("STATIC"),
            Self::listener_label(running, status.is_err()),
            0,
            [236, 388, 232, 42],
        )?;
        self.child(
            GENERAL,
            RECOVER_LISTENER,
            w!("BUTTON"),
            self.listener_action(),
            button,
            [478, 379, 232, 38],
        )?;
        self.child(
            GENERAL,
            SETUP,
            w!("BUTTON"),
            tr(("Run setup again", "Пройти настройку")),
            button,
            [478, 429, 232, 38],
        )?;

        self.action(CAPTURE, &cfg)?;
        self.child(
            CAPTURE,
            0,
            w!("STATIC"),
            tr(("Capture mode", "Режим захвата")),
            0,
            [434, 87, 156, 23],
        )?;
        self.combo(
            CAPTURE,
            MODE,
            &[
                tr(("Region", "Область")),
                tr(("Window", "Окно")),
                tr(("Monitor", "Монитор")),
                tr(("All monitors", "Все экраны")),
                tr(("Freeform", "Лассо")),
            ],
            MODES.iter().position(|v| *v == cfg.mode).ok_or(())?,
            434,
            114,
        )?;
        self.child(
            CAPTURE,
            0,
            w!("STATIC"),
            tr(("Delay, s", "Задержка, с")),
            0,
            [604, 87, 106, 23],
        )?;
        self.combo(
            CAPTURE,
            DELAY,
            &[tr(("Off", "Нет")), "3", "5", "10"],
            DELAYS.iter().position(|v| *v == cfg.delay).ok_or(())?,
            604,
            114,
        )?;
        self.check(
            CAPTURE,
            REMEMBER_ACTION,
            tr(key::REMEMBER_CAPTURE_ACTION),
            155,
            cfg.remember_action,
        )?;
        self.auto_save(CAPTURE, &cfg, 186)?;
        self.text(
            CAPTURE,
            0,
            tr((
                r"Auto-save folder · leave blank for Pictures\Kirizen",
                r"Папка · по умолчанию Изображения\Kirizen",
            )),
            251,
            23,
        )?;
        self.edit(
            CAPTURE,
            FOLDER,
            cfg.directory
                .as_ref()
                .and_then(|d| d.to_str())
                .unwrap_or(""),
            236,
            275,
            474,
        )?;

        self.check(
            CAPTURE,
            HINTS,
            tr(key::SHOW_SHORTCUT_HINTS_DURING_SELECTION),
            309,
            cfg.hints,
        )?;
        self.check(
            CAPTURE,
            NOTICES,
            tr(key::NOTIFY_AFTER_CAPTURE),
            340,
            cfg.notifications,
        )?;
        self.child(
            CAPTURE,
            OPEN,
            w!("BUTTON"),
            tr(key::OPEN_PNG),
            button,
            [236, 378, 128, 32],
        )?;
        self.child(
            CAPTURE,
            ISOLATED,
            w!("BUTTON"),
            tr(("Isolated window…", "Отдельное окно…")),
            button,
            [370, 378, 176, 32],
        )?;
        self.child(
            CAPTURE,
            HDR_MONITOR,
            w!("BUTTON"),
            tr(("HDR monitor…", "HDR-экран…")),
            button,
            [552, 378, 158, 32],
        )?;
        self.bindings(BINDINGS, &cfg)?;
        self.appearance(APPEARANCE, &cfg)?;
        self.text(PRIVACY, 0, tr(key::YOUR_IMAGES_STAY_LOCAL), 89, 25)?;
        self.text(
            PRIVACY,
            HELP,
            tr(key::KIRIZEN_FREEZES_ALL_VISIBLE_DISPLAYS),
            126,
            112,
        )?;
        self.clipboard(PRIVACY, &cfg, 229)?;
        self.text(
            ABOUT,
            0,
            &format!(
                "Kirizen  {}    ·    MIT  ·  © 2026 Mai-kun",
                env!("CARGO_PKG_VERSION")
            ),
            81,
            28,
        )?;
        self.text(
            ABOUT,
            HELP,
            tr(("Capture screenshots, edit images and record your screen as MP4 or GIF. These tools work offline.",
                "Делайте снимки экрана, редактируйте изображения и записывайте экран в MP4 или GIF. Эти функции работают без интернета.")),
            112,
            59,
        )?;
        self.updates(ABOUT, &cfg, 178)?;
        self.child(
            ABOUT,
            CHECK_UPDATES,
            w!("BUTTON"),
            tr(("Check for updates", "Проверить обновления")),
            button,
            [236, 357, 236, 38],
        )?;

        self.child(
            ABOUT,
            UPDATE_STATUS,
            w!("STATIC"),
            "",
            0,
            [480, 360, 232, 55],
        )?;
        self.check(
            FILES,
            HISTORY,
            tr((
                "Keep local screenshot history in Kirizen",
                "Хранить историю снимков в Kirizen на устройстве",
            )),
            78,
            cfg.history,
        )?;
        self.text(
            FILES,
            HELP,
            tr((
                "Off by default. Anyone with access to Kirizen-History-v1 beside settings.ini can see the originals, even after redaction or a canceled save. Turning history off keeps past images.",
                "По умолчанию выключено. Оригиналы видны всем с доступом к папке Kirizen-History-v1 рядом с settings.ini даже после скрытия данных или отмены сохранения. Отключение не очистит историю.",
            )),
            116,
            84,
        )?;
        self.child(
            FILES,
            0,
            w!("STATIC"),
            tr(("Keep 1–200 entries", "Хранить 1–200 снимков")),
            0,
            [236, 214, 190, 24],
        )?;
        self.edit(FILES, LIMIT, &cfg.history_limit.to_string(), 428, 211, 64)?;
        self.child(
            FILES,
            BROWSE,
            w!("BUTTON"),
            tr(("Open history", "Открыть историю")),
            button,
            [510, 206, 196, 38],
        )?;
        self.text(
            FILES,
            0,
            tr((
                "Automatic filename · UTC",
                "Имя файла при автосохранении · UTC",
            )),
            266,
            22,
        )?;
        self.edit(FILES, TEMPLATE, &cfg.template, 236, 292, 470)?;
        self.text(
            FILES,
            HELP,
            "{date}   {time}   {width}   {height}   {mode}   {seq}",
            327,
            24,
        )?;
        self.child(
            FILES,
            0,
            w!("STATIC"),
            tr(("File format", "Формат файла")),
            0,
            [236, 360, 210, 22],
        )?;
        self.combo(
            FILES,
            FORMAT,
            &[
                "PNG",
                tr(("JPEG · white matte", "JPEG · белый фон")),
                "WebP",
            ],
            FORMATS.iter().position(|v| *v == cfg.format).ok_or(())?,
            236,
            386,
        )?;
        self.child(
            FILES,
            0,
            w!("STATIC"),
            tr(("JPEG quality · 1–100", "Качество JPEG · 1–100")),
            0,
            [478, 360, 232, 22],
        )?;
        self.edit(FILES, QUALITY, &cfg.quality.to_string(), 478, 389, 90)?;

        self.child(0, STATUS, w!("STATIC"), "", 0, [236, 447, 194, 30])?;
        self.child(
            0,
            IDOK,
            w!("BUTTON"),
            tr(key::APPLY),
            button,
            [440, 439, 128, 40],
        )?;
        self.child(
            0,
            IDCANCEL,
            w!("BUTTON"),
            tr(key::CLOSE),
            button,
            [582, 439, 128, 40],
        )?;
        Ok(())
    }

    fn layout(&mut self) -> Result<(), ()> {
        // SAFETY: current GUI thread owns all live controls. Replace fonts
        // only after creating the new set. Children borrow them until the
        // next WM_SETFONT or destruction. Coordinates are bounded design units.
        unsafe {
            let dpi = GetDpiForWindow(self.hwnd);
            if dpi == 0 {
                return Err(());
            }
            let fonts = [
                (16, FW_NORMAL),
                (24, FW_SEMIBOLD),
                (15, FW_NORMAL),
                (17, FW_SEMIBOLD),
            ]
            .map(|(height, weight)| {
                CreateFontW(
                    -scale(height, dpi),
                    0,
                    0,
                    0,
                    weight as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    w!("Segoe UI"),
                )
            });
            if fonts.iter().any(|f| f.is_null()) {
                for f in fonts {
                    if !f.is_null() {
                        DeleteObject(f);
                    }
                }
                return Err(());
            }
            PAINT.set(Paint { dpi, ..PAINT.get() });
            for control in &self.controls {
                let [x, y, w, h] = control.bounds.map(|v| scale(v, dpi));
                let font = match control.id {
                    TITLE | BRAND => fonts[1],
                    0 if control.section == BINDINGS && control.bounds[1] == 164 => fonts[3],
                    SNIPPING_TITLE | shortcut_ui::TEST_TITLE | shortcut_ui::SAVED => fonts[3],
                    STATUS if control.section == 0 => fonts[3],
                    HELP
                    | STARTUP_HELP
                    | SNIPPING_STATE
                    | SNIPPING_HELP
                    | shortcut_ui::TEST_DETAIL
                    | STATUS => fonts[2],
                    _ => fonts[0],
                };
                SendMessageW(control.hwnd, WM_SETFONT, font as WPARAM, 0);
                if combo(control.id) {
                    SendMessageW(control.hwnd, CB_SETITEMHEIGHT, 0, scale(32, dpi) as LPARAM);
                    SendMessageW(
                        control.hwnd,
                        CB_SETITEMHEIGHT,
                        usize::MAX,
                        scale(30, dpi) as LPARAM,
                    );
                } else if field(control.id) {
                    SendMessageW(
                        control.hwnd,
                        EM_SETMARGINS,
                        (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                        (scale(8, dpi) * 0x10001) as LPARAM,
                    );
                }
                MoveWindow(control.hwnd, x, y, w, h, 0);
            }
            settings_layout::resize(self.hwnd);
            for f in std::mem::replace(&mut self.fonts, fonts) {
                if !f.is_null() {
                    DeleteObject(f);
                }
            }
            RedrawWindow(
                self.hwnd,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_ERASE,
            );
        }
        Ok(())
    }

    fn colors(&self, theme: Theme, accent: u32) {
        let p = theme::palette(theme, accent);
        PAINT.set(Paint {
            background: p.background,
            surface: p.surface,
            text: p.text,
            muted: p.muted,
            accent: p.accent,
            ..PAINT.get()
        });
        let dark = i32::from(p.dark);
        // SAFETY: DWM reads exactly one live BOOL. If unsupported, leave the
        // system frame intact. Redraw applies to the window and its children.
        unsafe {
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                std::ptr::from_ref(&dark).cast(),
                size_of::<i32>() as u32,
            );
            RedrawWindow(
                self.hwnd,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_ERASE,
            );
        }
    }

    fn navigate(&mut self, section: i32, animate: bool) {
        self.stop_shortcut_test();
        self.refresh_snipping(section);
        let before = PAINT.get();
        let first = if self.setup.is_some() {
            WELCOME
        } else {
            GENERAL
        };
        let target = 93 + 48 * (section - first);
        // SAFETY: timer belongs to this window and posts WM_TIMER only.
        // No callback borrows the form. Hidden controls are skipped by the
        // dialog manager and cannot retain focus after page changes.
        unsafe {
            KillTimer(self.hwnd, 1);
            let motion = animate
                && before.section != section
                && theme::motion(self.checked(ANIMATIONS))
                && SetTimer(self.hwnd, 1, 16, None) != 0;
            self.slide = motion.then(|| (Instant::now(), before.indicator));
            let indicator = if motion { before.indicator } else { target };
            PAINT.set(Paint {
                indicator,
                section,
                ..before
            });
            settings_layout::show(self, section);
            for c in &self.controls {
                ShowWindow(
                    c.hwnd,
                    if c.section == 0 || c.section == section {
                        SW_SHOWNA
                    } else {
                        SW_HIDE
                    },
                );
            }
            let focus = if self.setup.is_some() {
                wizard::focus(section)
            } else {
                section
            };
            SetFocus(GetDlgItem(self.hwnd, focus));
            RedrawWindow(
                self.hwnd,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_ERASE,
            );
        }
    }

    fn tick(&mut self) {
        let Some((start, from)) = self.slide else {
            return;
        };
        let paint = PAINT.get();
        let to = 93 + 48 * (paint.section - GENERAL);
        let progress = (start.elapsed().as_secs_f32() / 0.14).min(1.0);
        let indicator = to - ((to - from) as f32 * (1. - progress).powi(3)).round() as i32;
        PAINT.set(Paint { indicator, ..paint });
        // SAFETY: update only the narrow marker lane. Stop immediately at
        // rest. No painting or timer traffic in static windows.
        unsafe {
            if indicator == to {
                KillTimer(self.hwnd, 1);
                self.slide = None;
            }
            let lane = RECT {
                left: 0,
                top: 0,
                right: scale(19, paint.dpi),
                bottom: scale(413, paint.dpi),
            };
            InvalidateRect(self.hwnd, &lane, 0);
        }
    }

    fn selected(&self, id: i32) -> usize {
        // SAFETY: read-only scalar query to an owned native combo box.
        unsafe { SendDlgItemMessageW(self.hwnd, id, CB_GETCURSEL, 0, 0) as usize }
    }

    fn checked(&self, id: i32) -> bool {
        // SAFETY: read-only scalar query to an owned native checkbox.
        unsafe { SendDlgItemMessageW(self.hwnd, id, BM_GETCHECK, 0, 0) == 1 }
    }

    fn value(&self, id: i32) -> Option<String> {
        // SAFETY: the live edit belongs to this thread. Reject truncation,
        // oversized text and invalid UTF-16 before applying any changes.
        unsafe {
            let hwnd = GetDlgItem(self.hwnd, id);
            let len = GetWindowTextLengthW(hwnd);
            if hwnd.is_null() || !(0..=32768).contains(&len) {
                return None;
            }
            let mut buffer = vec![0u16; len as usize + 1];
            if GetWindowTextW(hwnd, buffer.as_mut_ptr(), len + 1) != len {
                return None;
            }
            String::from_utf16(&buffer[..len as usize]).ok()
        }
    }

    fn accent(&self) -> Option<u32> {
        let color = self.value(ACCENT)?;
        let digits = color.strip_prefix('#').unwrap_or(&color);
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(digits, 16).ok()
    }

    fn preview(&self) {
        if let Some(setup) = &self.setup
            && PAINT.get().section != wizard::STYLE_STEP
        {
            self.colors(setup.draft.theme, setup.draft.accent);
            return;
        }
        if let Some(theme) = THEMES.get(self.selected(THEME)) {
            self.colors(*theme, self.accent().unwrap_or(self.current.accent));
        }
    }

    fn hotkey(&self) -> Result<Hotkey, &'static str> {
        let invalid = tr(key::CHOOSE_A_VALUE_FOR_EACH);
        let hotkey = Hotkey {
            modifiers: MODIFIERS.get(self.selected(MODIFIER)).ok_or(invalid)?.0,
            key: keys().nth(self.selected(KEY)).ok_or(invalid)?,
        };
        if !hotkey.valid() {
            return Err(tr(key::USE_TWO_MODIFIERS_WITH_LETTERS));
        }
        Ok(hotkey)
    }

    fn policy(&self) -> Result<u8, &'static str> {
        match self.selected(UPDATES) {
            v @ 0..=2 => Ok(v as u8),
            _ => Err(tr(key::CHOOSE_A_VALUE_FOR_EACH)),
        }
    }

    fn read(&self) -> Result<Settings, &'static str> {
        let invalid = tr(key::CHOOSE_A_VALUE_FOR_EACH);
        let hotkey = self.hotkey()?;
        let folder = self.value(FOLDER).ok_or(invalid)?;
        let directory = (!folder.is_empty()).then(|| PathBuf::from(&folder));
        if directory
            .as_ref()
            .is_some_and(|p| !p.is_absolute() || folder.as_bytes().get(1) != Some(&b':'))
        {
            return Err(tr(key::ENTER_A_FULL_LOCAL_FOLDER));
        }
        let template = self.value(TEMPLATE).ok_or(invalid)?;
        if !kirizen::naming::valid(&template) {
            return Err(tr((
                "Check the name template in History and files.",
                "Проверьте шаблон имени в разделе «История и файлы».",
            )));
        }
        let quality = self
            .value(QUALITY)
            .and_then(|v| v.parse::<u8>().ok())
            .filter(|v| (1..=100).contains(v))
            .ok_or(tr((
                "JPEG quality must be 1–100.",
                "Качество JPEG должно быть от 1 до 100.",
            )))?;
        let history_limit = self
            .value(LIMIT)
            .and_then(|v| v.parse::<u16>().ok())
            .filter(|v| (1..=200).contains(v))
            .ok_or(tr((
                "History limit must be 1–200.",
                "Число снимков должно быть от 1 до 200.",
            )))?;
        Ok(Settings {
            // Opening Updates from Home must not silently finish setup.
            onboarded: self.current.onboarded,
            print_screen: self.checked(PRINT),
            snipping_hook: self.selected(SNIPPING) == 2,
            snipping_register_only: self.selected(SNIPPING) == 1,
            action_panel: self.current.action_panel,
            remember_action: self.checked(REMEMBER_ACTION),
            last_action: self.current.last_action,
            auto_save: self.checked(AUTO_SAVE),
            remember_auto_save: self.checked(REMEMBER_AUTO_SAVE),
            last_auto_save: self.current.last_auto_save,
            mode: *MODES.get(self.selected(MODE)).ok_or(invalid)?,
            format: *FORMATS.get(self.selected(FORMAT)).ok_or(invalid)?,
            clipboard_history: self.checked(CLIP_HISTORY),
            clipboard_cloud: self.checked(CLIP_CLOUD),
            updates: self.policy()?,
            early_access: self.checked(EARLY),
            history: self.checked(HISTORY),
            history_limit,
            quality,
            template,
            language: *LANGUAGES.get(self.selected(LANGUAGE)).ok_or(invalid)?,
            theme: *THEMES.get(self.selected(THEME)).ok_or(invalid)?,
            accent: self
                .accent()
                .ok_or(tr(key::ENTER_SIX_HEXADECIMAL_DIGITS_FOR))?,
            action: *ACTIONS.get(self.selected(ACTION)).ok_or(invalid)?,
            delay: *DELAYS.get(self.selected(DELAY)).ok_or(invalid)?,
            hotkey,
            // A stop while Settings has focus can leave a stale checked box.
            // An explicit choice still counts when it matches the opening value.
            resident: if self.resident_edited || self.checked(RESIDENT) != self.initial_resident {
                self.checked(RESIDENT)
            } else {
                integration::running()
            },
            tray: self.checked(TRAY),
            hints: self.checked(HINTS),
            notifications: self.checked(NOTICES),
            animations: self.checked(ANIMATIONS),
            sound: self.checked(SOUND),
            directory,
        })
    }

    fn apply(&mut self) -> Result<(), ()> {
        let next = match self.read() {
            Ok(v) => v,
            Err(e) => {
                error(e);
                return Ok(());
            }
        };
        self.commit(next, self.startup.editable().map(|_| self.checked(STARTUP)))
    }

    fn commit(&mut self, mut next: Settings, requested: Option<bool>) -> Result<(), ()> {
        self.stop_shortcut_test();
        self.refresh_snipping(PAINT.get().section);
        // A newly selected default takes effect on the next capture. Do not
        // resurrect an old toolbar override after turning remembering off.
        if !next.remember_action || next.action != self.current.action {
            next.last_action = None;
        }
        if !next.remember_auto_save || next.auto_save != self.current.auto_save {
            next.last_auto_save = None;
        }
        if next.snipping_hook && !self.current.snipping_hook && !shortcut_ui::consent() {
            if self.setup.is_some() {
                self.keep_standard_in_setup()?;
            } else {
                self.choose_snipping(1);
            }
            return Ok(());
        }
        if next.print_screen
            && !self.current.print_screen
            && !ask(
                self.hwnd,
                tr((
                    "Try Print Screen when the listener runs? First turn off its screen snipping option in Windows Accessibility → Keyboard. Windows may still copy the entire screen. Kirizen will not change Windows settings.",
                    "Пробовать Print Screen в фоновом режиме? Сначала отключите запуск «Ножниц» в параметрах Windows → Специальные возможности → Клавиатура. Windows может скопировать весь экран. Kirizen не меняет параметры Windows.",
                )),
            )
        {
            return Ok(());
        }
        if next.updates == 2
            && self.current.updates != 2
            && !ask(
                self.hwnd,
                tr((
                    "Allow verified updates to download and install without asking again when Settings closes? Portable only. Setup is always manual. Change this in About.",
                    "Загружать и устанавливать проверенные обновления без запроса при закрытии настроек? Только для Portable. Setup запускается вручную. Изменить выбор можно в разделе «О программе».",
                )),
            )
        {
            return Ok(());
        }
        let startup =
            requested.filter(|v| self.startup.editable().is_some_and(|before| *v != before));
        if let Some(enable) = startup {
            let prompt = if enable {
                tr(key::ALLOW_WINDOWS_TO_START_THE)
            } else {
                tr(key::REMOVE_THE_KIRIZEN_LISTENER_FROM)
            };
            if !kirizen::notice::confirm(
                prompt,
                tr(("Windows startup", "Автозапуск Windows")),
                if enable {
                    tr(("Enable startup", "Включить"))
                } else {
                    tr(("Disable startup", "Выключить"))
                },
                tr(("Cancel", "Отмена")),
            ) {
                return Ok(());
            }
        }
        if let Err(message) = integration::apply(&self.current, &next, startup) {
            if self.setup.is_none() {
                self.retry_listener = next.resident;
                self.refresh_listener();
            } else {
                self.refresh_snipping(PAINT.get().section);
            }
            error(message);
            return Ok(());
        }
        if let Some(enabled) = startup {
            self.startup = if enabled {
                Startup::Owned
            } else {
                Startup::Off
            };
        }
        let language_changed = self.current.language != next.language;
        if self.current.notifications && !next.notifications {
            // Only a committed opt-out requests cleanup, never initialization.
            let _ = integration::forget_notifications();
        }
        self.current = next;
        if self.setup.take().is_some() {
            // Finish switches from wizard pages to the actual Settings form.
            self.rebuild(GENERAL)?;
        } else if language_changed {
            set_language(self.current.language);
            // SAFETY: the title is copied by our own top-level window.
            unsafe {
                SetWindowTextW(self.hwnd, wide(tr(key::KIRIZEN_SETTINGS)).as_ptr());
            }
            self.relabel_at = Some(0);
            self.populate()?;
            self.refresh_snipping(PAINT.get().section);
            if self.relabel_at.take() != Some(self.controls.len()) {
                return Err(());
            }
        } else {
            // Edits, toggles, and the live appearance preview already show
            // the committed values. Refresh only externally mutable state.
            self.resident_edited = false;
            self.retry_listener = false;
            self.refresh_listener();
        }
        if PAINT.get().section == BINDINGS {
            // SAFETY: this live page owns the details being revealed.
            settings_layout::reveal(self.hwnd, unsafe { GetDlgItem(self.hwnd, SNIPPING_STATE) });
        }
        // SAFETY: the status label belongs to this window. Keep focus and
        // navigation intact, including when Enter was pressed in an edit.
        unsafe {
            let saved = if PAINT.get().section == BINDINGS {
                tr(("Settings saved", "Настройки сохранены"))
            } else {
                tr(key::SAVED)
            };
            SetDlgItemTextW(self.hwnd, STATUS, wide(saved).as_ptr());
        }
        Ok(())
    }

    fn clear_controls(&mut self, title: &str) {
        settings_layout::clear();
        // SAFETY: destruction occurs outside all child callbacks. The parent
        // window and its fonts remain live throughout the rebuild.
        unsafe {
            for c in self.controls.drain(..) {
                DestroyWindow(c.hwnd);
            }
            SetWindowTextW(self.hwnd, wide(title).as_ptr());
        }
        PAINT.set(Paint {
            hover: 0,
            ..PAINT.get()
        });
    }

    fn rebuild(&mut self, section: i32) -> Result<(), ()> {
        set_language(self.current.language);
        self.clear_controls(tr(key::KIRIZEN_SETTINGS));
        self.populate()?;
        self.layout()?;
        self.colors(self.current.theme, self.current.accent);
        self.navigate(section, false);
        Ok(())
    }

    fn command(&mut self, wp: usize) -> Result<bool, ()> {
        let id = (wp & 0xffff) as i32;
        let event = (wp >> 16) as u32;
        if event == 0 && (id == CHOOSE || preset(id).is_some()) {
            let rgb = if let Some(value) = preset(id) {
                value
            } else {
                let accent = self.accent().unwrap_or(self.current.accent);
                let theme = THEMES
                    .get(self.selected(THEME))
                    .copied()
                    .unwrap_or(self.current.theme);
                let colors = theme::palette(theme, accent);
                let Some((rgb, _)) = kirizen::picker::choose(self.hwnd, accent, None, colors)
                else {
                    return Ok(true);
                };
                rgb
            };
            // SAFETY: the edit copies this UTF-16 string synchronously. Its normal
            // EN_CHANGE path updates the preview, including during onboarding.
            unsafe {
                SetDlgItemTextW(self.hwnd, ACCENT, wide(&format!("#{rgb:06X}")).as_ptr());
            }
            return Ok(true);
        }
        if (event == CBN_SELCHANGE && combo(id))
            || (event == EN_CHANGE && field(id))
            || (event == 0 && toggle(id))
            || (event == 0 && id == IDOK)
        {
            // SAFETY: clear the previous acknowledgement when editing a new draft.
            unsafe {
                SetDlgItemTextW(self.hwnd, STATUS, w!(""));
            }
        }
        if id == SNIPPING && event == CBN_SELCHANGE {
            self.snipping_help();
            return Ok(true);
        }
        if id == TEST_SHORTCUT && event == 0 {
            self.toggle_shortcut_test();
            return Ok(true);
        }
        if id == REFRESH_SHORTCUT && event == 0 {
            self.stop_shortcut_test();
            self.refresh_snipping(PAINT.get().section);
            return Ok(true);
        }
        if id == OPTIONS && event == 0 {
            kirizen::notice::show(
                tr((
                    "Kirizen first asks Windows to register Win+Shift+S (RegisterHotKey). Only the optional fallback uses a low-level keyboard hook. Windows can remove it silently. Choose the first option and apply to release Win+Shift+S alone. Ctrl+Alt+F9 stops this listener. Reset and apply restores Ctrl+Alt+F8 and stops the listener. Sign-in stays separate. For Print Screen, turn off snipping in Windows Settings → Accessibility → Keyboard first.",
                    "Сначала Kirizen запрашивает регистрацию Win+Shift+S в Windows (RegisterHotKey). Только резервный режим использует низкоуровневый перехват клавиш. Windows может снять его без предупреждения. Выберите первый вариант и примените, чтобы освободить только Win+Shift+S. Ctrl+Alt+F9 выключает фоновый режим. Сброс вернёт Ctrl+Alt+F8 и выключит фоновый режим. Автозапуск отдельно. Для Print Screen сначала отключите «Ножницы» в параметрах Windows → Специальные возможности → Клавиатура.",
                )),
                MB_ICONINFORMATION,
            );
            return Ok(true);
        }
        if self.setup.is_some() {
            if id == ABOUT && event == 0 {
                // A second launch requested Updates. Keep every draft control
                // intact and require confirmation before making a network request.
                if ask(
                    self.hwnd,
                    tr((
                        "Check for updates now? Your setup choices will stay open.",
                        "Проверить обновления сейчас? Выбранные параметры останутся в окне настройки.",
                    )),
                ) {
                    kirizen::updates::show(self.hwnd, russian());
                }
                return Ok(true);
            }
            return self.setup_command(id, event);
        }
        if toggle(id) && event == 0
            || combo(id) && event == CBN_SELCHANGE
            || field(id) && event == EN_CHANGE
        {
            // SAFETY: status child exists and receives a static empty string.
            unsafe {
                SetDlgItemTextW(self.hwnd, STATUS, w!(""));
            }
        }
        match id {
            NEW_CAPTURE if event == 0 => {
                // SAFETY: minimize our own window before the child freezes the desktop.
                unsafe {
                    ShowWindow(self.hwnd, SW_MINIMIZE);
                    DwmFlush();
                }
                if integration::capture().is_err() {
                    // SAFETY: the form remains live across the failed launch.
                    unsafe {
                        ShowWindow(self.hwnd, SW_RESTORE);
                    }
                    error(tr((
                        "Cannot start a screenshot.",
                        "Не удалось начать захват экрана.",
                    )))
                }
            }
            RESIDENT if event == 0 => self.resident_edited = true,
            RECOVER_LISTENER if event == 0 => self.recover_listener(),
            SETUP if event == 0 => self.open_setup()?,
            RESTORE if event == 0 => self.restore_shortcuts(),
            SELECTION_HELP if event == 0 => {
                kirizen::notice::show(tr(key::SELECTION_SHORTCUTS), MB_ICONINFORMATION);
            }
            CHECK_UPDATES if event == 0 => {
                if self.checked(EARLY) != self.current.early_access
                    && kirizen::updates::progress(russian()).is_none()
                {
                    error(tr((
                        "Apply the update channel first.",
                        "Сначала примените выбранный канал обновлений.",
                    )));
                } else {
                    kirizen::updates::show(self.hwnd, russian())
                }
            }
            RECORDER if event == 0 => {
                if integration::open_recorder().is_err() {
                    error(tr((
                        "Cannot open the screen recorder. Keep kirizen-recorder.exe beside kirizen-settings.exe.",
                        "Не удалось открыть запись экрана. Поместите kirizen-recorder.exe рядом с kirizen-settings.exe.",
                    )))
                }
            }
            BROWSE if event == 0 => {
                if integration::open_history().is_err() {
                    error(tr((
                        "Cannot open screenshot history.",
                        "Не удалось открыть историю снимков.",
                    )))
                }
            }
            HDR_MONITOR if event == 0 => {
                if integration::hdr_monitor().is_err() {
                    error(tr((
                        "Cannot start HDR capture.",
                        "Не удалось запустить захват HDR.",
                    )))
                }
            }
            ISOLATED if event == 0 => {
                if integration::isolated_window().is_err() {
                    error(tr((
                        "Cannot start window capture.",
                        "Не удалось запустить захват окна.",
                    )))
                }
            }
            OPEN if event == 0 => {
                if integration::open_png().is_err() {
                    error(tr(key::BAD_PNG))
                }
            }
            IDCANCEL => return Ok(false),
            IDOK if event == 0 => self.apply()?,
            GENERAL..=FILES if event == 0 => self.navigate(id, true),
            THEME if event == CBN_SELCHANGE => self.preview(),
            ACCENT if event == EN_CHANGE && self.accent().is_some() => self.preview(),
            _ => {}
        }
        Ok(true)
    }

    fn listener_label(running: bool, unavailable: bool) -> &'static str {
        if unavailable {
            tr(("Listener unavailable", "Фоновый режим недоступен"))
        } else if running {
            tr(key::LISTENER_ACTIVE)
        } else {
            tr(key::LISTENER_STOPPED)
        }
    }

    fn listener_action(&self) -> &'static str {
        if self.retry_listener {
            tr(("Retry", "Повторить"))
        } else if self.initial_resident {
            tr(("Restart listener", "Перезапустить"))
        } else {
            tr(("Start listener", "Запустить"))
        }
    }

    fn recover_listener(&mut self) {
        // Start and retry are idempotent. Only an explicit restart may stop
        // a responsive peer belonging to this copy. Leave draft edits alone.
        let restart = self.initial_resident && !self.retry_listener;
        let result = (|| {
            if restart && integration::listener_status()?.is_some() {
                integration::set_running(false)?;
            }
            integration::set_running(true)
        })();
        self.retry_listener = true;
        self.stop_shortcut_test();
        self.refresh_listener();
        self.refresh_snipping(BINDINGS);
        let success = result.is_ok() && self.initial_resident;
        let message = if success {
            tr(("Listener active", "Фоновый режим включён"))
        } else {
            tr(("Start failed", "Ошибка запуска"))
        };
        // SAFETY: the form owns the live feedback label.
        unsafe { SetDlgItemTextW(self.hwnd, STATUS, wide(message).as_ptr()) };
        if !success {
            error(
                result
                    .err()
                    .unwrap_or_else(|| tr(key::CANNOT_CONTACT_THIS_INSTALLATION_S)),
            );
        }
    }

    fn refresh_listener(&mut self) {
        self.refresh_snipping(PAINT.get().section);
        // Re-read on activation, without creating a key or generating a click.
        // An external change invalidates a draft against the previous owner.
        let status = integration::startup();
        if status != self.startup {
            self.startup = status;
            let checked = status.editable();
            // SAFETY: these General children live for the form's lifetime.
            unsafe {
                SendDlgItemMessageW(
                    self.hwnd,
                    STARTUP,
                    BM_SETCHECK,
                    checked.unwrap_or(false) as usize,
                    0,
                );
                EnableWindow(GetDlgItem(self.hwnd, STARTUP), checked.is_some() as i32);
                SetDlgItemTextW(
                    self.hwnd,
                    STARTUP_HELP,
                    wide(startup_help(status, false)).as_ptr(),
                );
            }
        }
        let state = integration::listener_status();
        let running = matches!(state, Ok(Some(_)));
        self.initial_resident = running;
        self.retry_listener = state.is_err() || (!running && self.retry_listener);
        let label = Self::listener_label(running, state.is_err());
        // SAFETY: these are our live General controls. Preserve a pending checkbox edit.
        unsafe {
            SetDlgItemTextW(self.hwnd, LISTENER_STATE, wide(label).as_ptr());
            SetDlgItemTextW(
                self.hwnd,
                RECOVER_LISTENER,
                wide(self.listener_action()).as_ptr(),
            );
            if !self.resident_edited && state.is_ok() && self.checked(RESIDENT) != running {
                SendDlgItemMessageW(self.hwnd, RESIDENT, BM_SETCHECK, running as usize, 0);
            }
        }
    }

    fn run(&mut self, page: i32) -> Result<(), ()> {
        let home = page == home::PAGE;
        let mut state = home::Status::default();
        if home {
            self.home(&mut state)?;
        } else if self.current.onboarded || page == ABOUT {
            self.rebuild(page)?;
        } else {
            self.open_setup()?;
        }
        // SAFETY: window created on this UI thread. MSG is initialized by
        // GetMessageW before dispatch. IsDialogMessageW supplies native tab,
        // button and Escape handling. No Rust pointers are held by Windows.
        unsafe {
            let maximized = !home && settings_geometry::restore(self.hwnd);
            ShowWindow(
                self.hwnd,
                if maximized {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_NORMAL
                },
            );
            // A capture handoff destroys the active popup before spawning us.
            // Use the launcher's one-time foreground grant for this first
            // show, never when applying changes or refreshing the controls.
            if !home {
                SetForegroundWindow(self.hwnd);
            }
            if home {
                SetFocus(GetDlgItem(self.hwnd, home::REGION));
            } else if self.setup.is_some() {
                SetFocus(GetDlgItem(self.hwnd, LANGUAGE));
            } else {
                SetFocus(GetDlgItem(self.hwnd, page));
                if page != ABOUT {
                    kirizen::updates::opportunistic(self.hwnd, russian(), self.current.updates);
                }
            }
            let mut msg = MSG::default();
            loop {
                match GetMessageW(&mut msg, null_mut(), 0, 0) {
                    -1 => return Err(()),
                    0 => return Ok(()),
                    _ => {}
                }
                if !home
                    && msg.message == WM_KEYDOWN
                    && msg.hwnd == GetFocus()
                    && GetParent(msg.hwnd) == self.hwnd
                {
                    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_NEXT, VK_PRIOR};
                    let key = msg.wParam as u16;
                    if matches!(key, VK_PRIOR | VK_NEXT)
                        && (!combo(GetDlgCtrlID(msg.hwnd))
                            || SendMessageW(msg.hwnd, CB_GETDROPPEDSTATE, 0, 0) == 0)
                    {
                        settings_layout::scroll(
                            self.hwnd,
                            SB_VERT,
                            if key == VK_PRIOR {
                                SB_PAGEUP
                            } else {
                                SB_PAGEDOWN
                            },
                        );
                        continue;
                    }
                    if key != VK_TAB {
                        settings_layout::reveal(self.hwnd, msg.hwnd);
                    }
                }
                if !home
                    && msg.message == WM_MOUSEWHEEL
                    && (msg.hwnd == self.hwnd || GetParent(msg.hwnd) == self.hwnd)
                    && (!combo(GetDlgCtrlID(msg.hwnd))
                        || SendMessageW(msg.hwnd, CB_GETDROPPEDSTATE, 0, 0) == 0)
                {
                    settings_layout::wheel(self.hwnd, msg.wParam);
                    continue;
                }
                if msg.hwnd == self.hwnd {
                    match msg.message {
                        COMMAND => {
                            if home {
                                if !self.home_command(msg.wParam, &mut state) {
                                    return Ok(());
                                }
                                continue;
                            }
                            if !self.command(msg.wParam)? {
                                return Ok(());
                            }
                            continue;
                        }
                        RETHEME if home => {
                            self.colors(self.current.theme, self.current.accent);
                            continue;
                        }
                        RETHEME => {
                            self.preview();
                            continue;
                        }
                        RESCALE => {
                            self.layout()?;
                            continue;
                        }
                        REFRESH | WM_TIMER if home => {
                            if IsIconic(self.hwnd) == 0 {
                                self.refresh_home(&mut state);
                            }
                            continue;
                        }
                        REFRESH => {
                            if self.setup.is_none() {
                                self.refresh_listener();
                            } else {
                                self.refresh_snipping(PAINT.get().section);
                            }
                            continue;
                        }
                        WM_TIMER if msg.wParam == shortcut_ui::TIMER => {
                            self.poll_shortcut();
                            continue;
                        }
                        WM_TIMER if msg.wParam == 1 => {
                            self.tick();
                            continue;
                        }
                        _ => {}
                    }
                }
                if !home
                    && msg.message == WM_KEYDOWN
                    && msg.wParam == VK_TAB as usize
                    && GetKeyState(VK_CONTROL as i32) < 0
                {
                    let back = GetKeyState(VK_SHIFT as i32) < 0;
                    if self.setup.is_some() {
                        let page = PAINT.get().section;
                        let target = if back { page - 1 } else { page + 1 };
                        if (WELCOME..=REVIEW).contains(&target) {
                            self.setup_command(target, 0)?;
                        }
                        continue;
                    }
                    let delta = if back { 6 } else { 1 };
                    self.navigate(GENERAL + (PAINT.get().section - GENERAL + delta) % 7, true);
                    continue;
                }
                // Owner-drawn buttons lack the native default-pushbutton style.
                // Enter on a focused navigation, Skip or Close button must
                // never fall through to an implicit Apply or Finish.
                if msg.message == WM_KEYDOWN
                    && msg.wParam == VK_RETURN as usize
                    && !msg.hwnd.is_null()
                    && GetFocus() == msg.hwnd
                    && GetParent(msg.hwnd) == self.hwnd
                    && GetWindowLongW(msg.hwnd, GWL_STYLE) & BS_TYPEMASK == BS_OWNERDRAW
                    && SendMessageW(msg.hwnd, WM_GETDLGCODE, 0, 0) & DLGC_BUTTON as isize != 0
                {
                    if msg.lParam & (1 << 30) == 0 {
                        SendMessageW(msg.hwnd, BM_CLICK, 0, 0);
                    }
                    continue;
                }
                if IsDialogMessageW(self.hwnd, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

fn settings() -> Result<(), ()> {
    let page = if std::env::args_os().skip(1).eq(["--home"]) {
        home::PAGE
    } else if std::env::args_os().skip(1).eq(["--updates"]) {
        ABOUT
    } else {
        GENERAL
    };
    let home = page == home::PAGE;
    let (class_name, instance, width, height) = if home {
        (
            w!("KirizenHome"),
            w!("Local\\KirizenHome_v1"),
            home::WIDTH,
            home::HEIGHT,
        )
    } else {
        (CLASS, w!("Local\\KirizenSettings_v1"), 746, 504)
    };
    // SAFETY: pin one session-local name. An existing name can only deny
    // launch. Never send settings or user data to the existing window.
    let _guard = unsafe {
        let mutex = CreateMutexW(null(), 0, instance);
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        if mutex.is_null() {
            return Err(());
        }
        let guard = OwnedHandle::from_raw_handle(mutex);
        if exists {
            if let Some((hwnd, _process)) = integration::existing_ui(home) {
                if page == ABOUT {
                    PostMessageW(hwnd, COMMAND, ABOUT as usize, 0);
                }
                if IsIconic(hwnd) != 0 {
                    ShowWindowAsync(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
            } else {
                error(tr((
                    "Another copy of Kirizen is opening or already open. Close it and try again.",
                    "Другая копия Kirizen запускается или уже открыта. Закройте её и повторите попытку.",
                )));
            }
            return Ok(());
        }
        guard
    };
    set_language(Language::System);
    let current = match config::load() {
        Ok(cfg) => cfg,
        // Keep Home and its Settings recovery route accessible. Never write
        // fallback values or start a listener with an unreadable profile.
        Err(_) if home => Settings::default(),
        Err(config::ConfigError::Invalid) => {
            if !ask(null_mut(), tr(key::SETTINGS_ARE_DAMAGED_KEEP_A)) {
                return Ok(());
            }
            config::recover().map_err(|_| ())?;
            config::load().map_err(|_| ())?
        }
        Err(_) => {
            error(tr(key::CANNOT_READ_SETTINGS_CHECK_THE));
            return Ok(());
        }
    };
    set_language(current.language);
    let startup = integration::startup();
    // SAFETY: set DPI awareness before creating windows. Register a process-
    // local class backed by a static procedure and a shared system cursor.
    // No application pointers cross into the native window.
    let hwnd = unsafe {
        if SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_null() {
            return Err(());
        }
        let class = WNDCLASSW {
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpfnWndProc: Some(procedure),
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(());
        }
        let dpi = GetDpiForSystem();
        let mut frame = RECT {
            left: 0,
            top: 0,
            right: scale(width, dpi),
            bottom: scale(height, dpi),
        };
        let style = if home { HOME_STYLE } else { STYLE };
        if AdjustWindowRectExForDpi(&mut frame, style, 0, 0, dpi) == 0 {
            return Err(());
        }
        CreateWindowExW(
            0,
            class_name,
            w!("Kirizen"),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            frame.right - frame.left,
            frame.bottom - frame.top,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        )
    };
    if hwnd.is_null() {
        return Err(());
    }
    // SAFETY: our new, hidden top-level window delegates WM_SETICON to Windows.
    unsafe { kirizen::identity::attach(hwnd) };
    Form {
        shortcut_test: None,
        hwnd,
        current,
        startup,
        controls: Vec::new(),
        relabel_at: None,
        fonts: [null_mut(); 4],
        initial_resident: false,
        resident_edited: false,
        retry_listener: false,
        setup: None,
        slide: None,
    }
    .run(page)
}

fn main() {
    if kirizen::updates::dispatch() {
        return;
    }
    if !kirizen::updates::lease() {
        return;
    }
    let result = settings();
    kirizen::updates::finish(false);
    if result.is_ok() && kirizen::updates::commit().is_err() {
        error(tr((
            "Could not start the updater. Check folder permissions and try again.",
            "Не удалось запустить обновление. Проверьте права на папку и повторите попытку.",
        )));
    }
    if result.is_err() {
        error(tr(key::CANNOT_OPEN_SETTINGS_CHECK_THE));
    }
}
