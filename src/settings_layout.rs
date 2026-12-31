//! Settings keeps native children for keyboard traversal and accessibility.
//! Only the page scrolls. Its controls are clipped above the fixed action row.
use super::*;
use std::rc::Rc;
use windows_sys::Win32::UI::Controls::SetScrollInfo;

thread_local! {
    // Snapshot handles and logical geometry only. No Form borrow survives a
    // Win32 call, including during the system's nested interactive sizing loop.
    static PAGE: std::cell::RefCell<Rc<[Control]>> = Default::default();
    static PAN: Cell<i32> = const { Cell::new(0) };
    static OFFSET: Cell<i32> = const { Cell::new(0) };
    static MOVING: Cell<bool> = const { Cell::new(false) };
    static WHEEL: Cell<i32> = const { Cell::new(0) };
}

const FOOTER: i32 = 72;
// A monitor can be smaller than the normal tracking minimum at high DPI.
// Keep a readable two-column surface and allow the native thumb to pan it.
const CANVAS: i32 = 202 + 474 + 36;
#[derive(Clone, Copy)]
struct Grid {
    width: i32,
    height: i32,
    section: i32,
}

impl Grid {
    fn new(hwnd: HWND, style: Paint) -> Self {
        let mut r = RECT::default();
        // SAFETY: calling thread owns the live settings window and rectangle.
        unsafe {
            GetClientRect(hwnd, &mut r);
        }
        let units = |v: i32| (v * 96 + style.dpi as i32 / 2) / style.dpi.max(1) as i32;
        Self {
            width: units(r.right),
            height: units(r.bottom),
            section: style.section,
        }
    }

    fn step(self) -> i32 {
        ((self.height - self.rail_top() - 6) / 8).clamp(24, 48)
    }
    fn rail_top(self) -> i32 {
        (self.height - 360).clamp(54, 88)
    }
    fn content(self) -> (i32, i32) {
        let margin = if self.width < 760 { 18 } else { 34 };
        let space = self.width.max(CANVAS) - 202;
        let width = (space - 2 * margin).clamp(474, 810);
        (202 + (space - width) / 2, width)
    }

    // Expand columns within a bounded reading width. Leave gutters, small
    // number fields, icons and the action buttons at their intrinsic sizes.
    fn rect(self, c: &Control) -> [i32; 4] {
        let [x, y, w, h] = c.bounds;
        let (left, width) = self.content();
        let delta = width - 474;
        if c.section == 0 {
            return match c.id {
                BRAND if y > 400 => [x, self.height - 54, w, h],
                BRAND => [x, self.rail_top() - 54, w, h],
                GENERAL..=FILES | WELCOME..=REVIEW | RECORDER => {
                    let index = if c.id == RECORDER { 7 } else { (y - 88) / 48 };
                    [
                        x,
                        self.rail_top() + index * self.step(),
                        w,
                        h.min(self.step() - 3),
                    ]
                }
                STATUS => [left, self.height - 48, width - 282, 30],
                SKIP => [left, self.height - 56, w, h],
                _ => [left + width - (710 - x), self.height - 56, w, h],
            };
        }
        let mut bounds = [left + x - 236, y, w, h];
        let id = c.id;
        let spread = |v: i32| v * delta / 474;
        match id {
            SNIPPING_ICON | shortcut_ui::TEST_ICON | LIMIT | QUALITY => {}
            SNIPPING_TITLE
            | SNIPPING_STATE
            | shortcut_ui::TEST_TITLE
            | shortcut_ui::TEST_DETAIL => {
                bounds[2] += delta;
            }
            _ if w >= 470 => bounds[2] = width,
            _ if self.section == FILES && (206..=240).contains(&y) => {
                if id == BROWSE {
                    bounds[0] += delta;
                }
            }
            _ => {
                let shift = spread(x - 236);
                bounds[0] += shift;
                bounds[2] += spread(x + w - 236) - shift;
            }
        }
        if id == QUALITY {
            bounds[0] += spread(x - 236);
        }
        if self.section == BINDINGS {
            let panel = self.panel_height();
            bounds[1] = match id {
                SNIPPING => 208,
                SNIPPING_HELP => 252,
                shortcut_ui::SAVED => 298,
                SNIPPING_ICON | SNIPPING_TITLE => 337,
                SNIPPING_STATE => 366,
                shortcut_ui::TEST_ICON | shortcut_ui::TEST_TITLE => 347 + panel,
                shortcut_ui::TEST_DETAIL => 376 + panel,
                TEST_SHORTCUT | REFRESH_SHORTCUT | OPTIONS => 347 + 2 * panel,
                RESTORE | SELECTION_HELP => 396 + 2 * panel,
                0 if y == 164 => 179,
                _ => y,
            };
            if matches!(id, SNIPPING_STATE | shortcut_ui::TEST_DETAIL) {
                bounds[3] = panel - 45;
            }
            if id == MODIFIER || id == KEY {
                bounds[2] = (width - 14) / 2;
                if id == KEY {
                    bounds[0] = left + width - bounds[2];
                }
            }
        } else if self.section < WELCOME {
            // Reserve group gaps independently of text height. In particular
            // keep descriptive paragraphs clear of the next row at 100–150%.
            bounds[1] += match self.section {
                GENERAL => match y {
                    379.. => 54,
                    292.. => 38,
                    164.. => 22,
                    _ => 0,
                },
                CAPTURE => match y {
                    378.. => 80,
                    309.. => 62,
                    251.. => 44,
                    186.. => 24,
                    155.. => 16,
                    _ => 0,
                },
                APPEARANCE => match y {
                    277.. => 58,
                    232.. => 36,
                    165.. => 22,
                    _ => 0,
                },
                PRIVACY if y >= 229 => 34,
                ABOUT => match y {
                    357.. => 52,
                    245.. => 36,
                    178.. => 22,
                    _ => 0,
                },
                FILES => match y {
                    360.. => 66,
                    266.. => 42,
                    206.. => 24,
                    _ => 0,
                },
                _ => 0,
            };
            if self.section == FILES && id == HELP && y == 116 {
                bounds[3] = 100;
            }
            if self.section == ABOUT && id == UPDATE_STATUS {
                bounds[3] = 76;
            }
            if self.section == CAPTURE
                && self.width < 800
                && matches!(id, OPEN | ISOLATED | HDR_MONITOR)
            {
                let half = (width - 12) / 2;
                bounds[2] = half;
                bounds[0] = left + if id == ISOLATED { half + 12 } else { 0 };
                if id == HDR_MONITOR {
                    bounds[1] += 44;
                }
            }
        }
        bounds
    }

