//! Explicit offline OCR. No WinRT object is created until language selection.
//! Use a private apartment so the editor's message thread never changes COM mode.
use kirizen::{clipboard, config, image::ImageView, locale::tr, smooth, theme};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
};
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::HSTRING,
};
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HWND, LPARAM, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
        Gdi::*,
    },
    System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    },
    UI::{
        Controls::{
            DRAWITEMSTRUCT, EM_GETLINECOUNT, EM_GETRECT, EM_GETSEL, EM_SETLIMITTEXT, EM_SETSEL,
            ODS_DISABLED, ODS_SELECTED, ShowScrollBar, WM_MOUSELEAVE,
        },
        HiDpi::{
            AdjustWindowRectExForDpi, DDC_DISABLE_CONTROL_RELAYOUT, GetDpiForWindow,
            SetDialogDpiChangeBehavior,
        },
        Input::KeyboardAndMouse::{
            EnableWindow, GetActiveWindow, GetFocus, GetKeyState, SetFocus, TME_LEAVE,
            TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_INSERT,
        },
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};
use windows_sys::core::{s, w};

fn unavailable() -> &'static str {
    tr((
        "Windows OCR is unavailable to this app. Recognition needs a local Windows OCR engine.",
        "Не удалось запустить распознавание текста. Проверьте, установлен ли компонент OCR Windows.",
    ))
}

fn missing_language(language: &str) -> &'static str {
    if language == "ru" {
        tr((
            "Russian OCR is unavailable. Check the Russian language features in Windows Settings.",
            "Распознавание русского текста недоступно. Проверьте компоненты русского языка в параметрах Windows.",
        ))
    } else {
        tr((
            "English OCR is unavailable. Check the English language features in Windows Settings.",
            "Распознавание английского текста недоступно. Проверьте компоненты английского языка в параметрах Windows.",
        ))
    }
}

fn failed() -> &'static str {
    tr((
        "Could not read the text. Try a smaller, clearer area.",
        "Не удалось прочитать текст. Выберите меньшую область с чётким текстом.",
    ))
}

/// Composite straight alpha on white before recognition. Gray8 avoids carrying
/// the desktop's reserved byte and needs only one byte per pixel in WinRT.
fn gray(image: ImageView<'_>) -> Result<Vec<u8>, &'static str> {
    let l = image.layout();
    let count = l.width() as usize * l.height() as usize;
    if count > 16 << 20 {
        return Err(failed());
    }
    let mut result = Vec::new();
    result.try_reserve_exact(count).map_err(|_| failed())?;
    for row in image.bytes().chunks_exact(l.stride()) {
        for &[b, g, r, x] in row[..l.width() as usize * 4].as_chunks::<4>().0 {
            let luma = (77 * u32::from(r) + 150 * u32::from(g) + 29 * u32::from(b) + 128) >> 8;
            let a = if image.has_alpha() { u32::from(x) } else { 255 };
            result.push(((luma * a + (255 - a) * 255 + 127) / 255) as u8);
        }
    }
    Ok(result)
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: constructed once on the same thread after RoInitialize
        // succeeds. All request-local interfaces have finished and dropped.
        unsafe { RoUninitialize() }
    }
}

