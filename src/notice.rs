//! Modal notices use native dialog navigation, accessible labels and button IDs.
use crate::{
    config,
    locale::{key, tr},
    smooth, theme,
};
use std::{cell::Cell, ptr};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, SIZE, WPARAM},
        Graphics::{
            Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::*,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_HOTLIGHT, ODS_SELECTED},
            HiDpi::{
                AdjustWindowRectExForDpi, DDC_DISABLE_ALL, GetDpiForWindow,
                SetDialogDpiChangeBehavior,
            },
            Input::KeyboardAndMouse::{GetActiveWindow, GetFocus},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

thread_local! {
    static CURRENT: Cell<Option<(theme::Palette,Kind)>> = const { Cell::new(None) };
}

fn palette() -> theme::Palette {
    let settings = config::load().unwrap_or_default();
    theme::palette(settings.theme, settings.accent)
}

/// Paint a button using its native text, state and DPI.
/// # Safety
/// Caller must supply a live WM_DRAWITEM payload for a button on this UI thread.
pub unsafe fn draw_button(item: &DRAWITEMSTRUCT, p: theme::Palette) {
    // SAFETY: this wrapper forwards the same drawing contract.
    unsafe {
        paint_button(item, p, false);
    }
}

unsafe fn paint_button(item: &DRAWITEMSTRUCT, p: theme::Palette, compact: bool) {
    let focus = item.itemState & ODS_FOCUS != 0;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let dc = item.hDC;
    let mut r = item.rcItem;
    // SAFETY: WM_DRAWITEM lends this thread the button, its DC and its font.
    // Restore the DC before returning. Only the stock brush is used.
    unsafe {
        let saved = SaveDC(dc);
        if saved == 0 {
            return;
        }
        let dpi = scale_for(item.hwndItem);
        let px = |n: i32| (n * dpi + 48) / 96;
        SetDCBrushColor(dc, p.background);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
        let (fill, ink) = if item.itemState & ODS_DISABLED != 0 {
            (p.background, p.muted)
        } else if pressed {
            (p.text, p.surface)
        } else if focus || item.itemState & ODS_HOTLIGHT != 0 {
            (p.accent, theme::ink(p.accent))
        } else {
            (p.surface, p.text)
        };
        let edge = if focus { p.text } else { p.muted };
        smooth::round(dc, r, px(9), fill, edge, px(if focus { 2 } else { 1 }));
        if focus {
            InflateRect(&mut r, -px(4), -px(4));
            // The doubled, antialiased edge above is the keyboard focus indicator.
        }
        let button = compact.then(|| Font::new(14, 400, dpi));
        let font = button.as_ref().map_or_else(
            || SendMessageW(item.hwndItem, WM_GETFONT, 0, 0) as HGDIOBJ,
            |f| f.0,
        );
        SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, ink);
        let mut label = [0; 96];
        let count = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
        DrawTextW(
            dc,
            label.as_ptr(),
            count,
            &mut r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        RestoreDC(dc, saved);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Error,
    Warning,
    Info,
    Success,
    Question,
}

impl Kind {
    fn from_flags(flags: u32) -> Self {
        match flags & MB_ICONMASK {
            MB_ICONERROR => Self::Error,
            MB_ICONWARNING => Self::Warning,
            MB_ICONQUESTION => Self::Question,
            MB_ICONINFORMATION => Self::Info,
            _ if flags & MB_TYPEMASK == MB_YESNO => Self::Question,
            _ => Self::Info,
        }
    }

    fn title(self, message: &str) -> &'static str {
        if message == tr(key::THE_KIRIZEN_STARTUP_ENTRY_CHANGED) {
            return tr(("Startup registration conflict", "Конфликт автозапуска"));
        }
        if message == tr(key::SELECTION_SHORTCUTS) {
            return tr(("Capture shortcuts", "Клавиши захвата"));
        }
        if message == tr(key::BAD_PNG) {
            return tr(("Unable to open image", "Не удалось открыть снимок"));
        }
        if message.ends_with(tr(key::SAVE_AS_PNG_INSTEAD)) {
            return tr(("Unable to copy image", "Не удалось скопировать снимок"));
        }
        tr(match self {
            Self::Error => ("Error", "Ошибка"),
            Self::Warning => ("Warning", "Предупреждение"),
            Self::Info => ("Information", "Информация"),
            Self::Success => ("Saved", "Сохранено"),
            Self::Question => ("Confirm action", "Подтвердите действие"),
        })
    }

    fn badge(self, dc: HDC, p: theme::Palette, dpi: i32) {
        let px = |n| scaled(n, dpi);
        let color = if p.surface == p.background {
            p.text
        } else {
            let (light, dark) = match self {
                Self::Error => (0xbe303a, 0xff939b),
                Self::Warning => (0x975600, 0xffc46a),
                Self::Info => (0x2163b6, 0x92c4ff),
                Self::Success => (0x107751, 0x78dfac),
                Self::Question => (0x6952b7, 0xc3b1ff),
            };
            theme::native(if p.dark { dark } else { light })
        };
        let parts: &[&[(i32, i32)]] = match self {
            Self::Error => &[&[(11, 11), (21, 21)], &[(21, 11), (11, 21)]],
            Self::Warning => &[&[(16, 9), (16, 17)], &[(16, 22), (16, 22)]],
            Self::Info => &[
                &[(16, 10), (16, 10)],
                &[(14, 15), (16, 15), (16, 22)],
                &[(14, 22), (18, 22)],
            ],
            Self::Success => &[&[(9, 16), (14, 21), (23, 11)]],
            Self::Question => &[
                &[
                    (12, 12),
                    (13, 10),
                    (15, 9),
                    (18, 9),
                    (20, 11),
                    (20, 14),
                    (16, 17),
                    (16, 18),
                ],
                &[(16, 22), (16, 22)],
            ],
        };
        // SAFETY: this method receives a synchronous WM_DRAWITEM DC. All
        // geometry is local to the heading's client area.
        unsafe {
            smooth::round(
                dc,
                RECT {
                    left: px(1),
                    top: px(1),
                    right: px(31),
                    bottom: px(31),
                },
                px(15),
                p.background,
                color,
                px(2),
            );
            for part in parts {
                let points: Vec<_> = part.iter().map(|&(x, y)| (px(x), px(y))).collect();
                smooth::line(dc, &points, color, px(2));
            }
        }
    }
}