    fn panel_height(self) -> i32 {
        if self.content().1 < 610 { 106 } else { 88 }
    }
    fn extent(self, c: &Control) -> i32 {
        let [_, y, _, h] = self.rect(c);
        y + if combo(c.id) { 36 } else { h }
    }
    fn viewport(self) -> i32 {
        (self.height - FOOTER).max(1)
    }
}

pub(super) fn clear() {
    PAGE.with_borrow_mut(|p| *p = Rc::default());
}
pub(super) fn show(form: &Form, section: i32) {
    PAGE.with_borrow_mut(|p| {
        *p = form
            .controls
            .iter()
            .filter(|c| c.section == 0 || c.section == section)
            .copied()
            .collect()
    });
    WHEEL.set(0);
    PAN.set(0);
    position(form.hwnd, 0);
}

pub(super) fn resize(hwnd: HWND) {
    position(hwnd, OFFSET.get());
}

fn position(hwnd: HWND, requested: i32) {
    let page = PAGE.with_borrow(Clone::clone);
    if page.is_empty() || MOVING.replace(true) {
        return;
    }
    let style = PAINT.get();
    let mut grid = Grid::new(hwnd, style);
    // SAFETY: PAGE is installed after child creation and cleared before
    // destruction. Scrollbar changes can synchronously re-enter WM_SIZE.
    unsafe {
        let mut info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_PAGE | SIF_RANGE | SIF_POS,
            ..Default::default()
        };
        for _ in 0..3 {
            info.nPage = grid.width.max(1) as u32;
            info.nMax = CANVAS - 1;
            info.nPos = PAN.get();
            PAN.set(SetScrollInfo(hwnd, SB_HORZ, &info, 1));
            info.nPage = grid.viewport() as u32;
            info.nMax = page
                .iter()
                .filter(|c| c.section != 0)
                .map(|c| grid.extent(c))
                .max()
                .unwrap_or(0)
                + 15;
            info.nPos = requested;
            OFFSET.set(SetScrollInfo(hwnd, SB_VERT, &info, 1));
            let next = Grid::new(hwnd, style);
            if next.width == grid.width && next.height == grid.height {
                break;
            }
            grid = next;
        }
        for c in page.iter() {
            let [x, mut y, w, h] = grid.rect(c);
            let x = x - PAN.get();
            if c.section != 0 {
                y -= OFFSET.get();
            }
            // WM_PRINT can ignore per-child window regions. Keep native input
            // controls at full height, moving them beyond the client until
            // visible. Tab focus reveals them using their logical bounds.
            let mut height = h;
            if c.section != 0 {
                let room = grid.viewport() - y;
                if room < 18
                    || (y < 0 && y + h < 16)
                    || (room < if combo(c.id) { 36 } else { h }
                        && GetWindowLongW(c.hwnd, GWL_STYLE) as u32 & WS_TABSTOP != 0)
                {
                    y = grid.height + 1;
                } else if !combo(c.id) {
                    height = h.min(room);
                }
            }
            let [x, y, w, h] = [x, y, w, height].map(|v| scale(v, style.dpi));
            MoveWindow(c.hwnd, x, y, w, h, 0);
        }
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_ERASE,
        );
    }
    MOVING.set(false);
}

