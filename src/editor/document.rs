//! Portable, single-document replay log. Keep commands even when a cached
//! before-patch would not fit. Undo must never silently discard an operation.
use super::{Mark, Tool, raster};
use kirizen::image::{ImageView, Layout, OwnedImage, Rect};

const SURFACE: usize = 64 << 20;
const HISTORY: usize = 16 << 20;
const COMMANDS: usize = 512;
const PATCH: usize = 256 << 10;

pub(super) enum Op {
    Draw(Mark),
    Crop(Rect),
    Resize(u32, u32),
    Rotate,
}

impl Op {
    fn payload(&self) -> usize {
        match self {
            Self::Draw(m) => {
                m.points.capacity() * size_of::<(u32, u32)>()
                    + m.mask.as_ref().map_or(0, |mask| mask.coverage.capacity())
            }
            _ => 0,
        }
    }

    fn output(&self, before: Layout) -> Result<Layout, ()> {
        match *self {
            Self::Draw(_) => Ok(before),
            Self::Crop(rect) => {
                let [l, t, r, b] = rect.bounds();
                if r > before.width() || b > before.height() {
                    return Err(());
                }
                layout(r - l, b - t)
            }
            Self::Resize(w, h) => layout(w, h),
            Self::Rotate => layout(before.height(), before.width()),
        }
    }

    // Sample at pixel centers. Both axes are <= 16,384, so all products
    // fit u32. Coordinates always belong to output(before).
    fn source(&self, before: Layout, x: u32, y: u32) -> (u32, u32) {
        match *self {
            Self::Draw(_) => (x, y),
            Self::Crop(rect) => {
                let [l, t, _, _] = rect.bounds();
                (x + l, y + t)
            }
            Self::Resize(w, h) => (
                (2 * x + 1) * before.width() / (2 * w),
                (2 * y + 1) * before.height() / (2 * h),
            ),
            Self::Rotate => (y, before.height() - 1 - x),
        }
    }
}

fn layout(w: u32, h: u32) -> Result<Layout, ()> {
    let l = Layout::packed(w, h).map_err(|_| ())?;
    if w.max(h) > 16384 || l.byte_len() > SURFACE {
        return Err(());
    }
    Ok(l)
}

fn buffer(bytes: usize) -> Result<Vec<u8>, ()> {
    let mut v = Vec::new();
    v.try_reserve_exact(bytes).map_err(|_| ())?;
    Ok(v)
}

struct Entry {
    before: Layout,
    op: Op,
    patch: Option<(Rect, Vec<u8>)>,
}

impl Entry {
    fn cached(&self) -> usize {
        self.patch.as_ref().map_or(0, |(_, p)| p.capacity())
    }
}

struct Canvas {
    layout: Layout,
    pixels: Vec<u8>,
}

impl Canvas {
    fn new(image: ImageView<'_>) -> Result<Self, ()> {
        let l = image.layout();
        let layout = layout(l.width(), l.height())?;
        image.validate_layout(layout).map_err(|_| ())?;
        let mut pixels = buffer(layout.byte_len())?;
        pixels.extend_from_slice(image.bytes());
        Ok(Self { layout, pixels })
    }

    fn patch(&self, op: &Op, remaining: usize) -> Option<(Rect, Vec<u8>)> {
        let Op::Draw(m) = op else { return None };
        let rect = raster::bounds(self.layout.width(), self.layout.height(), m).ok()?;
        let [l, t, r, b] = rect.bounds();
        let bytes = ((b - t) * (r - l) * 4) as usize;
        if bytes > remaining.min(PATCH) || bytes >= self.layout.byte_len() {
            return None;
        }
        let mut patch = buffer(bytes).ok()?;
        if patch.capacity() > remaining {
            return None;
        }
        for y in t..b {
            let start = y as usize * self.layout.stride();
            patch.extend_from_slice(&self.pixels[start + l as usize * 4..start + r as usize * 4]);
        }
        Some((rect, patch))
    }

    fn restore(&mut self, rect: Rect, patch: &[u8]) {
        let [l, t, r, b] = rect.bounds();
        let bytes = (r - l) as usize * 4;
        for (y, row) in (t..b).zip(patch.chunks_exact(bytes)) {
            let start = y as usize * self.layout.stride() + l as usize * 4;
            self.pixels[start..start + bytes].copy_from_slice(row);
        }
    }

