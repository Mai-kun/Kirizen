//! One explicit history window. Only one small sampled preview survives
//! between actions. Reload the selected entry by identity before output.
use crate::history;
use kirizen::{
    config::{self, Action, Settings},
    image::{ImageView, OwnedImage},
    locale::{error, tr},
    smooth::round,
    theme::{self, Palette},
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_SELECTED},
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem},
            Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus, VK_ESCAPE, VK_RETURN},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const LIST: i32 = 601;
const EDIT: i32 = 602;
const COPY: i32 = 603;
const SAVE: i32 = 604;
const DELETE: i32 = 605;
const CLEAR: i32 = 606;
const RELOAD: i32 = 607;
const STATUS: i32 = 608;
const MODE: i32 = 610;
const GUIDE: i32 = 611;
const LIMITS: i32 = 612;
const LOCATION: i32 = 613;
// Win32 STATIC styles. The bindings group them under SystemServices.
const SS_CENTER: u32 = 1;
const SS_NOPREFIX: u32 = 0x80;
const SS_PATHELLIPSIS: u32 = 0x8000;
const REQUEST: u32 = WM_APP + 100;
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn failure() -> &'static str {
    tr((
        "Cannot access local history. Check permissions and refresh.",
        "История недоступна. Проверьте права доступа и обновите список.",
    ))
}

struct Thumbnail {
    width: i32,
    height: i32,
    pixels: Vec<u8>,
}

impl Thumbnail {
    fn new(image: ImageView<'_>) -> Option<Self> {
        let l = image.layout();
        let (w, h) = (l.width() as usize, l.height() as usize);
        let scale = (512. / w as f64).min(360. / h as f64).min(1.);
        let tw = ((w as f64 * scale).round() as usize).clamp(1, 512);
        let th = ((h as f64 * scale).round() as usize).clamp(1, 360);
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(tw * th * 4).ok()?;
        for y in 0..th {
            let row = (y * h / th) * l.stride();
            for x in 0..tw {
                let i = row + (x * w / tw) * 4;
                let p = &image.bytes()[i..i + 4];
                let a = if image.has_alpha() {
                    u32::from(p[3])
                } else {
                    255
                };
                for &v in &p[..3] {
                    pixels.push(((u32::from(v) * a + 255 * (255 - a) + 127) / 255) as u8);
                }
                pixels.push(0);
            }
        }
        Some(Self {
            width: tw as i32,
            height: th as i32,
            pixels,
        })
    }