pub(super) fn scroll(hwnd: HWND, axis: i32, action: i32) {
    let mut info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_ALL,
        ..Default::default()
    };
    // SAFETY: a synchronous query initializes this local structure only.
    if unsafe { GetScrollInfo(hwnd, axis, &mut info) } == 0 {
        return;
    }
    let by = (info.nPage as i32 - 32).max(32);
    let next = match action {
        SB_TOP => 0,
        SB_BOTTOM => info.nMax,
        SB_LINEUP => info.nPos - 36,
        SB_LINEDOWN => info.nPos + 36,
        SB_PAGEUP => info.nPos - by,
        SB_PAGEDOWN => info.nPos + by,
        SB_THUMBTRACK | SB_THUMBPOSITION => info.nTrackPos,
        _ => return,
    };
    if axis == SB_HORZ {
        PAN.set(next);
        resize(hwnd);
    } else {
        position(hwnd, next);
    }
}
pub(super) fn wheel(hwnd: HWND, wp: usize) {
    let angle = WHEEL.get() + (wp >> 16) as i16 as i32;
    WHEEL.set(angle % 120);
    if angle.abs() >= 120 {
        position(hwnd, OFFSET.get() - angle / 120 * 84);
    }
}
pub(super) fn reveal(hwnd: HWND, child: HWND) {
    let Some(c) = PAGE.with_borrow(|p| p.iter().find(|c| c.hwnd == child).copied()) else {
        return;
    };
    let grid = Grid::new(hwnd, PAINT.get());
    let [x, y, w, _] = grid.rect(&c);
    let pan = PAN
        .get()
        .max(x + w + 8 - grid.width)
        .min(x - 8)
        .clamp(0, (CANVAS - grid.width).max(0));
    let offset = if c.section == 0 {
        OFFSET.get()
    } else {
        OFFSET
            .get()
            .min(y - 8)
            .max(grid.extent(&c) + 8 - grid.viewport())
    };
    if offset != OFFSET.get() || pan != PAN.get() {
        PAN.set(pan);
        position(hwnd, offset);
    }
}

pub(super) fn pan() -> i32 {
    PAN.get()
}

pub(super) fn paint(hwnd: HWND, dc: HDC, style: Paint) {
    let grid = Grid::new(hwnd, style);
    let (left, width) = grid.content();
    let left = left - pan();
    let px = |v| scale(v, style.dpi);
    // SAFETY: the caller holds this window's paint DC. System brush is
    // borrowed. Panels are clipped at the top of the fixed footer.
    unsafe {
        let brush = GetStockObject(DC_BRUSH);
        let edge = px(grid.viewport());
        let divider = RECT {
            left: px(202 - pan()),
            right: px(grid.width),
            top: edge,
            bottom: edge + 1,
        };
        SetDCBrushColor(dc, mix(style.background, style.text, 15));
        FillRect(dc, &divider, brush);
        if grid.section == BINDINGS {
            let divider_y = px(170 - OFFSET.get());
            if divider_y < edge {
                FillRect(
                    dc,
                    &RECT {
                        left: px(left),
                        right: px(left + width),
                        top: divider_y,
                        bottom: divider_y + 1,
                    },
                    brush,
                );
            }
            let height = grid.panel_height();
            for (id, y) in [
                (SNIPPING_TITLE, 327),
                (shortcut_ui::TEST_TITLE, 337 + height),
            ] {
                let top = y - OFFSET.get();
                let panel = RECT {
                    left: px(left),
                    right: px(left + width),
                    top: px(top),
                    bottom: px(top + height).min(edge),
                };
                if panel.bottom - panel.top >= px(28) {
                    let color = shortcut_ui::band(GetDlgItem(hwnd, id), style);
                    round(dc, panel, px(9), color, color, 0);
                }
            }
        }
    }
}

pub(super) fn indicator(hwnd: HWND, y: i32) -> i32 {
    let grid = Grid::new(hwnd, PAINT.get());
    grid.rail_top() + (y - 93) * grid.step() / 48 + (grid.step() - 32).clamp(0, 10) / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_actions_stay_reachable() {
        for (width, height) in [(607, 284), (729, 420), (900, 700), (1120, 710), (1520, 752)] {
            let grid = Grid {
                width,
                height,
                section: BINDINGS,
            };
            let (left, w) = grid.content();
            assert!(left >= 220 && left + w + 18 <= width.max(CANVAS));
            let end = grid.rail_top() + 8 * grid.step();
            assert!(end <= height);
            assert!(w >= 474);
            let bounds = |id, bounds| {
                grid.rect(&Control {
                    hwnd: null_mut(),
                    id,
                    section: BINDINGS,
                    bounds,
                })
            };
            let detail = bounds(shortcut_ui::TEST_DETAIL, [248, 444, 450, 57]);
            let test = bounds(TEST_SHORTCUT, [236, 521, 164, 36]);
            assert!(detail[1] + detail[3] + 12 <= test[1]);
            let reset = bounds(RESTORE, [236, 396, 275, 36]);
            assert!(test[1] + test[3] < reset[1]);
            if height >= 700 {
                assert!(reset[1] + 36 + 16 <= grid.viewport());
            }
        }
    }
}