fn run(image: ImageView<'_>, language: &str) -> Result<String, &'static str> {
    #[cfg(test)]
    let start = std::time::Instant::now();
    // SAFETY: fresh worker, no pre-existing COM initialization by Kirizen.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| unavailable())?;
    let _apartment = Apartment;
    let lang = Language::CreateLanguage(&HSTRING::from(language)).map_err(|_| unavailable())?;
    if !OcrEngine::IsLanguageSupported(&lang).map_err(|_| unavailable())? {
        return Err(missing_language(language));
    }
    let layout = image.layout();
    let max = OcrEngine::MaxImageDimension().map_err(|_| unavailable())?;
    if layout.width().max(layout.height()) > max {
        return Err(tr((
            "Image exceeds the Windows OCR dimension limit. Crop it first.",
            "Размер превышает предел распознавания Windows. Сначала обрежьте изображение.",
        )));
    }
    let engine = OcrEngine::TryCreateFromLanguage(&lang).map_err(|_| unavailable())?;
    #[cfg(test)]
    let initialized = std::time::Instant::now();
    let bitmap = {
        let writer = DataWriter::new().map_err(|_| failed())?;
        writer.WriteBytes(&gray(image)?).map_err(|_| failed())?;
        let buffer = writer.DetachBuffer().map_err(|_| failed())?;
        SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Gray8,
            layout.width() as i32,
            layout.height() as i32,
        )
        .map_err(|_| failed())?
    };
    #[cfg(test)]
    let pixels = std::time::Instant::now();
    let result = engine.RecognizeAsync(&bitmap).and_then(|op| op.join());
    bitmap.Close().map_err(|_| failed())?;
    let lines = result.and_then(|out| out.Lines()).map_err(|_| failed())?;
    let n = lines.Size().map_err(|_| failed())?;
    if n > 4096 {
        return Err(failed());
    }
    let mut text = String::new();
    for i in 0..n {
        let line = lines
            .GetAt(i)
            .and_then(|line| line.Text())
            .map_err(|_| failed())?;
        if line.len() > 16384 || line.contains(&0) {
            return Err(failed());
        }
        if i != 0 {
            text.push_str("\r\n")
        }
        text.push_str(&line.to_string_lossy());
        if text.len() > 256 << 10 {
            return Err(failed());
        }
    }
    #[cfg(test)]
    println!(
        "ocr init_us={} bitmap_us={} recognition_us={}",
        (initialized - start).as_micros(),
        (pixels - initialized).as_micros(),
        pixels.elapsed().as_micros()
    );
    if text.trim().is_empty() {
        return Err(tr((
            "No text found. Check the language and selection.",
            "Текст не найден. Проверьте язык и выделенную область.",
        )));
    }
    Ok(text)
}