    /// Validate and allocate before changing committed pixels. The only
    /// erase source is the original with the same geometry operations.
    fn apply(&mut self, op: &Op, original: ImageView<'_>, past: &[Entry]) -> Result<(), ()> {
        let after = op.output(self.layout)?;
        let w = after.width();
        let h = after.height();
        if let Op::Draw(mark) = op {
            if !matches!(mark.tool, Tool::Erase) {
                return raster::draw(&mut self.pixels, &[], w, h, mark, original.has_alpha());
            }
            if past.iter().all(|e| matches!(e.op, Op::Draw(_))) {
                return raster::draw(
                    &mut self.pixels,
                    original.bytes(),
                    w,
                    h,
                    mark,
                    original.has_alpha(),
                );
            }
            // Reverse-map only the eraser's conservative bounds. Keep no
            // permanent transformed base or extra copy per history entry.
            let [l, t, r, b] = raster::bounds(w, h, mark)?.bounds();
            let mut base = buffer(after.byte_len())?;
            base.resize(after.byte_len(), 0);
            // Quarter turns swap axes. Each original coordinate still
            // depends on only one axis, even through nearest resampling.
            // Map the two axes once instead of replaying every operation
            // for every pixel of a long diagonal stroke. At most 128 KiB.
            let offset = |x, y| {
                let (u, v) = past
                    .iter()
                    .rev()
                    .fold((x, y), |(u, v), e| e.op.source(e.before, u, v));
                v as usize * original.layout().stride() + u as usize * 4
            };
            let corner = offset(l, t);
            let mut columns = Vec::new();
            columns
                .try_reserve_exact((r - l) as usize)
                .map_err(|_| ())?;
            columns.extend((l..r).map(|x| offset(x, t)));
            for y in t..b {
                let row = offset(l, y);
                for (x, &col) in (l..r).zip(&columns) {
                    let from = col + row - corner;
                    let to = y as usize * after.stride() + x as usize * 4;
                    base[to..to + 4].copy_from_slice(&original.bytes()[from..from + 4]);
                }
            }
            return raster::draw(&mut self.pixels, &base, w, h, mark, original.has_alpha());
        }
        let mut next = buffer(after.byte_len())?;
        for y in 0..h {
            for x in 0..w {
                let (u, v) = op.source(self.layout, x, y);
                let offset = v as usize * self.layout.stride() + u as usize * 4;
                next.extend_from_slice(&self.pixels[offset..offset + 4]);
            }
        }
        self.layout = after;
        self.pixels = next;
        Ok(())
    }
}

/// Two packed images normally. A transactional replay may simultaneously
/// require another current and next surface, at most 4 × 64 MiB total.
/// The bounded command log and rasterizer scratch are accounted separately.
pub(super) struct Document {
    original: OwnedImage,
    current: Canvas,
    log: Vec<Entry>,
    cursor: usize,
    saved: Option<usize>,
}

impl Document {
    pub(super) fn new(original: OwnedImage) -> Result<Self, ()> {
        let current = Canvas::new(original.view())?;
        let mut log = Vec::new();
        log.try_reserve_exact(COMMANDS).map_err(|_| ())?;
        Ok(Self {
            original,
            current,
            log,
            cursor: 0,
            saved: Some(0),
        })
    }

