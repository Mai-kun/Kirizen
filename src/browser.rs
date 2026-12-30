//! One explicit history window. Keep a sampled preview and only visible
//! row thumbnails in memory. Reload the selected entry by identity before output.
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
            Controls::{
                DRAWITEMSTRUCT, EM_SETLIMITTEXT, EM_SETSEL, MEASUREITEMSTRUCT, ODS_DISABLED,
                ODS_SELECTED,
            },
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow},
            Input::KeyboardAndMouse::{
                EnableWindow, GetFocus, GetKeyState, SetFocus, VK_CONTROL, VK_ESCAPE, VK_RETURN,
            },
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
const TITLE: i32 = 609;
const MODE: i32 = 610;
const GUIDE: i32 = 611;
const LIMITS: i32 = 612;
const LOCATION: i32 = 613;
const WARNING: i32 = 614;
const FILTER: i32 = 615;
const SEARCH: i32 = 616;
const HINT: i32 = 617;
const QUERY_UNITS: usize = 64;
// Win32 STATIC styles. The bindings group them under SystemServices.
const SS_CENTER: u32 = 1;
const SS_NOPREFIX: u32 = 0x80;
const SS_PATHELLIPSIS: u32 = 0x8000;
const REQUEST: u32 = WM_APP + 100;
const RESCALE: u32 = WM_APP + 101;
const RETHEME: u32 = WM_APP + 102;
const LOAD_ROW: usize = 1;
const STYLE: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;

struct Layout {
    dpi: i32,
    dx: i32,
    dy: i32,
}

impl Layout {
    fn new(hwnd: HWND, dpi: i32) -> Self {
        let mut size = RECT::default();
        // SAFETY: this window is on the calling thread, size is writable.
        unsafe { GetClientRect(hwnd, &mut size) };
        let mut layout = Self { dpi, dx: 0, dy: 0 };
        layout.dx = size.right - layout.px(844);
        layout.dy = size.bottom - layout.px(454);
        layout
    }

    fn px(&self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }

    fn bounds(&self, id: i32) -> RECT {
        let [x, y, w, h] = match id {
            TITLE => [18, 18, 154, 24],
            MODE => [180, 18, 170, 24],
            STATUS => [368, 18, 458, 24],
            GUIDE => [382, 150, 430, 84],
            LIMITS => [18, 370, 808, 23],
            WARNING => [18, 394, 808, 23],
            LOCATION => [18, 418, 808, 23],
            SEARCH => [18, 55, 154, 23],
            HINT => [382, 242, 430, 50],
            FILTER => [174, 52, 176, 26],
            LIST => [24, 94, 320, 200],
            RELOAD => [18, 316, 102, 38],
            DELETE => [127, 316, 94, 38],
            CLEAR => [228, 316, 122, 38],
            EDIT => [368, 316, 141, 38],
            COPY => [518, 316, 141, 38],
            SAVE => [668, 316, 158, 38],
            _ => [368, 52, 458, 248], // preview surface
        };
        let (mut left, mut right) = (self.px(x), self.px(x + w));
        let (mut top, mut bottom) = (self.px(y), self.px(y + h));
        match id {
            EDIT => right += self.dx / 3,
            COPY => {
                left += self.dx / 3;
                right += self.dx * 2 / 3;
            }
            SAVE => {
                left += self.dx * 2 / 3;
                right += self.dx;
            }
            0 | GUIDE | HINT | STATUS | LIMITS | WARNING | LOCATION => right += self.dx,
            _ => {}
        }
        match id {
            0 | LIST => bottom += self.dy,
            GUIDE => {
                top += self.dy / 2;
                bottom += self.dy / 2;
            }
            EDIT..=RELOAD | HINT | LIMITS | WARNING | LOCATION => {
                top += self.dy;
                bottom += self.dy;
            }
            _ => {}
        }
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    fn place(&self, hwnd: HWND) {
        // SAFETY: all controls are children owned by this UI thread. During
        // initial WM_SIZE construction some or all of them may not exist yet.
        unsafe {
            for id in LIST..=HINT {
                let child = GetDlgItem(hwnd, id);
                if !child.is_null() {
                    let r = self.bounds(id);
                    MoveWindow(child, r.left, r.top, r.right - r.left, r.bottom - r.top, 1);
                }
            }
            InvalidateRect(hwnd, null(), 0);
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

// Filter only the displayed UTC timestamp and dimensions. No image content
// is indexed and the query is never persisted.
fn normalized(label: &str) -> String {
    label
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .map(|ch| match ch {
            '×' | 'х' | 'Х' => 'x',
            _ => ch.to_ascii_lowercase(),
        })
        .collect()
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
    fn new(image: ImageView<'_>, max_width: usize, max_height: usize) -> Option<Self> {
        let l = image.layout();
        let (w, h) = (l.width() as usize, l.height() as usize);
        let scale = (max_width as f64 / w as f64)
            .min(max_height as f64 / h as f64)
            .min(1.);
        let tw = ((w as f64 * scale).round() as usize).clamp(1, max_width);
        let th = ((h as f64 * scale).round() as usize).clamp(1, max_height);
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

enum Sample {
    Pending,
    Unavailable,
    Ready(Thumbnail),
}

struct Row {
    stamp: Vec<u16>,
    dimensions: Vec<u16>,
    sample: Sample,
}

impl Row {
    fn new(entry: &history::Entry) -> Self {
        let label = &entry.label;
        let (stamp, dimensions) = label.split_once("    ").unwrap_or((label, ""));
        Self {
            stamp: wide(&stamp.replace("   ", "  ")),
            dimensions: wide(dimensions),
            sample: Sample::Pending,
        }
    }

    fn sample(&mut self, image: Option<&OwnedImage>) {
        self.sample = match image.and_then(|i| Thumbnail::new(i.view(), 120, 80)) {
            Some(thumb) => Sample::Ready(thumb),
            None => Sample::Unavailable,
        };
    }
}

thread_local! {
    static PREVIEW:RefCell<Option<Thumbnail>>=const{RefCell::new(None)};
    static COLORS:Cell<Option<(Palette,i32)>>=const{Cell::new(None)};
    static DISPLAY:RefCell<Vec<Row>>=const{RefCell::new(Vec::new())};
}

// Decode at most one visible row per low-priority tick, never during paint.
// The list is unsorted and rebuilt together with DISPLAY after a filter or
// refresh. Timer messages carry no indices across those changes.
fn next_row(hwnd: HWND, list: HWND, entries: &[history::Entry]) {
    // SAFETY: private list and timer on this UI thread. All messages are
    // synchronous and return scalar positions. No file I/O under a UI borrow.
    unsafe {
        let mut r = RECT::default();
        GetClientRect(list, &mut r);
        let height = SendMessageW(list, LB_GETITEMHEIGHT, 0, 0).max(1) as i32;
        let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0).max(0) as usize;
        let visible = if IsIconic(hwnd) != 0 {
            0
        } else {
            (r.bottom + height - 1) / height
        };
        let range = top..top + visible as usize;
        let next = DISPLAY.with_borrow_mut(|rows| {
            let mut next = None;
            for (ix, row) in rows.iter_mut().enumerate() {
                if !range.contains(&ix) {
                    row.sample = Sample::Pending;
                } else if next.is_none() && matches!(row.sample, Sample::Pending) {
                    next = Some(ix);
                }
            }
            next
        });
        if let Some(ix) = next.filter(|&ix| ix < entries.len()) {
            let image = history::load(&entries[ix]).ok();
            DISPLAY.with_borrow_mut(|rows| rows[ix].sample(image.as_ref()));
            r.top = (ix - top) as i32 * height;
            r.bottom = r.top + height;
            InvalidateRect(list, &r, 0);
        } else {
            KillTimer(hwnd, LOAD_ROW);
        }
    }
}

fn draw_row(item: &DRAWITEMSTRUCT, colors: Palette, dpi: i32) {
    let dc = item.hDC;
    let px = |n: i32| (n * dpi + 48) / 96;
    let selected = item.itemState & ODS_SELECTED != 0;
    // SAFETY: caller saved this synchronous WM_DRAWITEM DC. All text here
    // is NUL-terminated, borrowed on this thread only for the draw call.
    unsafe {
        let r = item.rcItem;
        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(dc, colors.surface);
        FillRect(dc, &r, brush);
        let mut card = r;
        InflateRect(&mut card, -px(1), -px(2));
        if selected {
            round(dc, card, px(8), colors.accent, colors.text, px(1));
        }
        let well = RECT {
            left: r.left + px(10),
            right: r.left + px(86),
            top: r.top + px(9),
            bottom: r.bottom - px(9),
        };
        round(dc, well, px(5), colors.background, colors.muted, 0);
        let mut picture = well;
        InflateRect(&mut picture, -px(3), -px(3));
        SetBkMode(dc, TRANSPARENT as i32);
        DISPLAY.with_borrow(|rows| {
            let Some(row) = rows.get(item.itemID as usize) else {
                return;
            };
            if let Sample::Ready(t) = &row.sample {
                t.paint(dc, picture);
            }
            let mut text = RECT {
                left: r.left + px(96),
                right: r.right - px(6),
                top: r.top + px(9),
                bottom: r.bottom - px(9),
            };
            let fg = if selected {
                theme::ink(colors.accent)
            } else {
                colors.text
            };
            SetTextColor(dc, fg);
            let style = DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
            DrawTextW(dc, row.stamp.as_ptr(), -1, &mut text, style);
            if !selected {
                SetTextColor(dc, colors.muted);
            }
            DrawTextW(
                dc,
                row.dimensions.as_ptr(),
                -1,
                &mut text,
                style | DT_BOTTOM,
            );
        });
    }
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
        match msg {
            WM_GETMINMAXINFO if lp != 0 => {
                let mut area = RECT {
                    right: px(844),
                    bottom: px(454),
                    ..Default::default()
                };
                AdjustWindowRectExForDpi(&mut area, STYLE, 0, 0, dpi as u32);
                (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: area.right - area.left,
                    y: area.bottom - area.top,
                };
            }
            WM_SIZE if wp as u32 != SIZE_MINIMIZED => {
                Layout::new(hwnd, dpi).place(hwnd);
                SetTimer(hwnd, LOAD_ROW, 40, None);
            }
            WM_SIZE => {
                KillTimer(hwnd, LOAD_ROW);
                DISPLAY.with_borrow_mut(|rows| {
                    for row in rows {
                        row.sample = Sample::Pending;
                    }
                });
            }
            WM_DPICHANGED if lp != 0 => {
                kirizen::identity::resize(hwnd, wp as u16 as u32);
                let bounds = *(lp as *const RECT);
                let dpi = (wp as u16).clamp(96, 960) as i32;
                COLORS.set(Some((colors, dpi)));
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
            WM_MEASUREITEM if lp != 0 && wp == LIST as usize => {
                (*(lp as *mut MEASUREITEMSTRUCT)).itemHeight = px(66).min(255) as u32;
                return 1;
            }
            WM_CLOSE => {
                PostMessageW(hwnd, REQUEST, 0, 0);
            }
            WM_THEMECHANGED | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
                PostMessageW(hwnd, RETHEME, 0, 0);
            }
            WM_COMMAND => {
                let id = (wp & 0xffff) as i32;
                let event = (wp >> 16) as u32;
                if (id == LIST && matches!(event, LBN_SETFOCUS | LBN_KILLFOCUS))
                    || (id == FILTER && matches!(event, EN_SETFOCUS | EN_KILLFOCUS))
                {
                    InvalidateRect(hwnd, null(), 0);
                } else {
                    PostMessageW(hwnd, REQUEST, wp, 0);
                }
            }
            WM_ERASEBKGND => return 1,
            WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
                let dc = wp as HDC;
                let id = GetDlgCtrlID(lp as HWND);
                let bg = if msg == WM_CTLCOLORLISTBOX || matches!(id, GUIDE | FILTER | HINT) {
                    colors.surface
                } else {
                    colors.background
                };
                SetTextColor(
                    dc,
                    if matches!(id, LOCATION | LIMITS | HINT) {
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
                if item.CtlID == LIST as u32 {
                    if item.itemID != u32::MAX {
                        draw_row(item, colors, dpi);
                        SetTimer(hwnd, LOAD_ROW, 40, None);
                    }
                    RestoreDC(dc, saved);
                    return 1;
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
                let primary = item.CtlID == EDIT as u32 && !disabled && !down;
                let fill = if primary {
                    colors.accent
                } else if down || disabled {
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
                SetTextColor(
                    dc,
                    if primary {
                        theme::ink(fill)
                    } else if disabled {
                        colors.muted
                    } else {
                        colors.text
                    },
                );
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
                    let layout = Layout::new(hwnd, dpi);
                    let mut frame = layout.bounds(LIST);
                    InflateRect(&mut frame, px(6), px(6));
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
                    if GetFocus() == GetDlgItem(hwnd, FILTER) {
                        let mut focus = layout.bounds(FILTER);
                        InflateRect(&mut focus, px(3), px(3));
                        round(dc, focus, px(5), colors.surface, colors.text, px(2));
                    }
                    let mut area = layout.bounds(0);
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
        DISPLAY.set(Vec::new());
        COLORS.set(None);
    }
}

impl Window {
    fn rescale(&mut self) -> Result<(), &'static str> {
        // SAFETY: all controls in this private window use the same borrowed
        // font. Synchronously replace it everywhere before dropping the old one.
        unsafe {
            let dpi = GetDpiForWindow(self.hwnd).clamp(96, 960) as i32;
            let layout = Layout::new(self.hwnd, dpi);
            let font = CreateFontW(
                -layout.px(15),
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
            if font.is_null() {
                return Err(failure());
            }
            if let Some((colors, _)) = COLORS.get() {
                COLORS.set(Some((colors, dpi)));
            }
            for id in LIST..=HINT {
                SendDlgItemMessageW(self.hwnd, id, WM_SETFONT, font as WPARAM, 1);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            self.font = font;
            SendDlgItemMessageW(
                self.hwnd,
                LIST,
                LB_SETITEMHEIGHT,
                0,
                layout.px(66).min(255) as LPARAM,
            );
            layout.place(self.hwnd);
        }
        Ok(())
    }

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
                    "Your screenshots will appear here.\r\nTake a screenshot, then choose Refresh.",
                    "Здесь появятся ваши снимки.\r\nСделайте снимок и нажмите «Обновить».",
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
                    "Want to keep screenshots on this device?\r\nOpen Settings > History and files.\r\nTurn on screenshot history and choose Apply.",
                    "Хотите хранить снимки на этом устройстве?\r\nОткройте «Настройки > История и файлы».\r\nВключите историю снимков и нажмите «Применить».",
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

    fn run(&mut self, settings: &Settings) -> Result<Option<OwnedImage>, &'static str> {
        let h = self.hwnd;
        // SAFETY: modal UI thread owns all children. All operations use
        // scalar IDs or synchronous copies. No borrowed data crosses a pump.
        unsafe {
            let list = GetDlgItem(h, LIST);
            let filter = GetDlgItem(h, FILTER);
            let selected = || SendMessageW(list, LB_GETCURSEL, 0, 0) as usize;
            let mut records = Vec::new();
            let mut rows: Vec<history::Entry> = Vec::new();
            let mut filtered = false;
            let mut request = RELOAD;
            let mut msg = MSG::default();
            loop {
                let mut retained_preview = false;
                if matches!(request, RELOAD | FILTER) {
                    let old = rows.get(selected()).cloned();
                    if request == RELOAD {
                        records = history::list().map_err(|_| failure())?;
                        self.storage(&config::load().map_err(|_| failure())?)?;
                    }
                    let mut query = [0u16; QUERY_UNITS + 1];
                    let n = GetWindowTextW(filter, query.as_mut_ptr(), query.len() as i32);
                    let needle = normalized(&String::from_utf16_lossy(&query[..n as usize]));
                    filtered = !needle.is_empty();
                    let next: Vec<_> = records
                        .iter()
                        .filter(|entry| !filtered || normalized(&entry.label).contains(&needle))
                        .cloned()
                        .collect();
                    let mut display: Vec<_> = next.iter().map(Row::new).collect();
                    if request == FILTER {
                        // Transfer only visible samples that survived the query.
                        // A Refresh discards them all, even if labels match.
                        for (entry, prior) in rows.iter().zip(DISPLAY.take()) {
                            if !matches!(prior.sample, Sample::Pending)
                                && let Some(ix) = next.iter().position(|row| row.same_record(entry))
                            {
                                display[ix].sample = prior.sample;
                            }
                        }
                    }
                    rows = next;
                    SendMessageW(list, LB_RESETCONTENT, 0, 0);
                    DISPLAY.set(display);
                    for row in &rows {
                        if SendMessageW(list, LB_ADDSTRING, 0, wide(&row.label).as_ptr() as LPARAM)
                            < 0
                        {
                            return Err(failure());
                        }
                    }
                    if !rows.is_empty() {
                        let previous = old
                            .as_ref()
                            .and_then(|e| rows.iter().position(|row| row.same_record(e)));
                        let ix = previous.unwrap_or(0);
                        if SendMessageW(list, LB_SETCURSEL, ix, 0) < 0 {
                            return Err(failure());
                        }
                        // Do not reopen and decode a large PNG on every key.
                        // Refresh and output still read the selected file again.
                        retained_preview = request == FILTER
                            && previous.is_some()
                            && PREVIEW.with_borrow(Option::is_some);
                    }
                    request = LIST;
                }
                if request == LIST {
                    let ix = selected();
                    let entry = rows.get(ix);
                    if !retained_preview {
                        PREVIEW.set(None);
                        if let Some(entry) = entry {
                            let image = history::load(entry).ok();
                            DISPLAY.with_borrow_mut(|rows| rows[ix].sample(image.as_ref()));
                            PREVIEW.set(image.and_then(|i| Thumbnail::new(i.view(), 512, 360)));
                        }
                    }
                    InvalidateRect(list, null(), 0);
                    let valid = PREVIEW.with_borrow(Option::is_some);
                    for id in EDIT..=SAVE {
                        EnableWindow(GetDlgItem(h, id), i32::from(valid));
                    }
                    EnableWindow(GetDlgItem(h, DELETE), i32::from(entry.is_some()));
                    EnableWindow(
                        GetDlgItem(h, CLEAR),
                        i32::from(!filtered && !rows.is_empty()),
                    );
                    ShowWindow(
                        GetDlgItem(h, GUIDE),
                        if records.is_empty() {
                            SW_SHOWNA
                        } else {
                            SW_HIDE
                        },
                    );
                    ShowWindow(
                        GetDlgItem(h, HINT),
                        if !records.is_empty() && rows.is_empty() {
                            SW_SHOWNA
                        } else {
                            SW_HIDE
                        },
                    );
                    self.status(if valid {
                        tr((
                            "Preview on white   ·   Enter to edit",
                            "Просмотр на белом фоне   ·   Enter для правки",
                        ))
                    } else if records.is_empty() {
                        tr(("History is empty", "История пуста"))
                    } else if rows.is_empty() {
                        tr((
                            "No matching date, time or size",
                            "Нет совпадений по дате, времени или размеру",
                        ))
                    } else {
                        tr(("Missing or damaged image", "Снимок удалён или повреждён"))
                    });
                    InvalidateRect(h, null(), 0);
                } else if request == DELETE || (request == CLEAR && !filtered) {
                    // The confirmation pumps messages. Never switch deletion
                    // to a different row if selection changes while it is open.
                    let target = rows.get(selected());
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
                    if kirizen::notice::delete(question) {
                        let result = if request == CLEAR {
                            history::clear()
                        } else {
                            target.ok_or(()).and_then(history::delete)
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
                            FILTER if (msg.wParam >> 16) as u32 == EN_CHANGE => break FILTER,
                            EDIT..=RELOAD if msg.wParam >> 16 == 0 => break id,
                            _ => continue,
                        }
                    }
                    if msg.hwnd == h && msg.message == RESCALE {
                        self.rescale()?;
                        continue;
                    }
                    if msg.hwnd == h && msg.message == RETHEME {
                        let dpi = GetDpiForWindow(h).clamp(96, 960) as i32;
                        COLORS.set(Some((theme::palette(settings.theme, settings.accent), dpi)));
                        RedrawWindow(
                            h,
                            null(),
                            null_mut(),
                            RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_ERASE,
                        );
                        continue;
                    }
                    if msg.hwnd == h && msg.message == WM_TIMER && msg.wParam == LOAD_ROW {
                        next_row(h, list, &rows);
                        continue;
                    }
                    if msg.message == WM_KEYDOWN {
                        match msg.wParam as u16 {
                            0x46 if GetKeyState(VK_CONTROL as i32) < 0 => {
                                SetFocus(filter);
                                SendMessageW(filter, EM_SETSEL, 0, -1);
                                continue;
                            }
                            VK_ESCAPE if msg.hwnd == filter && GetWindowTextLengthW(filter) > 0 => {
                                SetWindowTextW(filter, w!(""));
                                continue;
                            }
                            VK_ESCAPE => return Ok(None),
                            VK_RETURN if msg.hwnd == filter => {
                                SetFocus(list);
                                continue;
                            }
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
        let mut window = Window {
            hwnd: h,
            font: null_mut(),
        };
        let layout = Layout::new(h, dpi as i32);
        let child = |id: i32, class, label: &str, style| {
            let r = layout.bounds(id);
            let control = CreateWindowExW(
                0,
                class,
                wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                h,
                id as HMENU,
                cls.hInstance,
                null(),
            );
            if control.is_null() {
                return Err(failure());
            }
            Ok(control)
        };
        let title = tr(("Local history", "История снимков"));
        child(TITLE, w!("STATIC"), title, 0)?;
        child(MODE, w!("STATIC"), "", 0)?;
        child(STATUS, w!("STATIC"), "", 0)?;
        child(GUIDE, w!("STATIC"), "", SS_CENTER)?;
        child(
            HINT,
            w!("STATIC"),
            tr((
                "Try a date or size, such as 2026-03 or 1920 × 1080.\r\nPress Ctrl+F, then Esc to clear the filter.",
                "Пример даты или размера — 2026-03 или 1920 × 1080.\r\nЧтобы снять фильтр, нажмите Ctrl+F, затем Esc.",
            )),
            SS_CENTER,
        )?;
        child(LIMITS, w!("STATIC"), "", 0)?;
        child(
            WARNING,
            w!("STATIC"),
            tr((
                "When enabled, history keeps original screenshots even after redaction or a canceled save.",
                "Если история включена, оригиналы снимков остаются даже после скрытия данных или отмены сохранения.",
            )),
            0,
        )?;
        child(LOCATION, w!("STATIC"), "", SS_PATHELLIPSIS | SS_NOPREFIX)?;
        child(
            SEARCH,
            w!("STATIC"),
            tr(("Date, time or size", "Дата, время, размер")),
            0,
        )?;
        let filter = child(
            FILTER,
            w!("EDIT"),
            "",
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
        )?;
        SendMessageW(filter, EM_SETLIMITTEXT, QUERY_UNITS, 0);
        let list = child(
            LIST,
            w!("LISTBOX"),
            title,
            WS_TABSTOP
                | WS_VSCROLL
                | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS) as u32,
        )?;
        for (id, label) in [
            (RELOAD, ("Refresh", "Обновить")),
            (DELETE, ("Delete", "Удалить")),
            (CLEAR, ("Clear all", "Очистить")),
            (EDIT, ("Edit", "Изменить")),
            (COPY, ("Copy", "Копировать")),
            (SAVE, ("Save PNG", "Сохранить PNG")),
        ] {
            child(
                id,
                w!("BUTTON"),
                tr(label),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            )?;
        }
        window.rescale()?;
        kirizen::identity::attach(h);
        ShowWindow(h, SW_NORMAL);
        SetForegroundWindow(h);
        SetFocus(list);
        window.run(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_filter_matches_localized_dimensions_and_utc_labels() {
        let label = normalized("2026-12-26   17:18:19 UTC    1920 × 1080");
        for needle in [
            "2026-12",
            "17:18",
            "utc",
            "1920x1080",
            "1920 × 1080",
            "1920Х1080",
        ] {
            assert!(label.contains(&normalized(needle)));
        }
        assert!(!label.contains(&normalized("1920x1200")));
    }

    #[test]
    fn row_and_preview_matte_transparent_samples_before_display() {
        let image = OwnedImage::from_bgra(2, 1, vec![23, 45, 93, 0, 10, 87, 206, 255]).unwrap();
        for (w, h) in [(120, 80), (512, 360)] {
            let t = Thumbnail::new(image.view(), w, h).unwrap();
            assert_eq!((t.width, t.height), (2, 1));
            assert_eq!(t.pixels, [255, 255, 255, 0, 10, 87, 206, 0]);
        }
    }

    #[test]
    fn scaled_browser_keeps_actions_and_guide_inside_their_columns() {
        for dpi in [96, 120, 144, 192, 288] {
            for (dx, dy) in [(0, 0), (111, 199), (740, 410)] {
                let layout = Layout { dpi, dx, dy };
                let preview = layout.bounds(0);
                let mut right = 0;
                for id in [RELOAD, DELETE, CLEAR, EDIT, COPY, SAVE] {
                    let rect = layout.bounds(id);
                    assert!(rect.left > right && rect.top > preview.bottom);
                    assert!(rect.bottom < layout.bounds(LIMITS).top);
                    right = rect.right;
                }
                assert_eq!(right, preview.right);
                let guide = layout.bounds(GUIDE);
                assert!(guide.left > preview.left && guide.right < preview.right);
                assert!(guide.top > preview.top && guide.bottom < preview.bottom);
                assert!(layout.bounds(LIST).bottom < preview.bottom);
            }
        }
    }
}