    fn paint(&self, dc: HDC, area: RECT) {
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        let scale = (w as f64 / self.width as f64).min(h as f64 / self.height as f64);
        let (x, y) = (
            (scale * self.width as f64).round() as i32,
            (scale * self.height as f64).round() as i32,
        );
        let header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: self.width,
                biHeight: -self.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: private top-down packed BGRX thumbnail. GDI consumes the
        // initialized bytes synchronously during this paint cycle.
        unsafe {
            StretchDIBits(
                dc,
                area.left + (w - x) / 2,
                area.top + (h - y) / 2,
                x.max(1),
                y.max(1),
                0,
                0,
                self.width,
                self.height,
                self.pixels.as_ptr().cast(),
                &header,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}

thread_local! {
    static PREVIEW:RefCell<Option<Thumbnail>>=const{RefCell::new(None)};
    static COLORS:Cell<Option<(Palette,i32)>>=const{Cell::new(None)};
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: these callbacks receive only synchronous OS-owned drawing
    // structures. No image pointer or native drawing handle escapes WM_PAINT.
    unsafe {
        let Some((colors, dpi)) = COLORS.get() else {
            return DefWindowProcW(hwnd, msg, wp, lp);
        };
        let brush = GetStockObject(DC_BRUSH);
        let px = |n: i32| (n * dpi + 48) / 96;
        let frame = RECT {
            left: px(18),
            top: px(52),
            right: px(350),
            bottom: px(300),
        };
        match msg {
            WM_CLOSE => {
                PostMessageW(hwnd, REQUEST, 0, 0);
            }
            WM_COMMAND => {
                if (wp & 0xffff) as i32 == LIST
                    && matches!((wp >> 16) as u32, LBN_SETFOCUS | LBN_KILLFOCUS)
                {
                    InvalidateRect(hwnd, &frame, 0);
                } else {
                    PostMessageW(hwnd, REQUEST, wp, 0);
                }
            }
            WM_ERASEBKGND => return 1,
            WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
                let dc = wp as HDC;
                let id = GetDlgCtrlID(lp as HWND);
                let bg = if msg == WM_CTLCOLORLISTBOX || id == GUIDE {
                    colors.surface
                } else {
                    colors.background
                };
                SetTextColor(
                    dc,
                    if matches!(id, LOCATION | LIMITS) {
                        colors.muted
                    } else {
                        colors.text
                    },
                );
                SetBkColor(dc, bg);
                SetDCBrushColor(dc, bg);
                return brush as LRESULT;
            }
            WM_DRAWITEM if lp != 0 => {
                let item = &*(lp as *const DRAWITEMSTRUCT);
                let dc = item.hDC;
                let saved = SaveDC(dc);
                if saved == 0 {
                    return 0;
                }
                let r = item.rcItem;
                let down = item.itemState & ODS_SELECTED != 0;
                let disabled = item.itemState & ODS_DISABLED != 0;
                let focus = item.hwndItem == GetFocus();
                SetDCBrushColor(dc, colors.background);
                FillRect(dc, &r, brush);
                let border = if focus || down {
                    colors.text
                } else if item.CtlID == EDIT as u32 {
                    colors.accent
                } else {
                    colors.muted
                };
                let fill = if down || disabled {
                    colors.background
                } else {
                    colors.surface
                };
                let stroke = if focus {
                    px(3)
                } else if disabled {
                    0
                } else {
                    px(1)
                };
                round(dc, r, px(10), fill, border, stroke);
                SetTextColor(dc, if disabled { colors.muted } else { colors.text });
                SetBkMode(dc, TRANSPARENT as i32);
                let mut label = [0; 64];
                let n = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), 64);
                let mut rect = r;
                DrawTextW(
                    dc,
                    label.as_ptr(),
                    n,
                    &mut rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                RestoreDC(dc, saved);
                return 1;
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                if !dc.is_null() {
                    SetDCBrushColor(dc, colors.background);
                    FillRect(dc, &ps.rcPaint, brush);
                    if RectVisible(dc, &frame) != 0 {
                        let focus = GetFocus() == GetDlgItem(hwnd, LIST);
                        round(
                            dc,
                            frame,
                            px(12),
                            colors.surface,
                            colors.text,
                            if focus { px(2) } else { 0 },
                        );
                    }
                    let mut area = RECT {
                        left: px(368),
                        top: px(52),
                        right: px(826),
                        bottom: px(300),
                    };
                    if RectVisible(dc, &area) != 0 {
                        round(dc, area, px(12), colors.surface, colors.surface, 0);
                        InflateRect(&mut area, -px(10), -px(10));
                        PREVIEW.with_borrow(|p| {
                            if let Some(t) = p {
                                t.paint(dc, area)
                            }
                        });
                    }
                }
                EndPaint(hwnd, &ps);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    }
}

struct Window {
    hwnd: HWND,
    font: HFONT,
}
impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the owner thread first destroys the whole control tree,
        // ending all WM_SETFONT borrows. No WM_QUIT should reach the editor.
        unsafe {
            DestroyWindow(self.hwnd);
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
        PREVIEW.set(None);
        COLORS.set(None);
    }
}

impl Window {
    fn storage(&self, settings: &Settings) -> Result<(), &'static str> {
        let path = config::path()
            .map_err(|_| failure())?
            .with_file_name("Kirizen-History-v1");
        let (mode, limits, guide) = if settings.history {
            (
                tr(("History is on", "История включена")),
                format!(
                    "{} {}   ·   {}",
                    tr(("Limit", "Лимит")),
                    settings.history_limit,
                    tr((
                        "30 days   ·   512 MiB   ·   Cleanup runs when you browse or add screenshots.",
                        "30 дней   ·   512 МиБ   ·   Очистка при просмотре истории или добавлении снимков.",
                    ))
                ),
                tr((
                    "Take a screenshot, then choose Refresh.\r\nManage history in Settings > History and files.",
                    "Сделайте снимок и нажмите «Обновить».\r\nПараметры истории доступны в разделе\r\n«Настройки > История и файлы».",
                )),
            )
        } else {
            (
                tr(("History is off", "История выключена")),
                tr((
                    "New screenshots are not added. Past images remain available.   ·   Settings > History and files",
                    "Новые снимки не добавляются. Прежние снимки доступны.   ·   Настройки > История и файлы",
                )).to_owned(),
                tr((
                    "Open Settings > History and files.\r\nTurn on screenshot history and choose Apply.",
                    "Откройте «Настройки > История и файлы».\r\nВключите историю снимков и нажмите «Применить».",
                )),
            )
        };
        // SAFETY: STATIC controls copy their labels synchronously. Resolving
        // the settings path for display does not create the history folder.
        unsafe {
            SetDlgItemTextW(self.hwnd, MODE, wide(mode).as_ptr());
            SetDlgItemTextW(self.hwnd, LIMITS, wide(&limits).as_ptr());
            SetDlgItemTextW(self.hwnd, GUIDE, wide(guide).as_ptr());
            SetDlgItemTextW(self.hwnd, LOCATION, wide(&path.to_string_lossy()).as_ptr());
        }
        Ok(())
    }

    fn status(&self, s: &str) {
        // SAFETY: STATIC copies the text before the temporary expires.
        unsafe {
            SetDlgItemTextW(self.hwnd, STATUS, wide(s).as_ptr());
        }
    }

    fn run(&self, settings: &Settings) -> Result<Option<OwnedImage>, &'static str> {
        let h = self.hwnd;
        // SAFETY: modal UI thread owns all children. All operations use
        // scalar IDs or synchronous copies. No borrowed data crosses a pump.
        unsafe {
            let list = GetDlgItem(h, LIST);
            let selected = || SendMessageW(list, LB_GETCURSEL, 0, 0) as usize;
            let mut rows = Vec::new();
            let mut request = RELOAD;
            let mut msg = MSG::default();
            loop {
                if request == RELOAD {
                    let at = selected();
                    rows = history::list().map_err(|_| failure())?;
                    self.storage(&config::load().map_err(|_| failure())?)?;
                    SendMessageW(list, LB_RESETCONTENT, 0, 0);
                    for row in &rows {
                        if SendMessageW(list, LB_ADDSTRING, 0, wide(&row.label).as_ptr() as LPARAM)
                            < 0
                        {
                            return Err(failure());
                        }
                    }
                    if !rows.is_empty() {
                        let ix = if at < rows.len() { at } else { 0 };
                        SendMessageW(list, LB_SETCURSEL, ix, 0);
                    }
                    request = LIST;
                }
                if request == LIST {
                    PREVIEW.set(None);
                    let entry = rows.get(selected());
                    let thumb = entry
                        .and_then(|e| history::load(e).ok())
                        .and_then(|i| Thumbnail::new(i.view()));
                    let valid = thumb.is_some();
                    PREVIEW.set(thumb);
                    for id in EDIT..=SAVE {
                        EnableWindow(GetDlgItem(h, id), i32::from(valid));
                    }
                    EnableWindow(GetDlgItem(h, DELETE), i32::from(entry.is_some()));
                    EnableWindow(GetDlgItem(h, CLEAR), i32::from(!rows.is_empty()));
                    ShowWindow(
                        GetDlgItem(h, GUIDE),
                        if rows.is_empty() { SW_SHOWNA } else { SW_HIDE },
                    );
                    self.status(if valid {
                        tr((
                            "Preview on white   ·   Enter to edit",
                            "Просмотр на белом фоне   ·   Enter для правки",
                        ))
                    } else if rows.is_empty() {
                        tr(("History is empty", "История пуста"))
                    } else {
                        tr(("Missing or damaged image", "Снимок удалён или повреждён"))
                    });
                    InvalidateRect(h, null(), 0);
                } else if matches!(request, DELETE | CLEAR) {
                    let question = if request == CLEAR {
                        tr((
                            "Delete all local history, including newer captures? This cannot be undone. Copies may remain elsewhere.",
                            "Очистить всю историю, включая новые снимки? Отменить удаление нельзя. Другие копии могут остаться.",
                        ))
                    } else {
                        tr((
                            "Delete this image from local history? Copies may remain elsewhere.",
                            "Удалить снимок из истории? Другие копии могут остаться.",
                        ))
                    };
                    if kirizen::notice::show(question, MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING)
                        == IDYES
                    {
                        let result = if request == CLEAR {
                            history::clear()
                        } else {
                            rows.get(selected()).ok_or(()).and_then(history::delete)
                        };
                        if result.is_err() {
                            error(failure())
                        }
                        SetFocus(list);
                        request = RELOAD;
                        continue;
                    }
                } else if matches!(request, EDIT | COPY | SAVE)
                    && let Some(entry) = rows.get(selected())
                {
                    let Ok(image) = history::load(entry) else {
                        error(failure());
                        request = RELOAD;
                        continue;
                    };
                    if request == EDIT {
                        return Ok(Some(image));
                    }
                    let action = if request == COPY {
                        Action::Copy
                    } else {
                        Action::Save
                    };
                    let (copied, saved) =
                        crate::session::edited_output(image.view(), action, settings);
                    if saved {
                        self.status(tr(("PNG saved", "PNG сохранён")))
                    } else if copied {
                        self.status(tr(("Copied", "Скопировано")))
                    } else {
                        self.status(tr(("No output confirmed", "Вывод не подтверждён")))
                    }
                }
                request = loop {
                    match GetMessageW(&mut msg, null_mut(), 0, 0) {
                        -1 => return Err(failure()),
                        0 => return Ok(None),
                        _ => {}
                    }
                    if msg.message == REQUEST && msg.hwnd == h {
                        let id = (msg.wParam & 0xffff) as i32;
                        match id {
                            0 | IDCANCEL => return Ok(None),
                            LIST if msg.wParam >> 16 == LBN_DBLCLK as usize => break EDIT,
                            LIST if msg.wParam >> 16 == LBN_SELCHANGE as usize => break LIST,
                            EDIT..=RELOAD if msg.wParam >> 16 == 0 => break id,
                            _ => continue,
                        }
                    }
                    if msg.message == WM_KEYDOWN {
                        match msg.wParam as u16 {
                            VK_ESCAPE => return Ok(None),
                            VK_RETURN if msg.hwnd == list => break EDIT,
                            _ => {}
                        }
                    }
                    if IsDialogMessageW(h, &msg) == 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
    }
}

pub fn show(settings: &Settings) -> Result<Option<OwnedImage>, &'static str> {
    // SAFETY: the window, font and callback state live on this thread. The
    // private Window guard tears down children before returning to the editor.
    unsafe {
        let dpi = GetDpiForSystem().clamp(96, 960);
        let px = |v: i32| (v * dpi as i32 + 48) / 96;
        let cls = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: w!("KirizenHistory"),
            ..Default::default()
        };
        if RegisterClassW(&cls) == 0 {
            return Err(failure());
        }
        COLORS.set(Some((
            theme::palette(settings.theme, settings.accent),
            dpi as i32,
        )));
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: px(844),
            bottom: px(454),
        };
        AdjustWindowRectExForDpi(&mut rect, STYLE, 0, 0, dpi);
        let h = CreateWindowExW(
            0,
            cls.lpszClassName,
            wide(tr(("Kirizen · Local history", "Kirizen · История снимков"))).as_ptr(),
            STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            null_mut(),
            null_mut(),
            cls.hInstance,
            null(),
        );
        if h.is_null() {
            return Err(failure());
        }
        let font = CreateFontW(
            -px(15),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            0,
            0,
            CLEARTYPE_QUALITY.into(),
            0,
            w!("Segoe UI"),
        );
        let window = Window { hwnd: h, font };
        if font.is_null() {
            return Err(failure());
        }
        let child = |id: i32, class, label: &str, style, [x, y, w, height]: [i32; 4]| {
            let control = CreateWindowExW(
                0,
                class,
                wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                px(x),
                px(y),
                px(w),
                px(height),
                h,
                id as HMENU,
                cls.hInstance,
                null(),
            );
            if control.is_null() {
                return Err(failure());
            }
            SendMessageW(control, WM_SETFONT, font as WPARAM, 0);
            Ok(control)
        };
        let title = tr(("Local history", "История снимков"));
        child(609, w!("STATIC"), title, 0, [18, 18, 154, 24])?;
        child(MODE, w!("STATIC"), "", 0, [180, 18, 170, 24])?;
        child(STATUS, w!("STATIC"), "", 0, [368, 18, 458, 24])?;
        child(GUIDE, w!("STATIC"), "", SS_CENTER, [382, 154, 430, 74])?;
        child(LIMITS, w!("STATIC"), "", 0, [18, 370, 808, 23])?;
        child(
            614,
            w!("STATIC"),
            tr((
                "When enabled, history keeps original screenshots even after redaction or a canceled save.",
                "Если история включена, оригиналы снимков остаются даже после скрытия данных или отмены сохранения.",
            )),
            0,
            [18, 394, 808, 23],
        )?;
        child(
            LOCATION,
            w!("STATIC"),
            "",
            SS_PATHELLIPSIS | SS_NOPREFIX,
            [18, 418, 808, 23],
        )?;
        let list = child(
            LIST,
            w!("LISTBOX"),
            title,
            WS_TABSTOP | WS_VSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            [24, 58, 320, 236],
        )?;
        for (id, label, x, width) in [
            (RELOAD, ("Refresh", "Обновить"), 18, 102),
            (DELETE, ("Delete", "Удалить"), 127, 94),
            (CLEAR, ("Clear all", "Очистить"), 228, 122),
            (EDIT, ("Edit", "Изменить"), 368, 141),
            (COPY, ("Copy", "Копировать"), 518, 141),
            (SAVE, ("Save PNG", "Сохранить PNG"), 668, 158),
        ] {
            child(
                id,
                w!("BUTTON"),
                tr(label),
                WS_TABSTOP | BS_OWNERDRAW as u32,
                [x, 316, width, 38],
            )?;
        }
        ShowWindow(h, SW_NORMAL);
        SetForegroundWindow(h);
        SetFocus(list);
        window.run(settings)
    }
}