fn scaled(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

fn scale_for(hwnd: HWND) -> i32 {
    #[cfg(test)]
    if let Some(scale) = PREVIEW_DPI.get() {
        return scale;
    }
    // SAFETY: dialog or child on the calling thread.
    unsafe { GetDpiForWindow(hwnd).clamp(96, 960) as i32 }
}

struct Font(HFONT);

impl Font {
    fn new(size: i32, weight: i32, dpi: i32) -> Self {
        // SAFETY: the family is static. The returned font is owned by Self.
        Self(unsafe {
            CreateFontW(
                -scaled(size, dpi),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                CLEARTYPE_QUALITY.into(),
                0,
                w!("Segoe UI"),
            )
        })
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: all selections are restored before the local fonts drop.
        unsafe {
            if !self.0.is_null() {
                DeleteObject(self.0);
            }
        }
    }
}

fn text(hwnd: HWND) -> String {
    let mut buffer = [0; 4097];
    // SAFETY: bounded by the message limit in display, with a final NUL.
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len as usize])
}

fn measure(dc: HDC, words: &[u16]) -> Option<i32> {
    let mut size = SIZE::default();
    // SAFETY: the UTF-16 slice and output are valid for this synchronous call.
    (unsafe { GetTextExtentPoint32W(dc, words.as_ptr(), words.len() as i32, &mut size) } != 0)
        .then_some(size.cx)
}

