//! Read only the committed source sample. The lens holds no DIB or document
//! handles. Windows COLORREF uses BGR order, unlike the editor's RGB integers.
use kirizen::{
    clipboard, config,
    image::ImageView,
    locale::{error, tr},
    notice, theme,
};
use std::{cell::Cell, ptr};
use windows_sys::{
    Win32::{
        Foundation::{FreeLibrary, HWND, LPARAM, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::*,
        },
        System::LibraryLoader::{
            GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
        },
        UI::{
            Controls::{
                DRAWITEMSTRUCT,
                Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW},
            },
            Input::KeyboardAndMouse::{GetActiveWindow, GetFocus},
            WindowsAndMessaging::*,
        },
    },
    core::{s, w},
};

fn swap(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}

/// Load the system picker only in response to a tool color command.
pub fn choose(hwnd: HWND, current: u32) -> Option<u32> {
    let mut custom = [0xffffff; 16];
    let mut spec = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd,
        rgbResult: swap(current),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    // SAFETY: resolve only the System32 export with the documented signature.
    // The calling UI thread owns the parent window. Both stack buffers remain
    // valid until the modal call returns. No function pointer escapes.
    unsafe {
        let module = LoadLibraryExW(
            w!("comdlg32.dll"),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if module.is_null() {
            return None;
        }
        let result = GetProcAddress(module, s!("ChooseColorW")).and_then(|address| {
            let show = std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(*mut CHOOSECOLORW) -> i32,
            >(address);
            (show(&mut spec) != 0).then(|| swap(spec.rgbResult))
        });
        FreeLibrary(module);
        result
    }
}

pub fn copy_text(text: &str) -> Result<(), ()> {
    clipboard::publish_text(text).map_err(|_| ())
}

fn pixel(image: ImageView<'_>, x: u32, y: u32) -> Option<u32> {
    let layout = image.layout();
    if x >= layout.width() || y >= layout.height() {
        return None;
    }
    let at = y as usize * layout.stride() + x as usize * 4;
    let p = &image.bytes()[at..at + 4];
    // Stored components are straight, never the displayed checker composite.
    // Refuse to expose hidden RGB in fully transparent pixels.
    if image.has_alpha() && p[3] == 0 {
        return None;
    }
    Some(u32::from_be_bytes([0, p[2], p[1], p[0]]))
}

fn labels(rgb: u32) -> [String; 3] {
    let [_, r, g, b] = rgb.to_be_bytes();
    let [red, green, blue] = [r, g, b].map(f64::from);
    let maximum = red.max(green).max(blue);
    let delta = maximum - red.min(green).min(blue);
    let sector = if delta == 0. {
        0.
    } else if maximum == red {
        (green - blue) / delta
    } else if maximum == green {
        (blue - red) / delta + 2.
    } else {
        (red - green) / delta + 4.
    };
    let h = ((sector * 60.).round() as i32).rem_euclid(360);
    let s = if maximum == 0. {
        0.
    } else {
        100. * delta / maximum
    };
    let v = 100. * maximum / 255.;
    [
        format!("#{rgb:06X}"),
        format!("RGB({r}, {g}, {b})"),
        format!("HSV({h}°, {s:.0}%, {v:.0}%)"),
    ]
}

type Lens = [[u32; 9]; 9];
thread_local! {
    static GRID: Cell<Lens> = const { Cell::new([[0; 9]; 9]) };
    static COLORS: Cell<Option<theme::Palette>> = const { Cell::new(None) };
}

fn palette() -> theme::Palette {
    let settings = config::load().unwrap_or_default();
    theme::palette(settings.theme, settings.accent)
}

fn lens(image: ImageView<'_>, (x, y): (u32, u32)) -> Lens {
    std::array::from_fn(|j| {
        std::array::from_fn(|i| {
            let at = |n: u32, d: usize| n.checked_add_signed(d as i32 - 4);
            let sample = at(x, i).zip(at(y, j)).and_then(|(u, v)| pixel(image, u, v));
            swap(sample.unwrap_or(if (i ^ j) & 1 == 0 { 0xbdbdbd } else { 0xebebeb }))
        })
    })
}

unsafe extern "system" fn dialog(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    let Some(mut colors) = COLORS.get() else {
        return 0;
    };
    // SAFETY: same-thread modal dialog. WM_DRAWITEM borrows the child control's
    // draw structure and DC for this callback. Only stock brushes are used.
    // DWM copies the BOOL synchronously. No child handles escape this call.
    unsafe {
        match msg {
            WM_INITDIALOG | WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_SETTINGCHANGE => {
                if msg != WM_INITDIALOG {
                    colors = palette();
                    COLORS.set(Some(colors));
                }
                let dark = i32::from(colors.dark);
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
                if msg == WM_INITDIALOG && GetWindow(hwnd, GW_OWNER).is_null() {
                    // The selection thread has already closed the overlay.
                    // Without an owner Windows can leave keyboard input with
                    // the sampled application. Request activation once and
                    // let the dialog manager focus the first tab stop below.
                    ShowWindow(hwnd, SW_SHOWNORMAL);
                    SetForegroundWindow(hwnd);
                }
                1
            }
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC => {
                let dc = wp as HDC;
                SetTextColor(dc, colors.text);
                SetBkColor(dc, colors.background);
                SetDCBrushColor(dc, colors.background);
                GetStockObject(DC_BRUSH) as isize
            }
            WM_DRAWITEM if matches!(wp, 700..=703) && lp != 0 => {
                notice::draw_button(&*(lp as *const DRAWITEMSTRUCT), colors);
                1
            }
            WM_COMMAND if wp >> 16 == 0 => {
                // Reserve IDOK for implicit Enter. Windows can supply a
                // non-null lParam for that command on owner-drawn buttons.
                // Direct activation of Use color (700) never requests a copy.
                let id = if wp == IDOK as usize {
                    let focus = GetFocus();
                    let id = GetDlgCtrlID(focus);
                    if !(700..=703).contains(&id) || GetDlgItem(hwnd, id) != focus {
                        return 1;
                    }
                    id
                } else {
                    wp as i32
                };
                if matches!(id, IDCANCEL | 700..=703) {
                    EndDialog(hwnd, id as isize);
                }
                1
            }
            WM_CLOSE => {
                EndDialog(hwnd, 2);
                1
            }
            WM_DRAWITEM if wp == 704 && lp != 0 => {
                let item = &*(lp as *const DRAWITEMSTRUCT);
                let dc = item.hDC;
                let r = item.rcItem;
                let x = |n| r.left + (r.right - r.left) * n / 9;
                let y = |n| r.top + (r.bottom - r.top) * n / 9;
                let grid = GRID.get();
                let old = GetDCBrushColor(dc);
                for j in 0..9 {
                    for i in 0..9 {
                        let mut rect = RECT {
                            left: x(i),
                            top: y(j),
                            right: x(i + 1),
                            bottom: y(j + 1),
                        };
                        SetDCBrushColor(dc, grid[j as usize][i as usize]);
                        FillRect(dc, &rect, GetStockObject(DC_BRUSH));
                        if i == 4 && j == 4 {
                            FrameRect(dc, &rect, GetStockObject(BLACK_BRUSH));
                            InflateRect(&mut rect, -1, -1);
                            FrameRect(dc, &rect, GetStockObject(WHITE_BRUSH));
                        }
                    }
                }
                SetDCBrushColor(dc, old);
                1
            }
            _ => 0,
        }
    }
}

fn prompt(labels: &[String; 3]) -> isize {
    // DLGTEMPLATE with DWORD-aligned DLGITEMTEMPLATE records. Dialog units
    // follow the font. Only localized strings and numeric labels are used.
    let style =
        WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_CENTER | DS_SETFONT | DS_MODALFRAME) as u32;
    let mut words = vec![
        style as u16,
        (style >> 16) as u16,
        0,
        0,
        8,
        0,
        0,
        280,
        119,
        0,
        0,
    ];
    words.extend(tr(("Kirizen · Color", "Kirizen · Цвет")).encode_utf16());
    words.extend([0, 10]);
    words.extend("Segoe UI".encode_utf16().chain([0]));
    let mut add = |id: u16, kind: u16, extra: u32, rect: [u16; 4], text: &str| {
        if !words.len().is_multiple_of(2) {
            words.push(0)
        }
        let style = WS_VISIBLE | WS_CHILD | extra;
        words.extend([style as u16, (style >> 16) as u16, 0, 0]);
        words.extend(rect);
        words.extend([id, 0xffff, kind]);
        words.extend(text.encode_utf16().chain([0, 0]));
    };
    add(704, 0x82, 13 /* SS_OWNERDRAW */, [10, 10, 86, 76], "");
    // Keep initial focus away from any clipboard action.
    add(
        700,
        0x80,
        WS_TABSTOP | BS_OWNERDRAW as u32,
        [187, 91, 85, 20],
        tr(("Use color", "Взять цвет")),
    );
    for (i, label) in labels.iter().enumerate() {
        let y = 10 + 26 * i as u16;
        add(710 + i as u16, 0x82, 0, [105, y + 4, 107, 17], label);
        add(
            701 + i as u16,
            0x80,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            [212, y, 60, 20],
            tr(("Copy", "Копировать")),
        );
    }
    if !words.len().is_multiple_of(2) {
        words.push(0)
    }
    let data: Vec<u32> = words
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| u32::from(a) | (u32::from(b) << 16))
        .collect();
    // SAFETY: the aligned template contains exactly eight terminated records
    // and is live until the thread-local modal call finishes.
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(std::ptr::null()),
            data.as_ptr().cast(),
            GetActiveWindow(),
            Some(dialog),
            0,
        )
    }
}

