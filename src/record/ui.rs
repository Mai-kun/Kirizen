//! Thread-owned recorder console. Native combo boxes retain keyboard, popup
//! placement and accessibility. Owner drawing changes their contents only.
use crate::{
    audio,
    engine::{self, Control, PAUSE, Plan, STOP},
    file::failed,
    prefs::{Preferences, Store},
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
const WIDTH: i32 = 746;
const HEIGHT: i32 = 528;
const ROW: i32 = 56;
const GROUP_GAP: i32 = 12;
const AUDIO_HEIGHT: i32 = 2 * ROW + GROUP_GAP;
const FOOTER: i32 = 98;

// Each pair shares a row. GIF omits the entire audio section, including
// its heading and inter-section gap, without destroying the MP4 choices.
fn field_top(i: i32, gif: bool) -> Option<i32> {
    let y = 12 + i / 2 * ROW;
    match i {
        0..=5 => Some(y),
        6..=9 if !gif => Some(y + GROUP_GAP),
        10..=13 => Some(y + 2 * GROUP_GAP - if gif { AUDIO_HEIGHT } else { 0 }),
        _ => None,
    }
}

fn work_area(h: HWND) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    // SAFETY: the recorder owns this live window. The monitor handle is
    // borrowed and Windows writes only the supplied MONITORINFO.
    unsafe {
        let monitor = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        (GetMonitorInfoW(monitor, &mut info) != 0).then_some(info.rcWork)
    }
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
                        if focused {
                            px(2)
                        } else if p.surface == p.background {
                            px(1)
                        } else {
                            0
                        },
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
                    let primary = id == START && !disabled;
                    let fill = if selected || primary {
                        p.accent
                    } else {
                        p.surface
                    };
                    let ink = if selected || primary {
                        kirizen::theme::ink(fill)
                    } else if disabled {
                        p.muted
                    } else {
                        p.text
                    };
                    let stroke = if focus {
                        px(2)
                    } else if id >= START && fill == p.background {
                        px(1)
                    } else {
                        0
                    };
                    round(dc, r, px(6), fill, ink, stroke);
                    SetTextColor(dc, ink);
                    SetBkMode(dc, TRANSPARENT as _);
                    r.left += px(7);
                    r.right -= px(7);
                    if selected && id >= START {
                        r.top += px(2);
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

#[cfg_attr(all(test, feature = "timing"), allow(dead_code))]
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
    #[cfg(not(all(test, feature = "timing")))]
    settings: Settings,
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
            self.panel_dpi = work_area(self.h).map_or(dpi, |area| {
                let mut frame = RECT::default();
                AdjustWindowRectExForDpi(&mut frame, STYLE, 0, 0, dpi);
                fit_dpi(
                    dpi,
                    area.right - area.left - (frame.right - frame.left),
                    area.bottom - area.top - (frame.bottom - frame.top),
                )
            });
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
            let heading = make_font(16, 600);
            if heading.is_null() {
                DeleteObject(font);
                return Err(fail());
            }
            for id in (10..24).chain(50..64).chain(START..=STATUS) {
                SendMessageW(self.child(id), WM_SETFONT, font as _, 1);
            }
            for id in 70..=72 {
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
        if let Some(store) = &mut self.store
            && store.save(&self.prefs).is_err()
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

    fn format(&self) -> Result<(), String> {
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
            for id in 10..24 {
                EnableWindow(
                    self.child(id),
                    (!active && field_top(id - 10, gif).is_some()) as i32,
                );
            }
            EnableWindow(self.child(START), (!active) as i32);
            EnableWindow(self.child(PAUSE_ID), active as _);
            EnableWindow(self.child(END), active as _);
        }
    }

    fn init(&mut self) -> Result<(), String> {
        for (i, key) in [
            ("Capture area", "Область записи"),
            ("Format", "Формат"),
            ("Frame rate", "Частота кадров"),
            ("Resolution limit", "Максимальное разрешение"),
            ("Video bitrate", "Битрейт видео"),
            ("Encoder", "Кодировщик"),
            ("System audio", "Системный звук"),
            ("Playback gain", "Громкость системного звука"),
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
                0 => self.add(70, tr(("Output", "Результат")))?,
                6 => self.add(71, tr(("Audio", "Звук")))?,
                10 => self.add(72, tr(("Controls", "Управление")))?,
                _ => {}
            }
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
        self.choices(11, &["MP4 · H.264", "GIF"], self.prefs.format)?;
        let unavailable = self.restore_audio()?;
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
        } else if let Some(message) = unavailable {
            self.text(STATUS, message);
        }
        Ok(())
    }
    fn plan(&mut self) -> Result<Option<Plan>, String> {
        self.snapshot();
        // Keep the live choice visible while picking a file, then consume
        // it once, even when a dialog is canceled or the start fails.
        let result = self.choose_destination();
        if self.index(18) != 0 {
            self.audio_choices(18, &self.mic, 0)?;
        }
        result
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
        let Some(path) = save(self.h, &self.settings, (width, height), gif)? else {
            return Ok(None);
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
    fn compact(&self, active: bool) {
        // SAFETY: private HWND and control IDs, scaled once at the current DPI.
        // While recording keep the indicator and commands visible above normal windows.
        unsafe {
            let dpi = GetDpiForWindow(self.h);
            let px = |v| scale(v, self.panel_dpi);
            let gif = self.prefs.format == 1;
            let height = HEIGHT - if gif { AUDIO_HEIGHT } else { 0 };
            let mut r = RECT {
                left: 0,
                top: 0,
                right: px(if active { 626 } else { WIDTH }),
                bottom: px(if active { 74 } else { height }),
            };
            AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi);
            let place = |id, x, y: Option<i32>, w, h| {
                let control = self.child(id);
                if let Some(y) = y {
                    MoveWindow(control, px(x), px(y), px(w), px(h), 1);
                    ShowWindow(control, SW_SHOW);
                } else {
                    ShowWindow(control, SW_HIDE);
                }
            };
            let top = |i| field_top(i, gif).filter(|_| !active);
            for (id, first) in [(70, 0), (71, 6), (72, 10)] {
                place(id, 20, top(first), 112, 24);
            }
            for i in 0..14 {
                let x = 140 + (i % 2) * 302;
                let y = top(i);
                place(50 + i, x, y, 284, 21);
                place(10 + i, x, y.map(|v| v + 21), 284, 238);
                if y.is_some() {
                    for which in [usize::MAX, 0] {
                        SendMessageW(self.child(10 + i), CB_SETITEMHEIGHT, which, px(25) as _);
                    }
                }
            }
            let buttons = height - 52;
            place(START, 20, (!active).then_some(buttons), 404, 36);
            for (id, x, y, w, height) in if active {
                [
                    (STATUS, 15, 12, 324, 54),
                    (PAUSE_ID, 345, 17, 136, 38),
                    (END, 486, 17, 125, 38),
                ]
            } else {
                [
                    (STATUS, 20, height - FOOTER, WIDTH - 40, 44),
                    (PAUSE_ID, 442, buttons, 137, 36),
                    (END, 589, buttons, 137, 36),
                ]
            } {
                MoveWindow(self.child(id), px(x), px(y), px(w), px(height), 1);
            }
            // The smaller strip or GIF panel may have been moved against
            // a screen edge. Keep Start reachable after expanding again.
            let width = r.right - r.left;
            let height = r.bottom - r.top;
            let mut pos = RECT::default();
            let mut flags = SWP_NOACTIVATE | SWP_NOMOVE;
            if let Some(area) = work_area(self.h)
                && GetWindowRect(self.h, &mut pos) != 0
            {
                pos.left = pos
                    .left
                    .clamp(area.left, (area.right - width).max(area.left));
                pos.top = pos
                    .top
                    .clamp(area.top, (area.bottom - height).max(area.top));
                flags = SWP_NOACTIVATE;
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
        // SAFETY: restore keyboard navigation only while we own foreground.
        unsafe {
            if GetForegroundWindow() == self.h {
                SetFocus(self.child(START));
            }
        }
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
            self.enable(true);
            SetFocus(self.child(END));
        }
        Ok(())
    }
    fn events(&mut self) -> Result<(), String> {
        let h = self.h;
        let mut job: Option<std::thread::JoinHandle<Result<engine::Stats, String>>> = None;
        let mut waiting = None;
        let mut control = Arc::new(Control::default());
        let mut watchdog = Watchdog {
            millis: 0,
            changed: Instant::now(),
        };
        let mut closing = false;
        let mut label = String::new();
        let mut enabled_audio = 0;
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
                if msg.hwnd != h || !matches!(msg.message, WM_TIMER | EVENT) {
                    // Enter follows the focused owner-drawn button only.
                    // Leave open lists and native Space handling to Windows.
                    if msg.message == WM_KEYDOWN
                        && msg.wParam == VK_RETURN as usize
                        && !msg.hwnd.is_null()
                        && GetFocus() == msg.hwnd
                        && GetParent(msg.hwnd) == h
                        && matches!(GetDlgCtrlID(msg.hwnd), START..=END)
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
                300 => {
                    if let Err(e) = self.layout() {
                        if job.is_some() {
                            return Err(control.abort_stalled_job());
                        }
                        return Err(e);
                    }
                    self.compact(job.is_some() || waiting.is_some())
                }
                11 if job.is_none() && waiting.is_none() => {
                    self.snapshot();
                    self.audio_choices(18, &self.mic, 0)?;
                    self.format()?;
                }
                18 if job.is_none()
                    && waiting.is_none()
                    && self.index(18) == 0
                    && !self.prefs.preferred_mic.is_empty() =>
                {
                    self.prefs.preferred_mic.clear();
                    self.audio_choices(18, &self.mic, 0)?;
                }
                START if job.is_none() && waiting.is_none() => match self.plan() {
                    Ok(Some(p)) => {
                        self.persist();
                        if let Err(e) = self.arm() {
                            self.disarm();
                            error(&e);
                            continue;
                        }
                        let delay = [0, 3, 5][self.index(21)];
                        enabled_audio =
                            u8::from(p.system.is_some()) | (u8::from(p.mic.is_some()) << 1);
                        label = format!("{}×{}  {} FPS", p.width, p.height, p.fps);
                        waiting = Some((Instant::now() + std::time::Duration::from_secs(delay), p));
                        control = Arc::new(Control::default());
                    }
                    Ok(None) => {}
                    Err(e) => error(&e),
                },
                END | IDCANCEL => {
                    if job.is_none() {
                        if waiting.take().is_none() || id == IDCANCEL {
                            self.snapshot();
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
                    watchdog = Watchdog {
                        millis: 0,
                        changed: Instant::now(),
                    };
                    match std::thread::Builder::new().spawn(move || engine::run(plan, c)) {
                        Ok(worker) => job = Some(worker),
                        Err(_) => {
                            self.disarm();
                            error(tr((
                                "Could not start the recording worker.",
                                "Не удалось запустить поток записи.",
                            )));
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
                        let summary = format!(
                            "{} · {} · {:.2} s · {} {} · {} {} · {} {} ms",
                            tr(("Saved", "Сохранено")),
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
                            let status = format!("{} · {}", tr(("Saved", "Сохранено")), warning);
                            self.text(STATUS, &status);
                            kirizen::notice::show(
                                &format!("{summary}\n\n{warning}"),
                                MB_ICONWARNING,
                            );
                        } else {
                            self.text(STATUS, &summary);
                        }
                    }
                    Err(mut e) => {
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
                let mode = control.mode.load(Relaxed);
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
            #[cfg(not(all(test, feature = "timing")))]
            settings,
            prefs,
            store,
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

#[cfg(test)]
mod tests {
    #[test]
    fn format_guidance_tracks_audio_support() {
        assert!(super::format_hint(true).contains("GIF"));
        assert!(!super::format_hint(true).contains("H.264"));
        assert!(super::format_hint(false).contains("H.264"));
    }

    use super::*;

    #[test]
    fn gif_collapses_only_audio_and_preserves_group_spacing() {
        for i in 0..6 {
            assert_eq!(field_top(i, false), field_top(i, true));
        }
        for i in 6..10 {
            assert!(field_top(i, false).is_some());
            assert_eq!(field_top(i, true), None);
        }
        for i in 10..14 {
            assert_eq!(field_top(i, true), field_top(i - 4, false));
            assert_eq!(
                field_top(i, true).unwrap() + AUDIO_HEIGHT,
                field_top(i, false).unwrap()
            );
        }
        for gif in [false, true] {
            let status = HEIGHT - FOOTER - if gif { AUDIO_HEIGHT } else { 0 };
            assert!(field_top(13, gif).unwrap() + ROW < status);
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