// Only application-authored phrases can carry emphasis. A device, window
// title or file name containing markup is always literal text.
fn paragraphs(message: &str) -> (&str, &str, &'static str) {
    if message == tr(key::THE_KIRIZEN_STARTUP_ENTRY_CHANGED)
        && let Some((before, after)) = message.split_once(". ")
    {
        return (
            &message[..before.len() + 1],
            after,
            tr(("another installation", "другой установке")),
        );
    }
    if let Some((main, detail)) = message.split_once("\n\n") {
        return (main, detail, "");
    }
    (message, "", "")
}

// Use the very same line breaking in measurement and WM_DRAWITEM. Separate
// styles never change the accessible label, native button IDs or tab order.
fn body(dc: HDC, message: &str, width: i32, dpi: i32, draw: bool) -> Option<i32> {
    let normal = Font::new(17, 400, dpi);
    let bold = Font::new(17, 600, dpi);
    let detail = Font::new(15, 400, dpi);
    let px = |n| scaled(n, dpi);
    let (main, secondary, emphasis) = paragraphs(message);
    let mut y = 0;
    // SAFETY: restore the DC even on measurement failure before dropping
    // the local font handles. TextOutW consumes each word synchronously.
    unsafe {
        let saved = SaveDC(dc);
        if saved == 0 {
            return None;
        }
        let result = (|| {
            for (paragraph, font, height) in
                [(main, normal.0, px(24)), (secondary, detail.0, px(22))]
            {
                if paragraph.is_empty() {
                    continue;
                }
                if y > 0 {
                    y += px(6);
                }
                let span = (!emphasis.is_empty())
                    .then(|| paragraph.find(emphasis))
                    .flatten();
                let mut offset = 0;
                for line in paragraph.split('\n') {
                    let mut x = 0;
                    let stripped = line.trim_end_matches('\r');
                    if stripped.is_empty() {
                        y += px(9);
                    }
                    for word in stripped.split_inclusive(' ') {
                        let strong = span
                            .is_some_and(|start| (start..start + emphasis.len()).contains(&offset));
                        let face = if strong { bold.0 } else { font };
                        if face.is_null() || SelectObject(dc, face).is_null() {
                            return None;
                        }
                        let run: Vec<_> = word.encode_utf16().collect();
                        let mut remaining = run.as_slice();
                        let mut w = measure(dc, remaining)?;
                        if x > 0 && x + w > width {
                            x = 0;
                            y += height;
                        }
                        // Paths and device identifiers often have no spaces.
                        // Wrap the literal text without splitting a surrogate.
                        while w > width {
                            let mut count = 0;
                            let mut size = SIZE::default();
                            if GetTextExtentExPointW(
                                dc,
                                remaining.as_ptr(),
                                remaining.len() as i32,
                                width,
                                &mut count,
                                ptr::null_mut(),
                                &mut size,
                            ) == 0
                            {
                                return None;
                            }
                            let mut n = usize::try_from(count).ok()?;
                            if n >= remaining.len() || n == 0 {
                                return None;
                            }
                            if (0xd800..=0xdbff).contains(&remaining[n - 1]) {
                                n -= 1;
                            }
                            if n == 0 {
                                return None;
                            }
                            if draw {
                                TextOutW(dc, 0, y, remaining.as_ptr(), n as i32);
                            }
                            y += height;
                            remaining = &remaining[n..];
                            w = measure(dc, remaining)?;
                        }
                        if draw {
                            TextOutW(dc, x, y, remaining.as_ptr(), remaining.len() as i32);
                        }
                        x += w;
                        offset += word.len();
                    }
                    if !stripped.is_empty() {
                        y += height;
                    }
                    offset += line.len() - stripped.len() + 1;
                }
            }
            Some(y)
        })();
        RestoreDC(dc, saved);
        result
    }
}

