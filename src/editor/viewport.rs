//! Physical pixel coordinates. Zoom is view-only and snaps the displayed
//! edges once. Both hit testing and rendering use that same integer rectangle.
use kirizen::image::Layout;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct View {
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
    pub iw: i32,
    pub ih: i32,
    pub width: i32,
    pub height: i32,
    pub fit: bool,
}

impl View {
    pub fn new(layout: Layout) -> Self {
        Self {
            left: 0,
            top: 0,
            w: 1,
            h: 1,
            iw: layout.width() as i32,
            ih: layout.height() as i32,
            width: 1,
            height: 1,
            fit: true,
        }
    }
    pub fn layout(&mut self, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let (w, h) = (w.min(32767), h.min(32767));
        self.left += w / 2 - self.width / 2;
        self.top += h / 2 - self.height / 2;
        self.width = w;
        self.height = h;
        if self.fit {
            self.reset(true)
        } else {
            self.pan(0, 0)
        }
    }
    pub fn reset(&mut self, fit: bool) {
        self.fit = fit;
        let s = if fit {
            (((self.width - 32).max(1) as f64 / self.iw as f64)
                .min((self.height - 32).max(1) as f64 / self.ih as f64))
            .min(8.)
        } else {
            1.
        };
        self.scale(s);
        self.left = (self.width - self.w) / 2;
        self.top = (self.height - self.h) / 2;
    }
    fn scale(&mut self, s: f64) {
        self.w = (self.iw as f64 * s).round().max(1.) as i32;
        self.h = (self.ih as f64 * s).round().max(1.) as i32;
    }
    pub fn zoom(&mut self, more: bool, (x, y): (i32, i32)) {
        self.fit = false;
        let old = *self;
        self.scale((self.factor() * if more { 1.25 } else { 0.8 }).clamp(0.01, 32.));
        self.left = x - ((x - old.left) as f64 * self.w as f64 / old.w as f64).round() as i32;
        self.top = y - ((y - old.top) as f64 * self.h as f64 / old.h as f64).round() as i32;
        self.pan(0, 0)
    }
    pub fn factor(&self) -> f64 {
        if self.iw >= self.ih {
            self.w as f64 / self.iw as f64
        } else {
            self.h as f64 / self.ih as f64
        }
    }
    pub fn pan(&mut self, dx: i32, dy: i32) {
        fn keep(n: i32, len: i32, area: i32) -> i32 {
            let edge = 32.min(len).min((area + len) / 2);
            n.clamp(edge - len, area - edge)
        }
        self.left = keep(self.left + dx, self.w, self.width);
        self.top = keep(self.top + dy, self.h, self.height);
    }
    pub fn inside(&self, (x, y): (i32, i32)) -> bool {
        (self.left..self.left + self.w).contains(&x) && (self.top..self.top + self.h).contains(&y)
    }
    pub fn pixel(&self, (x, y): (i32, i32)) -> (u32, u32) {
        let at = |x: i32, out: i32, len: i32| {
            (i64::from(x.clamp(0, out - 1)) * i64::from(len) / i64::from(out)) as u32
        };
        (
            at(x - self.left, self.w, self.iw),
            at(y - self.top, self.h, self.ih),
        )
    }
    pub fn center(&self, (x, y): (u32, u32)) -> (i32, i32) {
        let translate = |x: u32, out: i32, len: i32| {
            ((2 * i64::from(x) + 1) * i64::from(out) / (2 * i64::from(len))) as i32
        };
        (
            self.left + translate(x, self.w, self.iw),
            self.top + translate(y, self.h, self.ih),
        )
    }
    pub fn reveal(&mut self, point: (u32, u32)) {
        let (x, y) = self.center(point);
        if x < 0 || x >= self.width || y < 0 || y >= self.height {
            self.fit = false;
            self.pan(self.width / 2 - x, self.height / 2 - y);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resize_modes() {
        let mut v = View::new(Layout::packed(960, 540).unwrap());
        v.layout(992, 572);
        assert!(v.fit);
        assert_eq!((v.left, v.top, v.w, v.h), (16, 16, 960, 540));
        v.layout(512, 400);
        assert_eq!((v.left, v.top, v.w, v.h), (16, 65, 480, 270));
        v.reset(false);
        v.layout(1100, 700);
        assert_eq!(v.factor(), 1.);
        v.zoom(true, (550, 350));
        v.pan(-10, -8);
        let anchor = v.pixel((550, 350));
        for step in 1..=100 {
            v.layout(1100 + step, 700 + step);
        }
        assert_eq!(v.factor(), 1.25);
        assert_eq!(v.pixel((600, 400)), anchor);
        let before = v;
        v.layout(0, 0);
        assert_eq!(before, v);
        v.reset(true);
        assert!(v.fit);
        assert_eq!(v.w, 1168);
    }

    #[test]
    fn reveal_keyboard_cursor_after_pan() {
        let mut v = View::new(Layout::packed(4096, 2048).unwrap());
        v.layout(700, 300);
        let middle = (2048, 1024);
        let fit = v;
        v.reveal(middle);
        assert_eq!(v, fit);

        v.reset(false);
        v.pan(1300, -600);
        let (x, y) = v.center(middle);
        assert!(x >= v.width && y < 0);
        v.reveal(middle);
        assert_eq!(v.center(middle), (350, 150));
        assert_eq!(v.pixel((350, 150)), middle);
        assert_eq!(v.factor(), 1.);
        let before = v;
        v.reveal((2049, 1024));
        assert_eq!(v, before);
    }

    #[test]
    fn pointer_round_trip() {
        let mut v = View::new(Layout::packed(4096, 127).unwrap());
        v.layout(700, 300);
        v.reset(false);
        v.zoom(true, (200, 150));
        v.pan(-70, 40);
        for p in [(0, 0), (3000, 70), (4095, 126)] {
            assert_eq!(v.pixel(v.center(p)), p)
        }
        v.reset(true);
        assert!(v.w <= 700 && v.h <= 300);
        v.layout(1, 1);
        v.pan(-20000, 30000);
        assert_eq!(v.pixel((0, 0)), (0, 0))
    }
}
