//! Modal notices use native dialog navigation, accessible labels and button IDs.
use crate::{config, locale::tr, smooth, theme};
use std::{cell::Cell, ptr};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::*,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED},
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{GetActiveWindow, GetFocus},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

thread_local! {
    static COLORS: Cell<Option<theme::Palette>> = const { Cell::new(None) };
}

fn palette() -> theme::Palette {
    let settings = config::load().unwrap_or_default();
    theme::palette(settings.theme, settings.accent)
}

/// Paint a button using its native text, state and DPI.
/// # Safety
/// Caller must supply a live WM_DRAWITEM payload for a button on this UI thread.
pub unsafe fn draw_button(item: &DRAWITEMSTRUCT, p: theme::Palette) {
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
        let dpi = GetDpiForWindow(item.hwndItem).max(96) as i32;
        let px = |n: i32| (n * dpi + 48) / 96;
        SetDCBrushColor(dc, p.background);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
        let (fill, ink) = if pressed {
            (p.text, p.surface)
        } else {
            (p.surface, p.text)
        };
        let edge = if focus { ink } else { p.muted };
        smooth::round(dc, r, px(7), fill, edge, px(if focus { 2 } else { 1 }));
        if focus {
            InflateRect(&mut r, -px(4), -px(4));
            // The doubled, antialiased edge above is the keyboard focus indicator.
        }
        SelectObject(dc, SendMessageW(item.hwndItem, WM_GETFONT, 0, 0) as HGDIOBJ);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, ink);
        let mut label = [0; 24];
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

fn fits(hwnd: HWND) -> bool {
    // SAFETY: measure the label with its native font before showing. The DC
    // belongs to this UI thread. Restore the font and release it on all paths.
    unsafe {
        let label = GetDlgItem(hwnd, 65535);
        let mut r = RECT::default();
        let mut text = [0; 1024];
        let len = GetWindowTextW(label, text.as_mut_ptr(), text.len() as i32);
        if len <= 0 || len as usize >= text.len() - 1 || GetClientRect(label, &mut r) == 0 {
            return false;
        }
        let dc = GetDC(label);
        if dc.is_null() {
            return false;
        }
        let old = SelectObject(dc, SendMessageW(label, WM_GETFONT, 0, 0) as HGDIOBJ);
        let mut needed = r;
        let height = DrawTextW(
            dc,
            text.as_ptr(),
            len,
            &mut needed,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        ReleaseDC(label, dc);
        !old.is_null() && height > 0 && height <= r.bottom && needed.right <= r.right
    }
}

unsafe extern "system" fn dialog(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    let Some(mut p) = COLORS.get() else { return 0 };
    // SAFETY: synchronous UI thread callback. Windows lends the DC and draw
    // structure only during their messages. DWM copies one BOOL. Children
    // belong to this dialog and the stock brush needs no cleanup.
    unsafe {
        match msg {
            WM_INITDIALOG if !fits(hwnd) => {
                EndDialog(hwnd, -1);
            }
            WM_INITDIALOG | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                if msg != WM_INITDIALOG {
                    p = palette();
                    COLORS.set(Some(p));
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
            WM_DRAWITEM if lp != 0 && matches!(wp as i32, IDOK | IDCANCEL | IDYES | IDNO) => {
                draw_button(&*(lp as *const DRAWITEMSTRUCT), p);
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

fn template(message: &str, flags: u32) -> Vec<u32> {
    let kind = flags & MB_TYPEMASK;
    let style =
        WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_SETFONT | DS_MODALFRAME | DS_CENTER) as u32;
    let ex = if flags & MB_TOPMOST != 0 {
        WS_EX_TOPMOST
    } else {
        0
    };
    let heading = match flags & MB_ICONMASK {
        MB_ICONERROR => tr(("Error", "Ошибка")),
        MB_ICONWARNING => tr(("Warning", "Предупреждение")),
        MB_ICONINFORMATION => tr(("Information", "Информация")),
        _ => tr(("Confirmation", "Подтверждение")),
    };
    let count = if kind == MB_OK { 3 } else { 4 };
    // The PMv2 dialog manager scales both the font and these dialog units.
    let lines = message
        .split('\n')
        .map(|s| s.chars().count().max(1).div_ceil(48))
        .sum::<usize>();
    let height = lines.clamp(2, 18) as u16 * 10 + 18;
    let mut t = vec![
        style as u16,
        (style >> 16) as u16,
        ex as u16,
        (ex >> 16) as u16,
        count,
        0,
        0,
        240,
        height + 53,
        0,
        0,
    ];
    t.extend("Kirizen".encode_utf16().chain([0, 10]));
    t.extend("Segoe UI".encode_utf16().chain([0]));
    let mut item = |id: i32, class: u16, extra: u32, rect: [u16; 4], text: &str| {
        if !t.len().is_multiple_of(2) {
            t.push(0);
        }
        let style = WS_VISIBLE | WS_CHILD | extra;
        t.extend([style as u16, (style >> 16) as u16, 0, 0]);
        t.extend(rect);
        t.extend([id as u16, 0xffff, class]);
        t.extend(text.encode_utf16().chain([0, 0]));
    };
    item(100, 0x82, 0, [12, 11, 216, 12], heading);
    item(
        65535,
        0x82,
        0x80, /* SS_NOPREFIX */
        [12, 25, 216, height - 14],
        message,
    );
    let mut add = |id, x, label| {
        item(
            id,
            0x80,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            [x, height + 22, 56, 20],
            label,
        )
    };
    // The first tab stop receives initial focus, including after DPI scaling.
    match kind {
        MB_YESNO => {
            add(IDNO, 172, tr(("No", "Нет")));
            add(IDYES, 110, tr(("Yes", "Да")));
        }
        MB_OKCANCEL => {
            add(IDCANCEL, 172, tr(("Cancel", "Отмена")));
            add(IDOK, 110, tr(("OK", "ОК")));
        }
        _ => add(IDOK, 172, tr(("OK", "ОК"))),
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
            && message.len() <= 4096
            && !message.contains(['\0', '\u{ffff}'])
        {
            let data = template(message, flags);
            let previous = COLORS.replace(Some(palette()));
            let result = DialogBoxIndirectParamW(
                GetModuleHandleW(ptr::null()),
                data.as_ptr().cast(),
                owner,
                Some(dialog),
                0,
            );
            COLORS.set(previous);
            if result > 0 {
                return result as i32;
            }
        }
        let text: Vec<_> = message.encode_utf16().chain([0]).collect();
        MessageBoxW(owner, text.as_ptr(), w!("Kirizen"), flags)
    }
}