fn layout(hwnd: HWND, dpi: i32, anchor: Option<RECT>) -> bool {
    let px = |n| scaled(n, dpi);
    let button = Font::new(14, 400, dpi);
    let heading = Font::new(20, 600, dpi);
    // SAFETY: our native dialog owns the heading, body and buttons. Release
    // all DC references before synchronously moving windows on this thread.
    unsafe {
        let title = GetDlgItem(hwnd, 100);
        let label = GetDlgItem(hwnd, 65535);
        let message = text(label);
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return false;
        }
        let saved = SaveDC(dc);
        let mut actions = Vec::new();
        let mut width = px(if message.chars().count() > 130 {
            560
        } else {
            452
        });
        let measured = (|| {
            if saved == 0 || message.is_empty() || SelectObject(dc, button.0).is_null() {
                return None;
            }
            let mut required = px(36);
            for id in [IDNO, IDCANCEL, IDYES, IDOK] {
                let h = GetDlgItem(hwnd, id);
                if !h.is_null() {
                    let w = (measure(dc, &text(h).encode_utf16().collect::<Vec<_>>())? + px(36))
                        .max(px(88));
                    required += w + px(8);
                    actions.push((h, w));
                }
            }
            if SelectObject(dc, heading.0).is_null() {
                return None;
            }
            let heading_width = measure(dc, &text(title).encode_utf16().collect::<Vec<_>>())?;
            width = width.max(required).max(heading_width + px(92));
            body(dc, &message, width - px(44), dpi, false)
        })();
        if saved != 0 {
            RestoreDC(dc, saved);
        }
        ReleaseDC(hwnd, dc);
        let Some(height) = measured else {
            return false;
        };
        let row = px(64) + height + px(22);
        let mut frame = RECT {
            right: width,
            bottom: row + px(56),
            ..Default::default()
        };
        if AdjustWindowRectExForDpi(
            &mut frame,
            GetWindowLongW(hwnd, GWL_STYLE) as u32,
            0,
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
            GetDpiForWindow(hwnd),
        ) == 0
        {
            return false;
        }
        let mut rect = RECT::default();
        if let Some(proposed) = anchor {
            rect = proposed;
        } else if GetWindowRect(hwnd, &mut rect) == 0 {
            return false;
        }
        let monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return false;
        }
        let bounds = info.rcWork;
        let outer_w = frame.right - frame.left;
        let outer_h = frame.bottom - frame.top;
        if outer_w > bounds.right - bounds.left || outer_h > bounds.bottom - bounds.top {
            return false;
        }
        let left =
            ((rect.left + rect.right - outer_w) / 2).clamp(bounds.left, bounds.right - outer_w);
        let top =
            ((rect.top + rect.bottom - outer_h) / 2).clamp(bounds.top, bounds.bottom - outer_h);
        if SetWindowPos(
            hwnd,
            ptr::null_mut(),
            left,
            top,
            outer_w,
            outer_h,
            SWP_NOACTIVATE | SWP_NOZORDER,
        ) == 0
        {
            return false;
        }
        MoveWindow(title, px(22), px(18), width - px(44), px(32), 1);
        MoveWindow(label, px(22), px(64), width - px(44), height, 1);
        let mut right = width - px(22);
        for (h, w) in actions {
            MoveWindow(h, right - w, row, w, px(36), 1);
            right -= w + px(8);
        }
        true
    }
}

fn draw_label(item: &DRAWITEMSTRUCT, kind: Kind, p: theme::Palette) {
    let dc = item.hDC;
    let dpi = scale_for(item.hwndItem);
    let label = text(item.hwndItem);
    let mut rect = item.rcItem;
    let heading = Font::new(20, 600, dpi);
    // SAFETY: this draw item and DC are live until the callback returns.
    unsafe {
        let saved = SaveDC(dc);
        if saved == 0 {
            return;
        }
        SetDCBrushColor(dc, p.background);
        FillRect(dc, &rect, GetStockObject(DC_BRUSH));
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, p.text);
        if item.CtlID == 100 {
            kind.badge(dc, p, dpi);
            SelectObject(dc, heading.0);
            rect.left += scaled(44, dpi);
            let wide: Vec<_> = label.encode_utf16().collect();
            DrawTextW(
                dc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut rect,
                DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        } else {
            body(dc, &label, rect.right, dpi, true);
        }
        RestoreDC(dc, saved);
    }
}

