//! Short-lived native settings UI. No capture, hotkey or clipboard ownership.
#![windows_subsystem = "windows"]
#![deny(unsafe_op_in_unsafe_fn)]

use kirizen::locale::key;
use kirizen::{
    config::{self, Action, Hotkey, Language, Settings, Theme},
    integration,
    locale::{error, set_language, tr},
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
            Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::*,
        },
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT, ODS_FOCUS, ODS_SELECTED},
            HiDpi::*,
            Input::KeyboardAndMouse::{
                EnableWindow, GetKeyState, SetFocus, VK_CONTROL, VK_SHIFT, VK_TAB,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

const CLASS: PCWSTR = w!("KirizenSettings");
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
const COMMAND: u32 = WM_APP + 1;
const RETHEME: u32 = WM_APP + 2;
const RESCALE: u32 = WM_APP + 3;
const GENERAL: i32 = 100;
const CAPTURE: i32 = 101;
const BINDINGS: i32 = 102;
const APPEARANCE: i32 = 103;
const PRIVACY: i32 = 104;
const ABOUT: i32 = 105;
const LANGUAGE: i32 = 110;
const RESIDENT: i32 = 111;
const TRAY: i32 = 112;
const STARTUP: i32 = 113;
const OPEN: i32 = 125;
const ACTION: i32 = 120;
const FOLDER: i32 = 121;
const HINTS: i32 = 122;
const NOTICES: i32 = 123;
const MODIFIER: i32 = 130;
const KEY: i32 = 131;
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
const ACTIONS: [Action; 5] = [
    Action::Copy,
    Action::Save,
    Action::Both,
    Action::Ask,
    Action::Edit,
];
const DELAY: i32 = 124;
const DELAYS: [u8; 4] = [0, 3, 5, 10];

fn keys() -> impl Iterator<Item = u32> {
    (0x70..=0x7a).chain(65..=90).chain(48..=57)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

fn ask(hwnd: HWND, message: &str) -> bool {
    // SAFETY: the owner is null or live, both strings valid throughout this modal call.
    unsafe {
        MessageBoxW(
            hwnd,
            wide(message).as_ptr(),
            w!("Kirizen"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
        ) == IDYES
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
}

thread_local! { static PAINT: Cell<Paint> = Cell::new(Paint::default()); }

impl Paint {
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
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(
                dc,
                if active ^ pressed {
                    self.background
                } else {
                    self.surface
                },
            );
            FillRect(dc, &area, brush);
            if id == IDOK || pressed {
                SetDCBrushColor(dc, self.accent);
                FrameRect(dc, &area, brush);
            }
            let mut label = [0u16; 96];
            let len = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
            SetTextColor(dc, self.text);
            SetBkMode(dc, TRANSPARENT as i32);
            if id >= GENERAL {
                area.left += scale(14, self.dpi);
            }
            let align = if id >= GENERAL { DT_LEFT } else { DT_CENTER };
            DrawTextW(
                dc,
                label.as_ptr(),
                len,
                &mut area,
                DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | align,
            );
            if item.itemState & ODS_FOCUS != 0 {
                let mut focus = item.rcItem;
                InflateRect(&mut focus, -3, -3);
                DrawFocusRect(dc, &focus);
            }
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
            let mut rail = RECT::default();
            GetClientRect(hwnd, &mut rail);
            rail.right = scale(202, self.dpi);
            SetDCBrushColor(dc, self.surface);
            FillRect(dc, &rail, brush);
            SetDCBrushColor(dc, self.accent);
            let bar = RECT {
                left: scale(12, self.dpi),
                right: scale(16, self.dpi),
                top: scale(self.indicator, self.dpi),
                bottom: scale(self.indicator + 32, self.dpi),
            };
            FillRect(dc, &bar, brush);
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
            WM_COMMAND => {
                PostMessageW(hwnd, COMMAND, wp, 0);
            }
            WM_THEMECHANGED | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
                PostMessageW(hwnd, RETHEME, 0, 0);
            }
            WM_DPICHANGED if lp != 0 => {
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
            WM_DRAWITEM if lp != 0 => {
                style.draw_button(*(lp as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_CTLCOLORBTN | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let dc = wp as HDC;
                let id = GetDlgCtrlID(lp as HWND);
                let color = if id == BRAND || matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX) {
                    style.surface
                } else {
                    style.background
                };
                SetDCBrushColor(dc, color);
                SetBkColor(dc, color);
                SetTextColor(dc, if id == HELP { style.muted } else { style.text });
                return GetStockObject(DC_BRUSH) as LRESULT;
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
    0
}

struct Control {
    hwnd: HWND,
    id: i32,
    section: i32,
    bounds: [i32; 4],
}

struct Form {
    hwnd: HWND,
    current: Settings,
    startup: Option<bool>,
    controls: Vec<Control>,
    fonts: [HFONT; 3],
    initial_resident: bool,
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
        let hwnd = self.child(
            page,
            id,
            w!("COMBOBOX"),
            "",
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            [x, y, 210, 270],
        )?;
        // SAFETY: string combo copies each NUL-terminated item synchronously.
        unsafe {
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

    fn edit(&mut self, page: i32, id: i32, label: &str, y: i32, width: i32) -> Result<(), ()> {
        let hwnd = self.child(
            page,
            id,
            w!("EDIT"),
            label,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            [236, y, width, 28],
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

    fn populate(&mut self) -> Result<(), ()> {
        let cfg = self.current.clone();
        let running = integration::running();
        self.initial_resident = running;
        let pages = [
            tr(key::GENERAL),
            tr(key::CAPTURE),
            tr(key::HOTKEYS),
            tr(key::APPEARANCE),
            tr(key::PRIVACY),
            tr(key::ABOUT),
        ];
        self.child(0, BRAND, w!("STATIC"), "Kirizen", 0, [32, 28, 155, 40])?;
        let button = WS_TABSTOP | BS_OWNERDRAW as u32;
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
        self.text(GENERAL, 0, tr(key::LANGUAGE), 87, 23)?;
        self.combo(
            GENERAL,
            LANGUAGE,
            &[tr(key::SYSTEM), "English", "Русский"],
            LANGUAGES
                .iter()
                .position(|v| *v == cfg.language)
                .ok_or(())?,
            236,
            114,
        )?;
        self.check(
            GENERAL,
            RESIDENT,
            tr(key::KEEP_THE_HOTKEY_LISTENER_RUNNING),
            164,
            running,
        )?;
        self.check(
            GENERAL,
            TRAY,
            tr(key::SHOW_A_TRAY_ICON_WHILE),
            205,
            cfg.tray,
        )?;
        self.check(
            GENERAL,
            STARTUP,
            tr(key::START_THE_LISTENER_WHEN_I),
            246,
            self.startup.unwrap_or(false),
        )?;
        if self.startup.is_none() {
            // SAFETY: this live child is owned by our GUI thread.
            unsafe {
                EnableWindow(GetDlgItem(self.hwnd, STARTUP), 0);
            }
        }
        self.text(GENERAL, HELP, tr(key::APPLY_STARTS_OR_STOPS_THE), 292, 89)?;
        self.text(
            GENERAL,
            0,
            if running {
                tr(key::LISTENER_ACTIVE)
            } else {
                tr(key::LISTENER_STOPPED)
            },
            388,
            26,
        )?;

        self.child(
            CAPTURE,
            0,
            w!("STATIC"),
            tr(key::ENTER_AFTER_SELECTION),
            0,
            [236, 87, 220, 23],
        )?;
        self.combo(
            CAPTURE,
            ACTION,
            &[
                tr(key::COPY_LABEL),
                tr(key::SAVE_PNG_LABEL),
                tr(key::COPY_AND_SAVE),
                tr(key::ASK_EVERY_TIME),
                tr(key::EDIT_LABEL),
            ],
            ACTIONS.iter().position(|v| *v == cfg.action).ok_or(())?,
            236,
            114,
        )?;
        self.child(
            CAPTURE,
            0,
            w!("STATIC"),
            tr(key::DELAY),
            0,
            [466, 87, 244, 23],
        )?;
        self.combo(
            CAPTURE,
            DELAY,
            &[tr(key::NO_DELAY), "3", "5", "10"],
            DELAYS.iter().position(|v| *v == cfg.delay).ok_or(())?,
            466,
            114,
        )?;
        self.text(CAPTURE, 0, tr(key::LOCAL_PNG_FOLDER), 161, 23)?;
        self.edit(
            CAPTURE,
            FOLDER,
            cfg.directory
                .as_ref()
                .and_then(|d| d.to_str())
                .unwrap_or(""),
            188,
            470,
        )?;
        self.text(CAPTURE, HELP, tr(key::LEAVE_BLANK_TO_CHOOSE_A), 225, 65)?;
        self.check(
            CAPTURE,
            HINTS,
            tr(key::SHOW_SHORTCUT_HINTS_DURING_SELECTION),
            298,
            cfg.hints,
        )?;
        self.check(
            CAPTURE,
            NOTICES,
            tr(key::NOTIFY_ME_AFTER_COPYING_OR),
            338,
            cfg.notifications,
        )?;

        self.child(
            CAPTURE,
            OPEN,
            w!("BUTTON"),
            tr(key::OPEN_PNG),
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            [236, 378, 210, 32],
        )?;
        self.text(BINDINGS, 0, tr(key::CAPTURE_SHORTCUT), 87, 24)?;
        let labels = MODIFIERS.map(|(_, v)| v);
        self.combo(
            BINDINGS,
            MODIFIER,
            &labels,
            MODIFIERS
                .iter()
                .position(|(m, _)| *m == cfg.hotkey.modifiers)
                .ok_or(())?,
            236,
            119,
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
            BINDINGS,
            KEY,
            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
            keys().position(|k| k == cfg.hotkey.key).ok_or(())?,
            464,
            119,
        )?;
        self.text(
            BINDINGS,
            HELP,
            tr(key::THE_LISTENER_MUST_BE_RUNNING),
            174,
            90,
        )?;
        self.text(BINDINGS, 0, tr(key::DURING_SELECTION), 282, 26)?;
        self.text(BINDINGS, HELP, tr(key::CTRL_C_COPIES_CTRL_S), 314, 88)?;

        let system = tr(key::SYSTEM_LABEL);
        self.text(APPEARANCE, 0, tr(key::THEME), 87, 23)?;
        self.combo(
            APPEARANCE,
            THEME,
            &[system, tr(key::LIGHT), tr(key::DARK)],
            THEMES.iter().position(|v| *v == cfg.theme).ok_or(())?,
            236,
            114,
        )?;
        self.text(APPEARANCE, 0, tr(key::ACCENT_COLOR_RRGGBB), 165, 23)?;
        self.edit(
            APPEARANCE,
            ACCENT,
            &format!("#{:06X}", cfg.accent),
            194,
            210,
        )?;
        self.check(
            APPEARANCE,
            ANIMATIONS,
            tr(key::ANIMATE_SETTINGS_NAVIGATION),
            248,
            cfg.animations,
        )?;
        self.check(
            APPEARANCE,
            SOUND,
            tr(key::PLAY_A_SYSTEM_SOUND_AFTER),
            290,
            cfg.sound,
        )?;
        self.text(
            APPEARANCE,
            HELP,
            tr(key::ANIMATIONS_RESPECT_REDUCED_MOTION_IN),
            342,
            68,
        )?;

        self.text(PRIVACY, 0, tr(key::YOUR_IMAGES_STAY_LOCAL), 89, 25)?;
        self.text(
            PRIVACY,
            HELP,
            tr(key::KIRIZEN_FREEZES_ALL_VISIBLE_DISPLAYS),
            126,
            112,
        )?;
        self.text(PRIVACY, 0, tr(key::CLIPBOARD_ACCESS), 249, 26)?;
        self.text(
            PRIVACY,
            HELP,
            tr(key::KIRIZEN_ASKS_WINDOWS_TO_EXCLUDE),
            286,
            128,
        )?;
        self.text(
            ABOUT,
            0,
            &format!("Kirizen  {}", env!("CARGO_PKG_VERSION")),
            90,
            28,
        )?;
        self.text(
            ABOUT,
            HELP,
            tr(key::A_LOCAL_SCREENSHOT_UTILITY_FOR),
            130,
            115,
        )?;
        self.text(ABOUT, 0, "MIT  ·  © 2026 Mai-kun", 265, 28)?;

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
            let fonts =
                [(16, FW_NORMAL), (24, FW_SEMIBOLD), (15, FW_NORMAL)].map(|(height, weight)| {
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
                    HELP | STATUS => fonts[2],
                    _ => fonts[0],
                };
                SendMessageW(control.hwnd, WM_SETFONT, font as WPARAM, 0);
                MoveWindow(control.hwnd, x, y, w, h, 0);
            }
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
        let before = PAINT.get();
        let target = 93 + 48 * (section - GENERAL);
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
            SetFocus(GetDlgItem(self.hwnd, section));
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
        if let Some(theme) = THEMES.get(self.selected(THEME)) {
            self.colors(*theme, self.accent().unwrap_or(self.current.accent));
        }
    }

    fn read(&self) -> Result<Settings, &'static str> {
        let invalid = tr(key::CHOOSE_A_VALUE_FOR_EACH);
        let hotkey = Hotkey {
            modifiers: MODIFIERS.get(self.selected(MODIFIER)).ok_or(invalid)?.0,
            key: keys().nth(self.selected(KEY)).ok_or(invalid)?,
        };
        if !hotkey.valid() {
            return Err(tr(key::USE_TWO_MODIFIERS_WITH_LETTERS));
        }
        let folder = self.value(FOLDER).ok_or(invalid)?;
        let directory = (!folder.is_empty()).then(|| PathBuf::from(&folder));
        if directory
            .as_ref()
            .is_some_and(|p| !p.is_absolute() || folder.as_bytes().get(1) != Some(&b':'))
        {
            return Err(tr(key::ENTER_A_FULL_LOCAL_FOLDER));
        }
        Ok(Settings {
            language: *LANGUAGES.get(self.selected(LANGUAGE)).ok_or(invalid)?,
            theme: *THEMES.get(self.selected(THEME)).ok_or(invalid)?,
            accent: self
                .accent()
                .ok_or(tr(key::ENTER_SIX_HEXADECIMAL_DIGITS_FOR))?,
            action: *ACTIONS.get(self.selected(ACTION)).ok_or(invalid)?,
            delay: *DELAYS.get(self.selected(DELAY)).ok_or(invalid)?,
            hotkey,
            resident: if self.checked(RESIDENT) == self.initial_resident {
                integration::running()
            } else {
                !self.initial_resident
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
        let startup = self.startup.and_then(|before| {
            let requested = self.checked(STARTUP);
            (requested != before).then_some(requested)
        });
        if let Some(enable) = startup {
            let prompt = if enable {
                tr(key::ALLOW_WINDOWS_TO_START_THE)
            } else {
                tr(key::REMOVE_THE_KIRIZEN_LISTENER_FROM)
            };
            if !ask(self.hwnd, prompt) {
                return Ok(());
            }
        }
        if let Err(message) = integration::apply(&self.current, &next, startup) {
            error(message);
            return Ok(());
        }
        self.startup = startup.or(self.startup);
        self.current = next;
        self.rebuild(PAINT.get().section)?;
        // SAFETY: both messages affect live controls on the owning thread.
        unsafe {
            SetDlgItemTextW(self.hwnd, STATUS, wide(tr(key::SAVED)).as_ptr());
            SetFocus(GetDlgItem(self.hwnd, IDOK));
        }
        Ok(())
    }

    fn rebuild(&mut self, section: i32) -> Result<(), ()> {
        set_language(self.current.language);
        let title = tr(key::KIRIZEN_SETTINGS);
        // SAFETY: destruction occurs outside all child callbacks. The parent
        // window and its fonts remain live throughout the rebuild.
        unsafe {
            for c in self.controls.drain(..) {
                DestroyWindow(c.hwnd);
            }
            SetWindowTextW(self.hwnd, wide(title).as_ptr());
        }
        self.populate()?;
        self.layout()?;
        self.colors(self.current.theme, self.current.accent);
        self.navigate(section, false);
        Ok(())
    }

    fn command(&mut self, wp: usize) -> Result<bool, ()> {
        let id = (wp & 0xffff) as i32;
        let event = (wp >> 16) as u32;
        if matches!(
            id,
            RESIDENT..=STARTUP | HINTS | NOTICES | ANIMATIONS | SOUND
        ) && event == 0
            || matches!(id, LANGUAGE | ACTION | DELAY | MODIFIER | KEY | THEME)
                && event == CBN_SELCHANGE
            || matches!(id, FOLDER | ACCENT) && event == EN_CHANGE
        {
            // SAFETY: status child exists and receives a static empty string.
            unsafe {
                SetDlgItemTextW(self.hwnd, STATUS, w!(""));
            }
        }
        match id {
            OPEN if event == 0 => {
                if integration::open_png().is_err() {
                    error(tr(key::BAD_PNG))
                }
            }
            IDCANCEL => return Ok(false),
            IDOK if event == 0 => self.apply()?,
            GENERAL..=ABOUT if event == 0 => self.navigate(id, true),
            THEME if event == CBN_SELCHANGE => self.preview(),
            ACCENT if event == EN_CHANGE && self.accent().is_some() => self.preview(),
            _ => {}
        }
        Ok(true)
    }

    fn run(&mut self) -> Result<(), ()> {
        self.rebuild(GENERAL)?;
        // SAFETY: window created on this UI thread. MSG is initialized by
        // GetMessageW before dispatch. IsDialogMessageW supplies native tab,
        // button and Escape handling. No Rust pointers are held by Windows.
        unsafe {
            ShowWindow(self.hwnd, SW_NORMAL);
            SetFocus(GetDlgItem(self.hwnd, GENERAL));
            let mut msg = MSG::default();
            loop {
                match GetMessageW(&mut msg, null_mut(), 0, 0) {
                    -1 => return Err(()),
                    0 => return Ok(()),
                    _ => {}
                }
                if msg.hwnd == self.hwnd {
                    match msg.message {
                        COMMAND => {
                            if !self.command(msg.wParam)? {
                                return Ok(());
                            }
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
                        WM_TIMER if msg.wParam == 1 => {
                            self.tick();
                            continue;
                        }
                        _ => {}
                    }
                }
                if msg.message == WM_KEYDOWN
                    && msg.wParam == VK_TAB as usize
                    && GetKeyState(VK_CONTROL as i32) < 0
                {
                    let delta = if GetKeyState(VK_SHIFT as i32) < 0 {
                        5
                    } else {
                        1
                    };
                    self.navigate(GENERAL + (PAINT.get().section - GENERAL + delta) % 6, true);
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
    // SAFETY: pin one session-local name. An existing name can only deny
    // launch. Never send settings or user data to the existing window.
    let _guard = unsafe {
        let mutex = CreateMutexW(null(), 0, w!("Local\\KirizenSettings_v1"));
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        if mutex.is_null() {
            return Err(());
        }
        let guard = OwnedHandle::from_raw_handle(mutex);
        if exists {
            let hwnd = FindWindowW(CLASS, null());
            if !hwnd.is_null() {
                if IsIconic(hwnd) != 0 {
                    ShowWindowAsync(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
            }
            return Ok(());
        }
        guard
    };
    set_language(Language::System);
    let current = match config::load() {
        Ok(cfg) => cfg,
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
    let startup = match integration::startup() {
        Ok(v) => Some(v),
        Err(e) => {
            error(e);
            None
        }
    };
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
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(());
        }
        let dpi = GetDpiForSystem();
        let mut frame = RECT {
            left: 0,
            top: 0,
            right: scale(746, dpi),
            bottom: scale(504, dpi),
        };
        if AdjustWindowRectExForDpi(&mut frame, STYLE, 0, 0, dpi) == 0 {
            return Err(());
        }
        CreateWindowExW(
            0,
            CLASS,
            w!("Kirizen"),
            STYLE,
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
    Form {
        hwnd,
        current,
        startup,
        controls: Vec::new(),
        fonts: [null_mut(); 3],
        initial_resident: false,
        slide: None,
    }
    .run()
}

fn main() {
    if settings().is_err() {
        error(tr(key::CANNOT_OPEN_SETTINGS_CHECK_THE));
    }
}
