//! Thread-owned recorder console. Native combo boxes retain keyboard, popup
//! placement and accessibility. Owner drawing changes their contents only.
use crate::{
    audio,
    engine::{self, Control, PAUSE, Plan, STOP},
    file::failed,
    mp4, select,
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
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::null_mut,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Instant,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetSystemTime},
        UI::{
            Controls::{DRAWITEMSTRUCT, Dialogs::*, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED},
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const START: i32 = 100;
const PAUSE_ID: i32 = 101;
const END: i32 = 102;
const STATUS: i32 = 103;
const EVENT: u32 = WM_APP + 10;
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
const WIDTH: i32 = 626;
const HEIGHT: i32 = 528;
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
unsafe extern "system" fn combo(
    h: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _: usize,
) -> isize {
    // SAFETY: installed only on this thread's dropdown lists. All borrowed
    // drawing resources and text are consumed within the message.
    unsafe {
        match msg {
            WM_NCDESTROY => {
                RemoveWindowSubclass(h, Some(combo), id);
            }
            WM_PAINT | WM_PRINTCLIENT => {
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
                    let px = |n| scale(n, GetDpiForWindow(h));
                    let enabled = IsWindowEnabled(h) != 0;
                    let focused = h == GetFocus();
                    let ink = if enabled { p.text } else { p.muted };
                    FillRect(dc, &r, brush);
                    round(
                        dc,
                        r,
                        px(7),
                        p.surface,
                        if focused { ink } else { p.muted },
                        if focused { px(2) } else { 0 },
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
                    return 1;
                }
                WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLOREDIT => {
                    SetBkColor(wp as _, p.background);
                    SetTextColor(wp as _, p.text);
                    return brush as isize;
                }
                WM_DRAWITEM if lp != 0 => {
                    let item = &*(lp as *const DRAWITEMSTRUCT);
                    let dc = item.hDC;
                    let mut r = item.rcItem;
                    let mut caption = [0u16; 512];
                    let id = item.CtlID as i32;
                    if id >= START {
                        GetWindowTextW(item.hwndItem, caption.as_mut_ptr(), 512);
                    } else if item.itemID != u32::MAX
                        && (SendMessageW(item.hwndItem, CB_GETLBTEXTLEN, item.itemID as usize, 0)
                            as usize)
                            < 512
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
                    let dpi = GetDpiForWindow(h);
                    let px = |v| scale(v, dpi);
                    FillRect(dc, &r, brush);
                    let fill = if selected { p.accent } else { p.surface };
                    round(
                        dc,
                        r,
                        px(6),
                        fill,
                        p.accent,
                        if focus {
                            px(3)
                        } else if id == START {
                            px(2)
                        } else {
                            0
                        },
                    );
                    let ink = if selected {
                        kirizen::theme::ink(fill)
                    } else if disabled {
                        p.muted
                    } else {
                        p.text
                    };
                    SetTextColor(dc, ink);
                    SetBkMode(dc, TRANSPARENT as _);
                    r.left += px(7);
                    r.right -= px(7);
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
                WM_DPICHANGED => {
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

fn save(
    h: HWND,
    settings: &Settings,
    dimensions: (u32, u32),
    gif: bool,
) -> Result<Option<PathBuf>, String> {
    let mut utc = SYSTEMTIME::default();
    // SAFETY: system writes the provided SYSTEMTIME.
    unsafe { GetSystemTime(&mut utc) };
    let date = format!("{:04}{:02}{:02}", utc.wYear, utc.wMonth, utc.wDay);
    let time = format!(
        "{:02}{:02}{:02}-{:03}Z",
        utc.wHour, utc.wMinute, utc.wSecond, utc.wMilliseconds
    );
    let stem = kirizen::naming::stem(
        &settings.template,
        &date,
        &time,
        dimensions.0,
        dimensions.1,
        "record",
        1,
    )
    .ok_or_else(failed)?;
    let mut name = wide(&format!("{stem}.{}", if gif { "gif" } else { "mp4" }));
    name.resize(32768, 0);
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as _,
        hwndOwner: h,
        lpstrFilter: if gif {
            w!("GIF\0*.gif\0")
        } else {
            w!("MP4\0*.mp4\0")
        },
        lpstrDefExt: if gif { w!("gif") } else { w!("mp4") },
        lpstrFile: name.as_mut_ptr(),
        nMaxFile: name.len() as _,
        Flags: OFN_NODEREFERENCELINKS
            | OFN_NOTESTFILECREATE
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | OFN_EXPLORER,
        ..Default::default()
    };
    // SAFETY: dialog borrows HWND, static filter and writable 32K buffer synchronously.
    unsafe {
        if GetSaveFileNameW(&mut dialog) == 0 {
            return if CommDlgExtendedError() == 0 {
                Ok(None)
            } else {
                Err(failed())
            };
        }
    }
    let n = name.iter().position(|&v| v == 0).ok_or_else(failed)?;
    let path = PathBuf::from(std::ffi::OsString::from_wide(&name[..n]));
    let _stage = crate::file::Stage::new(&path, gif)?;
    Ok(Some(path))
}

struct Console {
    h: HWND,
    brush: HBRUSH,
    font: HFONT,
    desk: Desktop,
    settings: Settings,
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
            DeleteObject(self.brush);
        }
    }
}
impl Console {
    fn child(&self, id: i32) -> HWND {
        // SAFETY: controls belong to our live window.
        unsafe { GetDlgItem(self.h, id) }
    }
    fn text(&self, id: i32, label: &str) {
        // SAFETY: system copies this terminated temporary string.
        unsafe {
            SetWindowTextW(self.child(id), wide(label).as_ptr());
        }
    }
    fn index(&self, id: i32) -> usize {
        // SAFETY: synchronous, dropdown list selections installed at creation.
        unsafe { SendMessageW(self.child(id), CB_GETCURSEL, 0, 0).max(0) as usize }
    }
    fn add(&self, id: i32, text: &str) -> Result<(), String> {
        // SAFETY: built-in controls copy captions synchronously. IDs are local to the parent.
        unsafe {
            let (class, style) = if (10..26).contains(&id) {
                (
                    w!("COMBOBOX"),
                    WS_TABSTOP
                        | WS_VSCROLL
                        | CBS_DROPDOWNLIST as u32
                        | CBS_OWNERDRAWFIXED as u32
                        | CBS_HASSTRINGS as u32,
                )
            } else if (START..=END).contains(&id) {
                (w!("BUTTON"), WS_TABSTOP | BS_OWNERDRAW as u32)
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
                || ((10..26).contains(&id) && SetWindowSubclass(child, Some(combo), 1, 0) == 0)
            {
                return Err(fail());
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
            let px = |v| scale(v, dpi);
            let font = CreateFontW(
                -px(15),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                CLEARTYPE_QUALITY as _,
                0,
                w!("Segoe UI"),
            );
            if font.is_null() {
                return Err(fail());
            }
            let place = |id, x, y, w, height| {
                let h = self.child(id);
                SendMessageW(h, WM_SETFONT, font as _, 1);
                MoveWindow(h, px(x), px(y), px(w), px(height), 1);
            };
            for i in 0..14 {
                let x = 20 + (i % 2) * 300;
                let y = 12 + (i / 2) * 58;
                place(50 + i, x, y, 284, 21);
                place(10 + i, x, y + 21, 284, 238);
                for which in [usize::MAX, 0] {
                    SendMessageW(self.child(10 + i), CB_SETITEMHEIGHT, which, px(25) as _);
                }
            }
            place(STATUS, 20, 423, 584, 49);
            place(START, 20, 476, 278, 36);
            place(PAUSE_ID, 319, 476, 142, 36);
            place(END, 471, 476, 135, 36);
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            self.font = font;
        }
        Ok(())
    }
    fn format(&self, active: bool) -> Result<(), String> {
        let gif = self.index(11) == 1;
        if !active {
            if gif {
                self.choices(12, &["5 FPS", "10 FPS", "15 FPS"], 1)?;
                self.choices(13, &["360p", "480p", "720p"], 1)?;
                self.choices(
                    14,
                    &[
                        tr(("Fast palette", "Быстрая палитра")),
                        tr(("Fine palette", "Точная палитра")),
                    ],
                    0,
                )?;
                self.choices(15, &["5 s", "10 s", "20 s", "30 s"], 1)?;
            } else {
                self.choices(12, &["30 FPS", "60 FPS"], 0)?;
                self.choices(
                    13,
                    &[
                        "720p",
                        "1080p",
                        tr(("Source · ≤ 4096 × 2160", "Исходное · ≤ 4096 × 2160")),
                    ],
                    2,
                )?;
                self.choices(14, &["4 Mbps", "8 Mbps", "16 Mbps", "32 Mbps"], 1)?;
                self.choices(
                    15,
                    &[
                        tr(("Auto · H.264", "Авто · H.264")),
                        tr(("Software · H.264", "Программный · H.264")),
                    ],
                    0,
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
        }
        self.enable(false);
        Ok(())
    }
    fn enable(&self, active: bool) {
        // SAFETY: these are existing local controls only.
        unsafe {
            for id in 10..24 {
                EnableWindow(
                    self.child(id),
                    (!active && (!matches!(id, 16..=19) || self.index(11) == 0)) as i32,
                );
            }
            EnableWindow(self.child(START), (!active) as i32);
            EnableWindow(self.child(PAUSE_ID), active as _);
            EnableWindow(self.child(END), active as _);
        }
    }

    fn init(&mut self) -> Result<(), String> {
        for (i, key) in [
            ("Visible source", "Видимый источник"),
            ("Format", "Формат"),
            ("Frame rate", "Частота кадров"),
            ("Resolution limit", "Предел разрешения"),
            ("Video bitrate", "Битрейт видео"),
            ("Encoder", "Кодировщик"),
            ("System audio", "Системный звук"),
            ("Playback gain", "Громкость звука"),
            ("Microphone", "Микрофон"),
            ("Microphone gain", "Громкость микрофона"),
            ("Cursor", "Курсор"),
            ("Countdown", "Отсчёт"),
            ("Pause / Resume", "Пауза / Продолжить"),
            ("Stop", "Стоп"),
        ]
        .into_iter()
        .enumerate()
        {
            self.add(50 + i as i32, tr(key))?;
            self.add(10 + i as i32, "")?;
        }
        self.add(
            START,
            tr(("Choose destination and start…", "Выбрать файл и начать…")),
        )?;
        self.add(PAUSE_ID, tr(("Pause", "Пауза")))?;
        self.add(END, tr(("Stop", "Стоп")))?;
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
        self.choices(
            10,
            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
            0,
        )?;
        self.choices(11, &["MP4 · H.264", "GIF"], 0)?;
        for (id, devices) in [(16, &self.system), (18, &self.mic)] {
            let mut names = vec![if devices.is_empty() {
                tr(("Unavailable", "Недоступно"))
            } else {
                tr(("Off", "Выкл."))
            }];
            names.extend(devices.iter().map(|(_, n)| n.as_str()));
            self.choices(id, &names, 0)?;
            self.choices(id + 1, &["25%", "50%", "75%", "100%"], 3)?;
        }
        self.choices(
            20,
            &[
                tr(("Include pointer", "С указателем")),
                tr(("Exclude if supported", "Без указателя, если возможно")),
            ],
            0,
        )?;
        self.choices(21, &["0 s", "3 s", "5 s"], 1)?;
        for id in [22, 23] {
            self.choices(
                id,
                &[
                    tr(("Off", "Выкл.")),
                    "Ctrl + Alt + F6",
                    "Ctrl + Alt + F7",
                    "Ctrl + Alt + F10",
                    "Ctrl + Alt + F11",
                ],
                (id - 19) as usize,
            )?;
        }
        self.layout()?;
        self.format(false)?;
        let names = mp4::hardware().unwrap_or_default();
        let msg = if names.is_empty() {
            tr((
                "No hardware H.264 reported. Audio stays off unless selected.",
                "Аппаратный H.264 не обнаружен. Звук по умолчанию выключен.",
            ))
            .into()
        } else {
            format!(
                "{} {}",
                tr((
                    "Registered H.264 candidates ·",
                    "Доступные кодировщики H.264 ·"
                )),
                names.join(", ")
            )
        };
        self.text(STATUS, &msg);
        Ok(())
    }
    fn plan(&self) -> Result<Option<Plan>, String> {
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
            i => desk.outputs()[i - 2].bounds,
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
        let Some(path) = save(self.h, &self.settings, (width, height), gif)? else {
            return Ok(None);
        };
        let source = |id, list: &[(String, String)]| {
            if gif || self.index(id) == 0 {
                None
            } else {
                Some((
                    list[self.index(id) - 1].0.clone(),
                    25 * (self.index(id + 1) + 1) as u8,
                ))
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
            system: source(16, &self.system),
            mic: source(18, &self.mic),
            path,
            #[cfg(feature = "timing")]
            pattern: false,
            #[cfg(feature = "timing")]
            check_scene: false,
        }))
    }
    fn compact(&self, active: bool) {
        // SAFETY: private HWND and control IDs, scaled once at the current DPI.
        // While recording keep the indicator and commands visible above normal windows.
        unsafe {
            let dpi = GetDpiForWindow(self.h);
            let px = |v| scale(v, dpi);
            let mut r = RECT {
                left: 0,
                top: 0,
                right: px(WIDTH),
                bottom: px(if active { 74 } else { HEIGHT }),
            };
            AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi);
            for i in 0..14 {
                for id in [10 + i, 50 + i] {
                    ShowWindow(self.child(id), if active { SW_HIDE } else { SW_SHOW });
                }
            }
            ShowWindow(self.child(START), if active { SW_HIDE } else { SW_SHOW });
            for (id, x, y, w, height) in if active {
                [
                    (STATUS, 15, 12, 324, 54),
                    (PAUSE_ID, 345, 17, 136, 38),
                    (END, 486, 17, 125, 38),
                ]
            } else {
                [
                    (STATUS, 20, 423, 584, 49),
                    (PAUSE_ID, 319, 476, 142, 36),
                    (END, 471, 476, 135, 36),
                ]
            } {
                MoveWindow(self.child(id), px(x), px(y), px(w), px(height), 1);
            }
            SetWindowPos(
                self.h,
                if active { HWND_TOPMOST } else { HWND_NOTOPMOST },
                0,
                0,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOMOVE | SWP_NOACTIVATE,
            );
            InvalidateRect(self.h, null_mut(), 1);
        }
    }
    fn disarm(&self) {
        // SAFETY: unregister only IDs on this thread's recorder window.
        unsafe {
            for id in [PAUSE_ID, END] {
                UnregisterHotKey(self.h, id);
            }
            KillTimer(self.h, 1);
            SetWindowDisplayAffinity(self.h, WDA_NONE);
        }
        self.compact(false);
        self.text(PAUSE_ID, tr(("Pause", "Пауза")));
        self.enable(false);
    }
    fn arm(&self) -> Result<(), String> {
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
            self.compact(true);
            SetFocus(self.child(END));
        }
        self.enable(true);
        Ok(())
    }
    fn events(&mut self) -> Result<(), String> {
        let h = self.h;
        let mut job: Option<std::thread::JoinHandle<Result<engine::Stats, String>>> = None;
        let mut waiting = None;
        let mut control = Arc::new(Control::default());
        let mut closing = false;
        let mut label = String::new();
        loop {
            let mut msg = MSG::default();
            // SAFETY: synchronous pump on owning thread. EVENT data are scalar IDs.
            unsafe {
                if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                    control.mode.store(STOP, Relaxed);
                    if let Some(j) = job.take() {
                        let _ = j.join();
                    }
                    return Err(fail());
                }
                if msg.hwnd != h || !matches!(msg.message, WM_TIMER | EVENT) {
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
                300 => {
                    if let Err(e) = self.layout() {
                        control.mode.store(STOP, Relaxed);
                        if let Some(j) = job.take() {
                            let _ = j.join();
                        }
                        return Err(e);
                    }
                    self.compact(job.is_some() || waiting.is_some())
                }
                11 if job.is_none() && waiting.is_none() => self.format(false)?,
                START if job.is_none() && waiting.is_none() => match self.plan() {
                    Ok(Some(p)) => {
                        if let Err(e) = self.arm() {
                            self.disarm();
                            error(&e);
                            continue;
                        }
                        let delay = [0, 3, 5][self.index(21)];
                        label = format!(
                            "{}×{}  {} FPS  {} {}",
                            p.width,
                            p.height,
                            p.fps,
                            if p.system.is_some() {
                                tr(("System", "Звук"))
                            } else {
                                tr(("S−", "Зв−"))
                            },
                            if p.mic.is_some() {
                                tr(("Mic", "Микрофон"))
                            } else {
                                tr(("M−", "Мк−"))
                            }
                        );
                        waiting = Some((Instant::now() + std::time::Duration::from_secs(delay), p));
                        control = Arc::new(Control::default());
                    }
                    Ok(None) => {}
                    Err(e) => error(&e),
                },
                END | IDCANCEL => {
                    if job.is_none() {
                        if waiting.take().is_none() || id == IDCANCEL {
                            self.disarm();
                            return Ok(());
                        }
                        self.disarm();
                        self.text(STATUS, tr(("Canceled", "Отменено")));
                        continue;
                    }
                    closing |= id == IDCANCEL;
                    control.mode.store(STOP, Relaxed);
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
                            "{} {}  ·  {}",
                            tr(("Starting in", "Начало через")),
                            deadline.saturating_duration_since(Instant::now()).as_secs() + 1,
                            label
                        ),
                    );
                    continue;
                }
                if let Some((_, plan)) = waiting.take() {
                    // SAFETY: exclude this top-level window and wait for compositor
                    // submission before launching any frame or audio acquisition.
                    if unsafe {
                        SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE) == 0 || DwmFlush() < 0
                    } {
                        self.disarm();
                        error(tr((
                            "Cannot exclude recording controls.",
                            "Не удалось исключить панель записи.",
                        )));
                        continue;
                    }
                    let c = control.clone();
                    job = Some(std::thread::spawn(move || engine::run(plan, c)));
                }
            }
            if job.as_ref().is_some_and(|j| j.is_finished())
                && let Some(j) = job.take()
            {
                self.disarm();
                match j.join().unwrap_or_else(|_| Err(fail())) {
                    Ok(s) => self.text(
                        STATUS,
                        &format!(
                            "{} · {:.2} s · {} {} · {} {} · {} {} ms",
                            tr(("Saved", "Сохранено")),
                            s.duration_ms as f64 / 1000.,
                            s.dropped,
                            tr(("dropped", "пропущено")),
                            s.duplicate,
                            tr(("duplicates", "повторов")),
                            tr(("finalization", "завершение")),
                            s.finalize_ms
                        ),
                    ),
                    Err(e) => {
                        self.text(
                            STATUS,
                            tr((
                                "Stopped · check incomplete file",
                                "Остановлено · проверьте незавершённый файл",
                            )),
                        );
                        error(&e)
                    }
                }
                if closing || control.publish.load(Relaxed) == 2 {
                    return Ok(());
                }
            } else if job.is_some() {
                let state = match control.mode.load(Relaxed) {
                    STOP => tr(("Finishing…", "Завершение…")),
                    PAUSE => tr(("Pausing…", "Пауза…")),
                    engine::PAUSED => tr(("Ⅱ Paused", "Ⅱ Пауза")),
                    _ => tr(("● Recording", "● Запись")),
                };
                self.text(
                    STATUS,
                    &format!(
                        "{}  {:02}:{:02} · {} · ↓ {}",
                        state,
                        control.millis.load(Relaxed) / 60000,
                        (control.millis.load(Relaxed) / 1000) % 60,
                        match control.signal.load(Relaxed) {
                            1 => format!("{label} ✓S"),
                            2 => format!("{label} ✓M"),
                            3 => format!("{label} ✓S+M"),
                            _ => label.clone(),
                        },
                        control.dropped.load(Relaxed)
                    ),
                );
            }
        }
    }
}
pub fn run(settings: Settings) -> Result<(), String> {
    let desk = discover().map_err(|_| {
        tr(kirizen::locale::key::UNSUPPORTED_DISPLAY_CONFIGURATION_KIRIZEN_NEEDS).to_owned()
    })?;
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
    let colors = palette(settings.theme, settings.accent);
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
            desk,
            settings,
            system: audio::devices(false).unwrap_or_default(),
            mic: audio::devices(true).unwrap_or_default(),
        }
    };
    app.init()?;
    // SAFETY: all controls initialized before showing.
    unsafe {
        ShowWindow(app.h, SW_SHOW);
        SetFocus(app.child(10));
    }
    app.events()
}