unsafe extern "system" fn dialog(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    let Some((mut p, kind)) = CURRENT.get() else {
        return 0;
    };
    // SAFETY: synchronous UI thread callback. Windows lends the DC and draw
    // structure only during their messages. DWM copies one BOOL. Children
    // belong to this dialog and the stock brush needs no cleanup.
    unsafe {
        match msg {
            WM_DPICHANGED if lp != 0 => {
                let dpi = wp as u16;
                crate::identity::resize(hwnd, u32::from(dpi));
                if !layout(hwnd, i32::from(dpi), Some(*(lp as *const RECT))) {
                    EndDialog(hwnd, -1);
                }
            }
            WM_INITDIALOG | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                if msg == WM_INITDIALOG {
                    crate::identity::attach(hwnd);
                    SetDialogDpiChangeBehavior(hwnd, DDC_DISABLE_ALL, DDC_DISABLE_ALL);
                    if !layout(hwnd, scale_for(hwnd), None) {
                        EndDialog(hwnd, -1);
                        return 1;
                    }
                } else {
                    p = palette();
                    CURRENT.set(Some((p, kind)));
                }
                let dark = i32::from(p.dark);
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                    ptr::from_ref(&dark).cast(),
                    4,
                );
                RedrawWindow(
                    hwnd,
                    ptr::null(),
                    ptr::null_mut(),
                    RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
                );
            }
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC => {
                let dc = wp as HDC;
                SetTextColor(dc, p.text);
                SetBkColor(dc, p.background);
                SetDCBrushColor(dc, p.background);
                return GetStockObject(DC_BRUSH) as isize;
            }
            WM_DRAWITEM if lp != 0 && matches!(wp as u16, 100 | 65535) => {
                draw_label(&*(lp as *const DRAWITEMSTRUCT), kind, p);
            }
            WM_DRAWITEM if lp != 0 && matches!(wp as i32, IDOK | IDCANCEL | IDYES | IDNO) => {
                paint_button(&*(lp as *const DRAWITEMSTRUCT), p, true);
            }
            WM_CLOSE | WM_COMMAND if msg == WM_CLOSE || wp >> 16 == 0 => {
                let cancel = if !GetDlgItem(hwnd, IDNO).is_null() {
                    IDNO
                } else if !GetDlgItem(hwnd, IDCANCEL).is_null() {
                    IDCANCEL
                } else {
                    IDOK
                };
                // Owner-drawn buttons can receive Enter as an implicit IDOK.
                // Only an explicitly focused or clicked action may confirm.
                let id = if msg == WM_CLOSE || wp == IDCANCEL as usize {
                    cancel
                } else if wp == IDOK as usize && lp == 0 {
                    GetDlgCtrlID(GetFocus())
                } else {
                    wp as i32
                };
                if matches!(id, IDOK | IDCANCEL | IDYES | IDNO) && !GetDlgItem(hwnd, id).is_null() {
                    EndDialog(hwnd, id as isize);
                }
            }
            _ => return 0,
        }
        1
    }
}

#[derive(Clone, Copy)]
struct Actions {
    title: &'static str,
    accept: &'static str,
    cancel: &'static str,
}