pub struct Sample {
    rgb: u32,
    grid: Lens,
}

/// The picker owns only 81 source samples while waiting for the user.
pub fn sample(image: ImageView<'_>, point: (u32, u32)) -> Result<Sample, ()> {
    Ok(Sample {
        rgb: pixel(image, point.0, point.1).ok_or(())?,
        grid: lens(image, point),
    })
}

pub fn inspect(Sample { rgb, grid }: Sample) -> Result<Option<u32>, ()> {
    let labels = labels(rgb);
    let previous = COLORS.replace(Some(palette()));
    GRID.set(grid);
    let action = prompt(&labels);
    GRID.set([[0; 9]; 9]);
    COLORS.set(previous);
    match action {
        700 => {}
        2 => return Ok(None),
        701..=703 => {
            if copy_text(&labels[action as usize - 701]).is_err() {
                error(tr((
                    "Check the clipboard. The copy may be incomplete.",
                    "Проверьте буфер обмена. Копирование могло не завершиться.",
                )));
            }
        }
        _ => return Err(()),
    }
    Ok(Some(rgb))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kirizen::image::Layout;
    #[test]
    fn original_rgb_at_edges_and_padded_rows() {
        let layout = Layout::new(1, 2, 6).unwrap();
        let bytes = [30, 20, 10, 0, 0, 0, 60, 50, 40, 1, 0, 0];
        let view = ImageView::new(layout, &bytes).unwrap();
        assert_eq!(pixel(view, 0, 0), Some(0x0a141e));
        assert_eq!(pixel(view, 1, 1), None);
        let alpha = ImageView::bgra(layout, &bytes).unwrap();
        assert_eq!(pixel(alpha, 0, 0), None);
        assert_eq!(pixel(alpha, 0, 1), Some(0x28323c));
        assert_eq!(lens(alpha, (0, 1))[4][4], 0x3c3228);
    }
    #[test]
    fn hsv_endpoints_and_wrap() {
        assert_eq!(
            labels(0x00ff00),
            ["#00FF00", "RGB(0, 255, 0)", "HSV(120°, 100%, 100%)"]
        );
        assert_eq!(labels(0xff00ff)[2], "HSV(300°, 100%, 100%)");
        assert_eq!(labels(0)[2], "HSV(0°, 0%, 0%)");
        assert_eq!(labels(0x808080)[2], "HSV(0°, 0%, 50%)");
    }
}