/// Synchronous at the caller boundary. Windows does not promise a deadline.
#[cfg(test)]
pub fn recognize(image: ImageView<'_>, language: &str) -> Result<String, &'static str> {
    if !matches!(language, "ru" | "en-US") {
        return Err(unavailable());
    }
    thread::scope(|s| {
        thread::Builder::new()
            .spawn_scoped(s, move || run(image, language))
            .map_err(|_| failed())?
            .join()
            .map_err(|_| failed())?
    })
}

const ENGLISH: i32 = 10;
const RUSSIAN: i32 = 11;
const COPY_ALL: i32 = 12;
const COPY_SELECTED: i32 = 13;
const LANGUAGE: i32 = 14;
const TEXT: i32 = 15;
const STATUS: i32 = 16;
const LABEL: i32 = 17;
const BUTTONS: [i32; 5] = [ENGLISH, RUSSIAN, COPY_SELECTED, COPY_ALL, IDCANCEL];
const STYLE: u32 = WS_POPUP
    | WS_CAPTION
    | WS_SYSMENU
    | WS_THICKFRAME
    | WS_MAXIMIZEBOX
    | WS_CLIPCHILDREN
    | (DS_CENTER | DS_SETFONT | DS_SETFOREGROUND) as u32;
const MAX_UNITS: usize = 256 << 10;
const PENDING: usize = 1;

struct Worker {
    request: SyncSender<i32>,
    result: Receiver<Result<String, &'static str>>,
}

// The modal dialog owns one request at a time. No Rust pointers or recognized
// text in window titles, posted messages or diagnostics. Release all channel
// borrows before calling Windows, which can reenter the dialog procedure.
thread_local! {
    static WORKER: RefCell<Option<Worker>> = const { RefCell::new(None) };
    static BUSY: Cell<i32> = const { Cell::new(0) };
    static ACTIVE: Cell<i32> = const { Cell::new(0) };
    static HOVER: Cell<i32> = const { Cell::new(0) };
    static COLORS: Cell<theme::Palette> = Cell::new(theme::palette(config::Theme::System, 0x14796c));
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn status(hwnd: HWND, message: &str) {
    // SAFETY: this thread owns the modal window. Its static control copies
    // the local NUL-terminated buffer during the call.
    unsafe {
        SetDlgItemTextW(hwnd, STATUS, wide(message).as_ptr());
    }
}

fn range(edit: HWND) -> (u32, u32) {
    let (mut start, mut end) = (0u32, 0u32);
    // SAFETY: same-thread edit writes both DWORDs synchronously. Its packed
    // return value cannot represent offsets beyond the first 65535 units.
    unsafe {
        SendMessageW(
            edit,
            EM_GETSEL,
            std::ptr::from_mut(&mut start) as WPARAM,
            std::ptr::from_mut(&mut end) as LPARAM,
        );
    }
    (start, end)
}

fn selected(units: &[u16], (start, end): (u32, u32)) -> Option<String> {
    let slice = units.get(start as usize..end as usize)?;
    if slice.is_empty() || slice.contains(&0) {
        return None;
    }
    String::from_utf16(slice).ok()
}

fn copy(hwnd: HWND, all: bool) {
    if BUSY.get() != 0 {
        return;
    }
    // SAFETY: the dialog owns the read-only edit. Bound both the allocation
    // and synchronous Unicode copy, even if a different client sent WM_SETTEXT.
    let text = unsafe {
        let edit = GetDlgItem(hwnd, TEXT);
        let count = GetWindowTextLengthW(edit) as usize;
        if count == 0 || count > MAX_UNITS {
            return;
        }
        let mut units = vec![0u16; count + 1];
        if GetWindowTextW(edit, units.as_mut_ptr(), units.len() as i32) as usize != count {
            status(hwnd, failed());
            return;
        }
        let span = if all { (0, count as u32) } else { range(edit) };
        selected(&units[..count], span)
    };
    let Some(text) = text else {
        status(
            hwnd,
            tr(("Select text to copy.", "Выделите текст для копирования.")),
        );
        return;
    };
    status(
        hwnd,
        match clipboard::publish_text(&text) {
            Ok(()) => tr(("Text copied.", "Текст скопирован.")),
            Err(clipboard::ClipboardError::AfterTransfer { .. }) => tr((
                "Text transferred. Check the clipboard before copying again.",
                "Текст передан. Проверьте буфер обмена перед повторным копированием.",
            )),
            Err(_) => tr((
                "Could not copy text. Check the clipboard.",
                "Не удалось скопировать текст. Проверьте буфер обмена.",
            )),
        },
    );
}

fn update_selection(edit: HWND) {
    let (a, b) = range(edit);
    // SAFETY: the edit and its sibling share the modal window's lifetime.
    unsafe {
        EnableWindow(
            GetDlgItem(GetParent(edit), COPY_SELECTED),
            i32::from(a < b && BUSY.get() == 0),
        );
    }
}

unsafe extern "system" fn control(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    token: usize,
    _: usize,
) -> isize {
    // SAFETY: subclass installed only on our same-thread controls. No caller
    // data is retained. The next procedure runs for every native selection,
    // accessibility and navigation request. Remove before final destruction.
    unsafe {
        let id = GetDlgCtrlID(hwnd);
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(control), token);
        } else if id == TEXT {
            // The default edit menu and keyboard handler could publish text
            // without Kirizen's clipboard history and sync exclusion marker.
            match msg {
                WM_CONTEXTMENU | WM_CUT | WM_PASTE | WM_CLEAR => return 0,
                WM_COPY => {
                    copy(GetParent(hwnd), false);
                    return 0;
                }
                WM_KEYDOWN if GetKeyState(VK_CONTROL as i32) < 0 => {
                    if wp == 0x43 || wp == VK_INSERT as usize {
                        if lp & (1 << 30) == 0 {
                            copy(GetParent(hwnd), false);
                        }
                        return 0;
                    }
                    if wp == 0x41 {
                        SendMessageW(hwnd, EM_SETSEL, 0, -1);
                        return 0;
                    }
                }
                WM_CHAR if matches!(wp, 1 | 3 | 22 | 24) => return 0,
                _ => {}
            }
            let result = DefSubclassProc(hwnd, msg, wp, lp);
            match msg {
                WM_SETTEXT | WM_SETFONT => scrollbar(hwnd),
                EM_SETSEL | WM_KEYUP | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_CAPTURECHANGED
                | WM_KILLFOCUS => update_selection(hwnd),
                _ => {}
            }
            if matches!(msg, WM_SETFOCUS | WM_KILLFOCUS) {
                InvalidateRect(GetParent(hwnd), null(), 0);
            }
            return result;
        } else if msg == WM_MOUSEMOVE && HOVER.get() != id {
            let mut watch = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                ..Default::default()
            };
            if TrackMouseEvent(&mut watch) != 0 {
                HOVER.set(id);
                InvalidateRect(hwnd, null(), 0);
            }
        } else if msg == WM_MOUSELEAVE && HOVER.get() == id {
            HOVER.set(0);
            InvalidateRect(hwnd, null(), 0);
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

fn begin(hwnd: HWND, language: i32) {
    if BUSY.get() != 0 {
        return;
    }
    // SAFETY: only this dialog uses this timer ID. No timer callback or
    // window handle is handed to the worker. Poll only during recognition.
    unsafe {
        if SetTimer(hwnd, PENDING, 16, None) == 0
            || !WORKER.with_borrow(|slot| {
                slot.as_ref()
                    .is_some_and(|w| w.request.try_send(language).is_ok())
            })
        {
            KillTimer(hwnd, PENDING);
            status(hwnd, failed());
            return;
        }
        BUSY.set(language);
        status(
            hwnd,
            tr((
                "Recognizing text on this device…",
                "Распознавание текста на этом устройстве…",
            )),
        );
        SetFocus(GetDlgItem(hwnd, IDCANCEL));
        for id in [ENGLISH, RUSSIAN, COPY_ALL, COPY_SELECTED] {
            EnableWindow(GetDlgItem(hwnd, id), 0);
        }
    }
}

fn finish(hwnd: HWND) {
    let result = WORKER.with_borrow(|s| s.as_ref().map(|w| w.result.try_recv()));
    let result = match result {
        Some(Ok(result)) => result,
        Some(Err(TryRecvError::Empty)) => return,
        _ => Err(failed()),
    };
    let language = BUSY.replace(0);
    // SAFETY: controls belong to this dialog. The edit copies the bounded
    // UTF-16 text synchronously. Failed recognition preserves the last result.
    unsafe {
        KillTimer(hwnd, PENDING);
        if language < 0 {
            EndDialog(hwnd, IDCANCEL as isize);
            return;
        }
        let edit = GetDlgItem(hwnd, TEXT);
        for id in [ENGLISH, RUSSIAN] {
            EnableWindow(GetDlgItem(hwnd, id), 1);
        }
        match result {
            Ok(text) => {
                let units = wide(&text);
                let label = if language == RUSSIAN {
                    tr(("Recognized text · Russian", "Распознанный текст · русский"))
                } else {
                    tr((
                        "Recognized text · English",
                        "Распознанный текст · английский",
                    ))
                };
                if SetWindowTextW(edit, units.as_ptr()) == 0
                    || GetWindowTextLengthW(edit) as usize != units.len() - 1
                    || SetDlgItemTextW(hwnd, LABEL, wide(label).as_ptr()) == 0
                {
                    EndDialog(hwnd, -1);
                    return;
                }
                ACTIVE.set(language);
                status(
                    hwnd,
                    tr((
                        "Ctrl+A  Select all     ·     Ctrl+C  Copy selection",
                        "Ctrl+A  Выделить всё     ·     Ctrl+C  Копировать выделенное",
                    )),
                );
                SetFocus(edit);
                SendMessageW(edit, EM_SETSEL, 0, 0);
            }
            Err(reason) => {
                status(hwnd, reason);
                SetFocus(GetDlgItem(hwnd, language));
            }
        }
        EnableWindow(GetDlgItem(hwnd, COPY_ALL), i32::from(ACTIVE.get() != 0));
        update_selection(edit);
        RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

fn px(dpi: u32, n: i32) -> i32 {
    (n * dpi as i32 + 48) / 96
}

// Keep native keyboard, wheel, hit targets and accessibility behavior. Do
// not add a theme DLL to the startup imports of every capture process.
fn theme_edit(edit: HWND, p: theme::Palette) {
    // SAFETY: resolve only the documented System32 export with its exact ABI.
    // This thread owns the edit. The static theme name outlives the call.
    unsafe {
        let module = LoadLibraryExW(w!("uxtheme.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module.is_null() {
            return;
        }
        if let Some(proc) = GetProcAddress(module, s!("SetWindowTheme")) {
            let apply = std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(HWND, *const u16, *const u16) -> i32,
            >(proc);
            // This Windows theme name is best-effort. Restore the native
            // default in contrast themes or when Windows rejects it.
            if !p.dark
                || p.background == p.surface
                || apply(edit, w!("DarkMode_Explorer"), null()) < 0
            {
                apply(edit, null(), null());
            }
        }
        FreeLibrary(module);
    }
}

fn needs_scrollbar(lines: i32, height: i32, line_height: i32) -> bool {
    lines <= 0 || line_height <= 0 || lines > height / line_height
}

fn scrollbar(edit: HWND) {
    // SAFETY: the dialog owns the EDIT and its font. Query its current
    // formatting rectangle and wrapped line count without copying OCR text.
    // Restore the borrowed DC before releasing it. Only run after layout or
    // text/font replacement, never from WM_VSCROLL or the edit's WM_SIZE.
    unsafe {
        let mut r = RECT::default();
        SendMessageW(edit, EM_GETRECT, 0, std::ptr::from_mut(&mut r) as LPARAM);
        let lines = SendMessageW(edit, EM_GETLINECOUNT, 0, 0) as i32;
        let mut metrics = TEXTMETRICW::default();
        let font = SendMessageW(edit, WM_GETFONT, 0, 0) as HGDIOBJ;
        let dc = GetDC(edit);
        if !dc.is_null() {
            let old = SelectObject(dc, font);
            if !old.is_null() {
                GetTextMetricsW(dc, &mut metrics);
                SelectObject(dc, old);
            }
            ReleaseDC(edit, dc);
        }
        let show = needs_scrollbar(lines, r.bottom - r.top, metrics.tmHeight);
        if show != (GetWindowLongW(edit, GWL_STYLE) as u32 & WS_VSCROLL != 0) {
            ShowScrollBar(edit, SB_VERT, i32::from(show));
        }
    }
}

fn refresh_theme(hwnd: HWND) {
    let settings = config::load().unwrap_or_default();
    let palette = theme::palette(settings.theme, settings.accent);
    COLORS.set(palette);
    let dark = i32::from(palette.dark);
    // SAFETY: this thread owns the dialog. DWM copies one BOOL. A rejected
    // attribute leaves the native frame unchanged.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            std::ptr::from_ref(&dark).cast(),
            4,
        );
        theme_edit(GetDlgItem(hwnd, TEXT), palette);
        RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

fn layout(hwnd: HWND) {
    // SAFETY: all controls come from our template. Scaling from the current
    // DPI and client bounds on each resize avoids cumulative pixel rounding.
    unsafe {
        let mut r = RECT::default();
        if GetClientRect(hwnd, &mut r) == 0 || r.right <= 0 || r.bottom <= 0 {
            return;
        }
        let dpi = GetDpiForWindow(hwnd).max(96);
        let s = |n| px(dpi, n);
        let left = s(18);
        let right = r.right - left;
        let width = right - left;
        let button = s(38);
        let bottom = r.bottom - s(56);
        let position = |id, x, y, w: i32, h: i32| {
            MoveWindow(GetDlgItem(hwnd, id), x, y, w.max(1), h.max(1), 0);
        };
        position(LANGUAGE, left, s(26), width - s(236), s(26));
        position(ENGLISH, right - s(224), left, s(108), button);
        position(RUSSIAN, right - s(108), left, s(108), button);
        position(LABEL, left, s(72), width, s(24));
        position(TEXT, left + s(12), s(110), width - s(24), bottom - s(184));
        scrollbar(GetDlgItem(hwnd, TEXT));
        position(STATUS, left, bottom - s(52), width, s(48));
        position(COPY_SELECTED, left, bottom, s(208), button);
        position(COPY_ALL, left + s(216), bottom, s(152), button);
        position(IDCANCEL, right - s(100), bottom, s(100), button);
        RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

fn blend(a: u32, b: u32, weight: u32) -> u32 {
    let channel =
        |shift: u32| (((a >> shift) & 255) * (100 - weight) + ((b >> shift) & 255) * weight) / 100;
    channel(0) | (channel(8) << 8) | (channel(16) << 16)
}

fn focus_edge(p: theme::Palette) -> u32 {
    if p.background == p.surface {
        p.text
    } else {
        blend(p.accent, p.text, 65)
    }
}

fn button(item: &DRAWITEMSTRUCT) {
    let p = COLORS.get();
    let id = item.CtlID as i32;
    let enabled = item.itemState & ODS_DISABLED == 0;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let hot = enabled && HOVER.get() == id;
    let active = ACTIVE.get() == id;
    let primary = enabled && (active || id == COPY_ALL);
    let high_contrast = p.background == p.surface;
    // SAFETY: WM_DRAWITEM borrows a live child and its DC for this call.
    // Restore every changed DC setting. Labels are immutable template strings.
    unsafe {
        let dc = item.hDC;
        let saved = SaveDC(dc);
        if saved == 0 {
            return;
        }
        let dpi = GetDpiForWindow(item.hwndItem).max(96);
        let focus = GetFocus() == item.hwndItem;
        let mut fill = if primary {
            p.accent
        } else if enabled {
            p.surface
        } else {
            p.background
        };
        if !high_contrast && (hot || pressed) {
            fill = blend(
                fill,
                if primary { p.text } else { p.accent },
                if pressed { 25 } else { 12 },
            );
        }
        let ink = if high_contrast && primary {
            GetSysColor(COLOR_HIGHLIGHTTEXT)
        } else if primary {
            kirizen::theme::ink(fill)
        } else if enabled {
            p.text
        } else {
            p.muted
        };
        let edge = if focus {
            focus_edge(p)
        } else if hot || high_contrast {
            p.text
        } else if primary {
            fill
        } else {
            blend(p.surface, p.text, if enabled { 36 } else { 18 })
        };
        let mut r = item.rcItem;
        SetDCBrushColor(dc, p.background);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
        // A separate ring remains visible even when the chosen accent and
        // focus ink are similar. The label stays centered within the button.
        if focus {
            smooth::round(dc, r, px(dpi, 9), p.background, edge, px(dpi, 2));
            InflateRect(&mut r, -px(dpi, 4), -px(dpi, 4));
        }
        smooth::round(
            dc,
            r,
            px(dpi, if focus { 5 } else { 8 }),
            fill,
            if focus && !high_contrast { fill } else { edge },
            px(dpi, 1),
        );
        SelectObject(dc, SendMessageW(item.hwndItem, WM_GETFONT, 0, 0) as HGDIOBJ);
        SetTextColor(dc, ink);
        SetBkMode(dc, TRANSPARENT as i32);
        let mut text = [0u16; 64];
        let count = GetWindowTextW(item.hwndItem, text.as_mut_ptr(), text.len() as i32);
        DrawTextW(
            dc,
            text.as_ptr(),
            count,
            &mut r,
            DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX,
        );
        RestoreDC(dc, saved);
    }
}

fn background(hwnd: HWND) {
    // SAFETY: pair painting calls on our dialog. WS_CLIPCHILDREN excludes
    // the native edit. Use stock objects only, independent of result length.
    unsafe {
        let p = COLORS.get();
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        if !dc.is_null() {
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(dc, p.background);
            FillRect(dc, &ps.rcPaint, brush);
            let edit = GetDlgItem(hwnd, TEXT);
            let mut r = RECT::default();
            if GetWindowRect(edit, &mut r) != 0 {
                MapWindowPoints(null_mut(), hwnd, std::ptr::from_mut(&mut r).cast(), 2);
                let dpi = GetDpiForWindow(hwnd).max(96);
                InflateRect(&mut r, px(dpi, 12), px(dpi, 10));
                let focus = GetFocus() == edit;
                let edge = if focus {
                    focus_edge(p)
                } else if p.background == p.surface {
                    p.text
                } else {
                    blend(p.surface, p.text, 36)
                };
                smooth::round(
                    dc,
                    r,
                    px(dpi, 10),
                    p.surface,
                    edge,
                    px(dpi, if focus { 2 } else { 1 }),
                );
            }
        }
        EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn dialog(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    // SAFETY: same-thread modal template. System draw and sizing pointers
    // live only for their respective messages. WM_CTLCOLOR returns a stock
    // brush. No Rust borrow remains held across synchronous window calls.
    unsafe {
        match msg {
            WM_DPICHANGED => {
                kirizen::identity::resize(hwnd, wp as u16 as u32);
                return 0;
            }
            WM_INITDIALOG => {
                kirizen::identity::attach(hwnd);
                SetDialogDpiChangeBehavior(
                    hwnd,
                    DDC_DISABLE_CONTROL_RELAYOUT,
                    DDC_DISABLE_CONTROL_RELAYOUT,
                );
                for id in BUTTONS.into_iter().chain([TEXT]) {
                    if SetWindowSubclass(GetDlgItem(hwnd, id), Some(control), 1, 0) == 0 {
                        EndDialog(hwnd, -1);
                        return 1;
                    }
                }
                SendDlgItemMessageW(hwnd, TEXT, EM_SETLIMITTEXT, MAX_UNITS, 0);
                refresh_theme(hwnd);
                layout(hwnd);
            }
            WM_SIZE if wp as u32 != SIZE_MINIMIZED => layout(hwnd),
            WM_GETMINMAXINFO if lp != 0 => {
                let dpi = GetDpiForWindow(hwnd).max(96);
                let mut area = RECT {
                    right: px(dpi, 520),
                    bottom: px(dpi, 340),
                    ..Default::default()
                };
                AdjustWindowRectExForDpi(&mut area, STYLE, 0, 0, dpi);
                (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: area.right - area.left,
                    y: area.bottom - area.top,
                };
            }
            WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_SETTINGCHANGE => refresh_theme(hwnd),
            WM_DRAWITEM if lp != 0 && BUTTONS.contains(&(wp as i32)) => {
                button(&*(lp as *const DRAWITEMSTRUCT))
            }
            WM_PAINT => background(hwnd),
            WM_ERASEBKGND => {}
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
                let id = GetDlgCtrlID(lp as HWND);
                let p = COLORS.get();
                let dc = wp as HDC;
                let fill = if id == TEXT { p.surface } else { p.background };
                SetTextColor(dc, if id == STATUS { p.muted } else { p.text });
                SetBkColor(dc, fill);
                SetDCBrushColor(dc, fill);
                return GetStockObject(DC_BRUSH) as isize;
            }
            WM_TIMER if wp == PENDING && BUSY.get() != 0 => finish(hwnd),
            WM_CLOSE if BUSY.get() != 0 => {
                BUSY.set(-1);
                status(
                    hwnd,
                    tr((
                        "Finishing recognition before closing…",
                        "Завершаем распознавание перед закрытием…",
                    )),
                );
            }
            WM_CLOSE => {
                EndDialog(hwnd, IDCANCEL as isize);
            }
            WM_COMMAND if wp >> 16 == 0 => {
                let id = if wp == IDOK as usize {
                    GetDlgCtrlID(GetFocus())
                } else {
                    wp as i32
                };
                match id {
                    IDCANCEL => {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                    ENGLISH | RUSSIAN => begin(hwnd, id),
                    COPY_ALL | COPY_SELECTED => copy(hwnd, id == COPY_ALL),
                    _ => return 0,
                }
            }
            _ => return 0,
        }
        1
    }
}

/// PMv2 manages the Segoe UI font and proposed dialog size. Child positions
/// follow the resizable client area, in template order for Tab navigation.
fn prompt() -> isize {
    let mut t = vec![
        STYLE as u16,
        (STYLE >> 16) as u16,
        0,
        0,
        9,
        0,
        0,
        346,
        218,
        0,
        0,
    ];
    t.extend(wide(tr((
        "Kirizen · Local text recognition",
        "Kirizen · Распознавание текста",
    ))));
    t.push(11);
    t.extend(wide("Segoe UI"));
    let mut item = |id: i32, kind: u16, extra: u32, text: &str| {
        if !t.len().is_multiple_of(2) {
            t.push(0);
        }
        let style = WS_VISIBLE | WS_CHILD | extra;
        t.extend([
            style as u16,
            (style >> 16) as u16,
            0,
            0,
            0,
            0,
            0,
            0,
            id as u16,
            0xffff,
            kind,
        ]);
        t.extend(wide(text));
        t.push(0);
    };
    let button = WS_TABSTOP | BS_OWNERDRAW as u32;
    item(
        LANGUAGE,
        0x82,
        0,
        tr(("Recognition language", "Язык распознавания")),
    );
    item(ENGLISH, 0x80, button, "English");
    item(RUSSIAN, 0x80, button, "Русский");
    item(
        LABEL,
        0x82,
        0,
        tr(("Recognized text", "Распознанный текст")),
    );
    item(
        TEXT,
        0x81,
        WS_TABSTOP
            | WS_VSCROLL
            | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL | ES_NOHIDESEL) as u32,
        "",
    );
    item(
        STATUS,
        0x82,
        0,
        tr((
            "Choose the language in the image. Recognition runs on this device.",
            "Выберите язык текста на снимке. Распознавание выполняется на этом устройстве.",
        )),
    );
    item(
        COPY_SELECTED,
        0x80,
        button | WS_DISABLED,
        tr(("Copy selection", "Копировать выделенное")),
    );
    item(
        COPY_ALL,
        0x80,
        button | WS_DISABLED,
        tr(("Copy all", "Копировать всё")),
    );
    item(IDCANCEL, 0x80, button, tr(("Close", "Закрыть")));
    if !t.len().is_multiple_of(2) {
        t.push(0);
    }
    let aligned: Vec<u32> = t
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| u32::from(a) | (u32::from(b) << 16))
        .collect();
    // SAFETY: local DWORD-aligned DLGTEMPLATE with nine aligned records and
    // NUL-terminated static labels. Same-thread owner may be null. The call
    // is synchronous and destroys all controls before returning.
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            aligned.as_ptr().cast(),
            GetActiveWindow(),
            Some(dialog),
            0,
        )
    }
}

pub fn show(image: ImageView<'_>) -> Result<(), &'static str> {
    thread::scope(|scope| {
        let (request, work) = mpsc::sync_channel(1);
        let (reply, result) = mpsc::sync_channel(1);
        // Borrow only the immutable image. Closing during an uncancellable
        // WinRT request pumps messages until the result arrives. Join before
        // returning the pixels to the caller, including on dialog failure.
        let worker = thread::Builder::new()
            .spawn_scoped(scope, move || {
                while let Ok(id) = work.recv() {
                    let lang = if id == ENGLISH { "en-US" } else { "ru" };
                    if reply.send(run(image, lang)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| failed())?;
        BUSY.set(0);
        ACTIVE.set(0);
        HOVER.set(0);
        WORKER.set(Some(Worker { request, result }));
        let exit = prompt();
        WORKER.set(None);
        worker.join().map_err(|_| failed())?;
        if exit == IDCANCEL as isize {
            Ok(())
        } else {
            Err(failed())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kirizen::image::Layout;
    #[test]
    fn native_scrollbar_tracks_wrapped_lines_and_fails_visible() {
        assert!(!needs_scrollbar(1, 21, 21));
        assert!(!needs_scrollbar(4, 84, 21));
        assert!(needs_scrollbar(4, 83, 21));
        assert!(needs_scrollbar(5, 84, 21));
        assert!(needs_scrollbar(2, 200, 0));
        assert!(needs_scrollbar(0, 200, 21));
    }

    #[test]
    fn missing_language_and_unavailable_engine_are_distinct() {
        assert_ne!(missing_language("ru"), missing_language("en-US"));
        for language in ["ru", "en-US"] {
            assert_ne!(missing_language(language), unavailable());
        }
    }
    #[test]
    fn selection_uses_full_unicode_edit_offsets() {
        let mut units = vec![0x41; 65536];
        units.extend("Я\r\n🌱".encode_utf16());
        assert_eq!(selected(&units, (65536, 65541)).as_deref(), Some("Я\r\n🌱"));
        assert_eq!(selected(&units, (65539, 65541)).as_deref(), Some("🌱"));
        for span in [(0, 0), (12, 4), (0, 65542), (65539, 65540), (65540, 65541)] {
            assert_eq!(selected(&units, span), None);
        }
        assert_eq!(selected(&[65, 0, 66], (0, 3)), None);
    }

    #[test]
    fn gray_handles_stride_and_alpha() {
        let bytes = [0, 0, 255, 0, 1, 1, 1, 1, 0, 255, 0, 255, 2, 2, 2, 2];
        let layout = Layout::new(1, 2, 8).unwrap();
        assert_eq!(
            gray(ImageView::new(layout, &bytes).unwrap()).unwrap(),
            [77, 149]
        );
        assert_eq!(
            gray(ImageView::bgra(layout, &bytes).unwrap()).unwrap(),
            [255, 149]
        );
    }
    #[test]
    #[ignore = "explicit local OCR language qualification using synthetic Segoe UI text"]
    fn installed_languages() {
        let mut errors = 0;
        for (lang, phrase) in [("en-US", "Summer garden"), ("ru", "Летний сад")] {
            let (w, h, coverage) = crate::editor::ocr_fixture(phrase);
            let layout = Layout::packed(w + 48, h + 48).unwrap();
            let mut image = vec![255; layout.byte_len()];
            for (i, c) in coverage.into_iter().enumerate() {
                let at = (i / w as usize + 24) * layout.stride() + (i % w as usize + 24) * 4;
                image[at..at + 3].fill(255 - c);
            }
            let view = ImageView::new(layout, &image).unwrap();
            for index in 0..3 {
                let start = std::time::Instant::now();
                let result = recognize(view, lang);
                let exact = result.as_deref() == Ok(phrase);
                println!(
                    "ocr language={lang} trial={index} total_us={} success={} exact={exact}",
                    start.elapsed().as_micros(),
                    result.is_ok()
                );
                errors += usize::from(!exact);
            }
        }
        assert_eq!(
            errors, 0,
            "Windows OCR did not exactly match one or more synthetic fixtures"
        );
    }
}