fn template(message: &str, flags: u32, kind: Kind, actions: Option<Actions>) -> Vec<u32> {
    let buttons = flags & MB_TYPEMASK;
    let style =
        WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_SETFONT | DS_MODALFRAME | DS_CENTER) as u32;
    let ex = if flags & MB_TOPMOST != 0 {
        WS_EX_TOPMOST
    } else {
        0
    };
    let count = if buttons == MB_OK { 3 } else { 4 };
    // Windows creates real native labels and buttons from this aligned
    // template. Final positions use measured pixel metrics at WM_INITDIALOG.
    let mut t = vec![
        style as u16,
        (style >> 16) as u16,
        ex as u16,
        (ex >> 16) as u16,
        count,
        0,
        0,
        206,
        74,
        0,
        0,
    ];
    t.extend("Kirizen".encode_utf16().chain([0, 10]));
    t.extend("Segoe UI".encode_utf16().chain([0]));
    let mut item = |id: i32, class: u16, extra: u32, label: &str| {
        if !t.len().is_multiple_of(2) {
            t.push(0);
        }
        let style = WS_VISIBLE | WS_CHILD | extra;
        t.extend([style as u16, (style >> 16) as u16, 0, 0, 0, 0, 1, 1]);
        t.extend([id as u16, 0xffff, class]);
        t.extend(label.encode_utf16().chain([0, 0]));
    };
    item(
        100,
        0x82,
        13,
        actions.map_or_else(|| kind.title(message), |a| a.title),
    );
    item(65535, 0x82, 13 | 0x80, message); // SS_OWNERDRAW | SS_NOPREFIX
    let mut add = |id, label| item(id, 0x80, WS_TABSTOP | BS_OWNERDRAW as u32, label);
    // Initial focus stays on the safe choice.
    match buttons {
        MB_YESNO => {
            add(IDNO, actions.map_or(tr(("No", "Нет")), |a| a.cancel));
            add(IDYES, actions.map_or(tr(("Yes", "Да")), |a| a.accept));
        }
        MB_OKCANCEL => {
            add(IDCANCEL, tr(("Cancel", "Отмена")));
            add(IDOK, tr(("Continue", "Продолжить")));
        }
        _ => add(IDOK, tr(("OK", "ОК"))),
    }
    if !t.len().is_multiple_of(2) {
        t.push(0);
    }
    t.as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| u32::from(a) | (u32::from(b) << 16))
        .collect()
}

/// Return standard MessageBox IDs. Unrecognized options stay with Windows.
pub fn show(message: &str, buttons: u32) -> i32 {
    let kind = Kind::from_flags(buttons);
    let actions = (buttons & MB_TYPEMASK == MB_YESNO
        && message.ends_with(tr(key::SAVE_AS_PNG_INSTEAD)))
    .then(|| Actions {
        title: kind.title(message),
        accept: tr(("Save PNG", "Сохранить PNG")),
        cancel: tr(("Cancel", "Отмена")),
    });
    display(message, buttons, actions, kind)
}

pub fn success(message: &str) {
    display(message, MB_ICONINFORMATION, None, Kind::Success);
}

pub fn confirm(
    message: &str,
    title: &'static str,
    accept: &'static str,
    cancel: &'static str,
) -> bool {
    display(
        message,
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
        Some(Actions {
            title,
            accept,
            cancel,
        }),
        Kind::Question,
    ) == IDYES
}

pub fn discard() -> bool {
    display(
        tr((
            "Close without saving? Unsaved changes will be lost.",
            "Закрыть без сохранения? Несохранённые изменения будут потеряны.",
        )),
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        Some(Actions {
            title: tr(("Discard changes?", "Отменить изменения?")),
            accept: tr(("Discard", "Не сохранять")),
            cancel: tr(("Continue editing", "Продолжить правку")),
        }),
        Kind::Warning,
    ) == IDYES
}

pub fn delete(message: &str) -> bool {
    display(
        message,
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        Some(Actions {
            title: tr(("Delete from history?", "Удалить из истории?")),
            accept: tr(("Delete", "Удалить")),
            cancel: tr(("Keep", "Оставить")),
        }),
        Kind::Warning,
    ) == IDYES
}