    pub(super) fn view(&self) -> ImageView<'_> {
        if self.original.view().has_alpha() {
            return ImageView::bgra(self.current.layout, &self.current.pixels)
                .expect("packed editor alpha");
        }
        ImageView::new(self.current.layout, &self.current.pixels).expect("packed editor surface")
    }

    pub(super) fn has_filter(&self) -> bool {
        self.log[..self.cursor]
            .iter()
            .any(|e| matches!(&e.op,Op::Draw(m) if matches!(m.tool,Tool::Blur|Tool::Pixelate)))
    }

    pub(super) fn next_number(&self) -> u32 {
        1 + self.log[..self.cursor]
            .iter()
            .filter(|e| matches!(&e.op,Op::Draw(m) if m.tool==Tool::Step))
            .count() as u32
    }

    pub(super) fn history_bytes(&self) -> usize {
        self.log.capacity() * size_of::<Entry>()
            + self
                .log
                .iter()
                .map(|e| e.op.payload() + e.cached())
                .sum::<usize>()
    }

    pub(super) fn apply(&mut self, op: Op) -> Result<(), ()> {
        if self.cursor == COMMANDS {
            return Err(());
        }
        // Never truncate the redo branch on a rejected change. Evict only
        // accelerators if the command itself needs their storage.
        let mut used = self.history_bytes();
        let incoming = op.payload();
        if incoming > HISTORY {
            return Err(());
        }
        for e in &mut self.log {
            if used + incoming <= HISTORY {
                break;
            }
            used -= e.cached();
            e.patch = None;
        }
        let remaining = HISTORY.checked_sub(used + incoming).ok_or(())?;
        let before = self.current.layout;
        let patch = self.current.patch(&op, remaining);
        self.current
            .apply(&op, self.original.view(), &self.log[..self.cursor])?;
        self.log.truncate(self.cursor);
        self.log.push(Entry { op, before, patch });
        if self.saved.is_some_and(|s| s > self.cursor) {
            self.mark_unsaved();
        }
        self.cursor += 1;
        Ok(())
    }

    pub(super) fn can_undo(&self) -> bool {
        self.cursor > 0
    }
    pub(super) fn can_redo(&self) -> bool {
        self.cursor < self.log.len()
    }
    pub(super) fn dirty(&self) -> bool {
        self.saved != Some(self.cursor)
    }
    pub(super) fn mark_saved(&mut self) {
        self.saved = Some(self.cursor);
    }
    pub(super) fn mark_unsaved(&mut self) {
        self.saved = None;
    }

    pub(super) fn undo(&mut self) -> Result<(), ()> {
        let index = self.cursor.checked_sub(1).ok_or(())?;
        if let Some((rect, bytes)) = &self.log[index].patch {
            self.current.restore(*rect, bytes);
        } else {
            let mut canvas = Canvas::new(self.original.view())?;
            for (i, e) in self.log[..index].iter().enumerate() {
                canvas.apply(&e.op, self.original.view(), &self.log[..i])?;
            }
            self.current = canvas;
        }
        self.cursor = index;
        Ok(())
    }

    pub(super) fn redo(&mut self) -> Result<(), ()> {
        let entry = self.log.get(self.cursor).ok_or(())?;
        self.current
            .apply(&entry.op, self.original.view(), &self.log[..self.cursor])?;
        self.cursor += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "explicit synthetic long-history profile"]
    fn profile() {
        use std::time::Instant;
        let mut d =
            Document::new(OwnedImage::from_packed(3840, 1080, vec![255; 3840 * 1080 * 4]).unwrap())
                .unwrap();
        for n in 0..200 {
            let stroke = Op::Draw(Mark {
                tool: Tool::Pen,
                number: 1,
                points: vec![(300, n * 5 + 5), (600, n * 5 + 5)],
                color: 0x588332,
                width: 4,
                opacity: 255,
                fill: false,
                mask: None,
            });
            let t = Instant::now();
            d.apply(stroke).unwrap();
            let draw = t.elapsed().as_nanos();
            let t = Instant::now();
            d.undo().unwrap();
            let undo = t.elapsed().as_nanos();
            let t = Instant::now();
            d.redo().unwrap();
            let redo = t.elapsed().as_nanos();
            println!(
                "history n={n} draw_ns={draw} undo_ns={undo} redo_ns={redo} bytes={}",
                d.history_bytes()
            );
        }
        for i in 0..3 {
            d.apply(Op::Rotate).unwrap();
            let t = Instant::now();
            d.undo().unwrap();
            println!("replay n={i} undo_ns={}", t.elapsed().as_nanos());
        }
    }

    fn indexed() -> Document {
        let bytes = (1..=6).flat_map(|b| [b, 7, 9, 47]).collect();
        Document::new(OwnedImage::from_packed(3, 2, bytes).unwrap()).unwrap()
    }

    fn blue(doc: &Document) -> Vec<u8> {
        doc.view()
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[0])
            .collect()
    }

    fn dot(tool: Tool, x: u32, y: u32) -> Op {
        Op::Draw(Mark {
            tool,
            number: 1,
            points: vec![(x, y)],
            color: 0x55eeaa,
            width: 1,
            opacity: 255,
            fill: false,
            mask: None,
        })
    }

    #[test]
    fn alpha_and_steps_survive_geometry_and_undo() {
        let mut d =
            Document::new(OwnedImage::from_bgra(2, 1, vec![0, 0, 0, 0, 1, 2, 3, 111]).unwrap())
                .unwrap();
        assert_eq!(d.next_number(), 1);
        d.apply(dot(Tool::Step, 0, 0)).unwrap();
        assert_eq!(d.next_number(), 2);
        assert_eq!(d.view().bytes()[3], 255);
        d.undo().unwrap();
        assert_eq!(d.next_number(), 1);
        d.redo().unwrap();
        d.apply(Op::Rotate).unwrap();
        d.apply(dot(Tool::Erase, 0, 0)).unwrap();
        assert!(d.view().has_alpha());
        assert_eq!(&d.view().bytes()[..4], &[0; 4]);
        d.apply(dot(Tool::Erase, 0, 1)).unwrap();
        assert_eq!(&d.view().bytes()[4..], &[1, 2, 3, 111]);
        assert!(!d.has_filter());
        d.apply(dot(Tool::Blur, 0, 1)).unwrap();
        assert!(d.has_filter());
        d.undo().unwrap();
        assert!(!d.has_filter());
    }

    #[test]
    fn exact_transforms_and_replay() {
        let mut d = indexed();
        assert!(!d.dirty());
        d.mark_unsaved();
        assert!(d.dirty());
        d.apply(Op::Rotate).unwrap();
        assert_eq!(blue(&d), [4, 1, 5, 2, 6, 3]);
        d.apply(Op::Crop(Rect::new(0, 1, 2, 3).unwrap())).unwrap();
        assert_eq!(blue(&d), [5, 2, 6, 3]);
        d.mark_saved();
        d.apply(Op::Resize(3, 1)).unwrap();
        assert_eq!(blue(&d), [6, 3, 3]);
        d.undo().unwrap();
        assert!(!d.dirty());
        d.redo().unwrap();
        assert!(d.dirty());
        assert_eq!(blue(&d), [6, 3, 3]);
        for _ in 0..3 {
            d.undo().unwrap();
        }
        assert_eq!(blue(&d), [1, 2, 3, 4, 5, 6]);
        assert!(d.undo().is_err());
    }

    #[test]
    fn eraser_uses_unmarked_original_through_geometry() {
        let mut d = indexed();
        d.apply(dot(Tool::Pen, 2, 1)).unwrap();
        d.apply(Op::Rotate).unwrap();
        d.apply(Op::Resize(4, 6)).unwrap();
        d.apply(Op::Crop(Rect::new(0, 4, 3, 6).unwrap())).unwrap();
        assert_eq!(blue(&d), [170, 170, 3, 170, 170, 3]);
        d.apply(dot(Tool::Erase, 1, 1)).unwrap();
        assert_eq!(blue(&d), [170, 170, 3, 170, 6, 3]);
        assert!(d.log.last().unwrap().patch.is_some());
        d.undo().unwrap();
        assert_eq!(blue(&d), [170, 170, 3, 170, 170, 3]);
        d.redo().unwrap();
        assert_eq!(blue(&d), [170, 170, 3, 170, 6, 3]);
        assert_eq!(d.original.view().bytes()[20], 6);
    }

    #[test]
    fn rejected_edits_keep_redo_and_branch_invalidates_save() {
        let mut d = indexed();
        d.apply(dot(Tool::Pen, 0, 0)).unwrap();
        d.mark_saved();
        d.undo().unwrap();
        for op in [
            Op::Resize(16385, 1),
            Op::Resize(0, 1),
            Op::Resize(8192, 8192),
            Op::Crop(Rect::new(0, 0, 3, 3).unwrap()),
            dot(Tool::Pen, 3, 0),
        ] {
            assert!(d.apply(op).is_err());
            assert!(!d.can_undo() && d.can_redo() && d.dirty());
            assert_eq!(blue(&d), [1, 2, 3, 4, 5, 6]);
        }
        d.apply(dot(Tool::Pen, 1, 0)).unwrap();
        assert!(d.dirty());
        assert!(d.redo().is_err());
    }

    #[test]
    fn bounded_without_evicting_commands() {
        let mut d = indexed();
        for _ in 0..COMMANDS {
            d.apply(dot(Tool::Pen, 0, 1)).unwrap();
        }
        assert!(d.apply(Op::Rotate).is_err());
        assert!(d.history_bytes() <= HISTORY);
        for _ in 0..COMMANDS {
            d.undo().unwrap();
        }
        assert_eq!(blue(&d), [1, 2, 3, 4, 5, 6]);
    }
}
