//! Session-only geometry. No shared pointer or path, no pixels, no disk.
//! WM_APP peers have the same trust boundary as settings reload. Treat any
//! reply as untrusted input. Reuse always requires a preview and confirmation.
use kirizen::{image::Rect, windows::Desktop};
use std::hash::{DefaultHasher, Hash, Hasher};

fn fingerprint(desktop: &Desktop) -> u64 {
    let mut hash = DefaultHasher::new();
    for output in desktop.outputs() {
        (
            output.adapter,
            output.source_id,
            output.target_id,
            output.rotation,
            output.bounds,
        )
            .hash(&mut hash);
    }
    hash.finish()
}

fn exchange(desktop: &Desktop, rect: Option<Rect>) -> usize {
    let packed = rect
        .map(|r| {
            r.bounds()
                .iter()
                .fold(0usize, |acc, &part| (acc << 16) | part as usize)
        })
        .unwrap_or_default();
    kirizen::integration::region(packed, fingerprint(desktop))
}
pub fn remember(source: &Desktop, rect: Rect) {
    exchange(source, Some(rect));
}
pub fn read(source: &Desktop) -> Option<Rect> {
    let x = exchange(source, None);
    let at = |n: usize| ((x >> n) & 65535) as u32;
    let rect = Rect::new(at(48), at(32), at(16), at(0)).ok()?;
    let [_, _, r, b] = rect.bounds();
    (r <= source.layout().width() && b <= source.layout().height()).then_some(rect)
}