fn display(message: &str, buttons: u32, actions: Option<Actions>, kind: Kind) -> i32 {
    let options = buttons & !(MB_ICONMASK | MB_TOPMOST);
    let flags = if options == MB_OKCANCEL {
        buttons | MB_DEFBUTTON2
    } else {
        buttons
    };
    let supported = matches!(options, MB_OK | MB_OKCANCEL)
        || options == (MB_YESNO | MB_DEFBUTTON2)
        || options == (MB_OKCANCEL | MB_DEFBUTTON2);
    // SAFETY: use only this thread's active window or a null owner. The
    // aligned template and terminated strings outlive both modal calls.
    // Reject embedded terminators and resource ordinals in template text.
    unsafe {
        let owner = GetActiveWindow();
        if supported
            && matches!(
                buttons & MB_ICONMASK,
                0 | MB_ICONERROR | MB_ICONQUESTION | MB_ICONWARNING | MB_ICONINFORMATION
            )
            && actions.is_none_or(|a| {
                [a.title, a.accept, a.cancel]
                    .into_iter()
                    .all(|s| !s.is_empty() && s.len() <= 90 && !s.contains(['\0', '\u{ffff}']))
            })
            && message.len() <= 4096
            && !message.contains(['\0', '\u{ffff}'])
        {
            let data = template(message, flags, kind, actions);
            let previous = CURRENT.replace(Some((palette(), kind)));
            let result = DialogBoxIndirectParamW(
                GetModuleHandleW(ptr::null()),
                data.as_ptr().cast(),
                owner,
                Some(dialog),
                0,
            );
            CURRENT.set(previous);
            if result > 0 {
                return result as i32;
            }
        }
        let text: Vec<_> = message.encode_utf16().chain([0]).collect();
        MessageBoxW(owner, text.as_ptr(), w!("Kirizen"), flags)
    }
}

#[cfg(test)]
thread_local! { static PREVIEW_DPI: Cell<Option<i32>> = const { Cell::new(None) }; }

#[cfg(test)]
#[test]
#[ignore = "inactive desktop gallery only"]
fn preview() {
    use crate::{config::Language, locale::set_language};
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
    };
    let request = std::env::var("KIRIZEN_NOTICE_GALLERY").unwrap();
    let (scale, language) = request.split_once('-').unwrap();
    let dpi = scale.parse::<i32>().unwrap();
    assert!(matches!(dpi, 96 | 144 | 192));
    PREVIEW_DPI.set(Some(dpi));
    set_language(match language {
        "en" => Language::English,
        "ru" => Language::Russian,
        _ => panic!("unsupported language"),
    });
    // SAFETY: changes only this test thread's DPI context.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    assert_eq!(
        show(tr(key::THE_KIRIZEN_STARTUP_ENTRY_CHANGED), MB_ICONERROR),
        IDOK
    );
    assert_eq!(
        show(
            tr((
                "Pause and stop use the same shortcut. The previous shortcuts will be kept.",
                "Для паузы и остановки выбрано одно сочетание клавиш. Прежние сочетания сохранятся."
            )),
            MB_ICONWARNING
        ),
        IDOK
    );
    assert_eq!(show(tr(key::SELECTION_SHORTCUTS), MB_ICONINFORMATION), IDOK);
    success(tr(key::PNG_SAVED));
    assert!(!discard());
    assert!(!confirm(
        tr((
            "Use the selected microphone for this recording?",
            "Использовать выбранный микрофон для этой записи?"
        )),
        tr(("Microphone access", "Доступ к микрофону")),
        tr(("Use microphone", "Использовать")),
        tr(("Cancel", "Отмена"))
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plain_acknowledgement_is_information_and_explicit_icons_win() {
        assert!(Kind::from_flags(MB_OK) == Kind::Info);
        assert!(Kind::from_flags(MB_YESNO | MB_DEFBUTTON2) == Kind::Question);
        assert!(Kind::from_flags(MB_YESNO | MB_ICONWARNING) == Kind::Warning);
    }
    #[test]
    fn emphasis_is_limited_to_known_messages() {
        let (main, detail, phrase) = paragraphs(tr(key::THE_KIRIZEN_STARTUP_ENTRY_CHANGED));
        assert!(main.contains(phrase) && !phrase.is_empty() && !detail.is_empty());
        assert_eq!(paragraphs("**Device**\n\nPath"), ("**Device**", "Path", ""));
    }
}
