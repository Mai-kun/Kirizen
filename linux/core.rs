//! Private C ABI for the GTK front end (kz.h). One UI thread owns each
//! document. Borrowed pixels expire at the next mutation or doc_drop.
//! No GTK, X11 or multimedia handles enter the editing model.
//!
//! Optional references use the nullable C pointer ABI. Non-null handles
//! must originate here and stay live, uniquely borrowed for mutators.
//! Inputs are borrowed only during each call. C supplies initialized
//! allocations for every declared length, disjoint from mutable state.
//! extern "C" forbids unwinding across the boundary. Expected errors use
//! status codes. An unexpected panic terminates the process rather than
//! permitting reuse of a possibly half-mutated document.
use crate::{
    codecs, export,
    image::{ImageView, Layout, OwnedImage, Rect},
    input, lasso, naming, redact, stitch,
};
use std::{
    ffi::{CStr, OsStr, c_char},
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr, slice,
};
include!("../src/editor/types.rs");
#[path = "../src/editor/document.rs"]
mod document;
#[path = "../src/editor/raster.rs"]
mod raster;
use document::{Document, Op};
// No canvas or undo allocation on direct output. Entering the editor
// transactionally promotes a still image only after releasing its source.
enum Doc {
    Still(OwnedImage),
    Editing(Document),
}
impl Doc {
    fn view(&self) -> ImageView<'_> {
        match self {
            Self::Still(i) => i.view(),
            Self::Editing(d) => d.view(),
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn doc_enter(d: Option<&mut Doc>) -> i32 {
    let Some(d) = d else { return -1 };
    let Doc::Still(still) = d else { return 0 };
    let l = still.view().layout();
    let Some(doc) = Rect::new(0, 0, l.width(), l.height())
        .ok()
        .and_then(|b| still.view().crop(b).ok())
        .and_then(|image| Document::new(image).ok())
    else {
        return -1;
    };
    *d = Doc::Editing(doc);
    0
}

#[repr(C)]
struct Area {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
impl Area {
    fn rect(&self) -> Option<Rect> {
        if self.x < 0 || self.y < 0 || self.w <= 0 || self.h <= 0 {
            return None;
        }
        Rect::new(
            self.x as u32,
            self.y as u32,
            self.x.checked_add(self.w)? as u32,
            self.y.checked_add(self.h)? as u32,
        )
        .ok()
    }
}
#[repr(C)]
struct Pixels {
    w: i32,
    h: i32,
    alpha: i32,
    pixels: *const u8,
}
// Mirror kz.h on Linux x86-64. The opaque Doc never crosses by value.
const _: () = {
    assert!(size_of::<Area>() == 16);
    assert!(size_of::<[i32; 2]>() == 8);
    assert!(size_of::<Pixels>() == 24);
    assert!(std::mem::offset_of!(Pixels, pixels) == 16);
};

// SAFETY contract of the private ABI: each C string argument is NUL
// terminated and readable until return. No callback retains this borrow.
unsafe fn path<'a>(c: *const c_char) -> Option<&'a Path> {
    if c.is_null() {
        return None;
    }
    // SAFETY: required by caller.
    Some(Path::new(OsStr::from_bytes(
        unsafe { CStr::from_ptr(c) }.to_bytes(),
    )))
}
unsafe fn text<'a>(c: *const c_char) -> Option<&'a str> {
    if c.is_null() {
        return None;
    }
    // SAFETY: same temporary borrow as path.
    unsafe { CStr::from_ptr(c) }.to_str().ok()
}
fn owned(image: Option<OwnedImage>) -> *mut Doc {
    image
        .map(Doc::Still)
        .map_or(ptr::null_mut(), |d| Box::into_raw(Box::new(d)))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn doc_open(c: *const c_char) -> *mut Doc {
    // SAFETY: picker owns the path for this call.
    owned(unsafe { path(c) }.and_then(|p| input::open(p).ok()))
}
unsafe fn frame<'a>(data: *const u8, len: usize, w: i32, h: i32) -> Option<ImageView<'a>> {
    if data.is_null() || w.min(h) <= 0 || w.max(h) > 32767 || len > 128 << 20 {
        return None;
    }
    let l = Layout::packed(w as u32, h as u32).ok()?;
    if len != l.byte_len() {
        return None;
    }
    // SAFETY: caller supplies len readable bytes. Packed extent was checked
    // before constructing a slice. Neither crop nor stitch retains a borrow.
    ImageView::new(l, unsafe { slice::from_raw_parts(data, len) }).ok()
}
unsafe fn points(p: *const [i32; 2], n: i32, l: Layout) -> Option<Vec<(u32, u32)>> {
    if p.is_null() || !p.is_aligned() || !(1..=8192).contains(&n) {
        return None;
    }
    let mut result = Vec::new();
    result.try_reserve_exact(n as usize).ok()?;
    // SAFETY: C provides count initialized pairs in consecutive order.
    for &[x, y] in unsafe { slice::from_raw_parts(p, n as usize) } {
        let (x, y) = (x as u32, y as u32);
        if x >= l.width() || y >= l.height() {
            return None;
        }
        result.push((x, y));
    }
    Some(result)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn doc_crop(
    data: *const u8,
    len: usize,
    w: i32,
    h: i32,
    b: Area,
    p: *const [i32; 2],
    n: i32,
) -> *mut Doc {
    owned((|| {
        // SAFETY: selection keeps frame and any lasso vertices alive through this call.
        let view = unsafe { frame(data, len, w, h) }?;
        let mask = if n != 0 {
            // SAFETY: the lasso array has n initialized pairs.
            Some(lasso::Path::polygon(unsafe { points(p, n, view.layout()) }?).ok()?)
        } else {
            None
        };
        let r = match &mask {
            Some(m) => m.rect,
            None => b.rect()?,
        };
        let [x, y, u, v] = r.bounds();
        if (u - x) as u64 * (v - y) as u64 > 16 * 1024 * 1024 {
            return None;
        }
        let mut image = view.crop(r).ok()?;
        if let Some(m) = mask {
            m.apply(&mut image).ok()?
        }
        Some(image)
    })())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn doc_drop(doc: *mut Doc) {
    if !doc.is_null() {
        // SAFETY: consume exactly once, on UI thread with no outstanding views.
        drop(unsafe { Box::from_raw(doc) })
    }
}
#[unsafe(no_mangle)]
extern "C" fn doc_view(d: Option<&Doc>) -> Pixels {
    let Some(d) = d else {
        return Pixels {
            w: 0,
            h: 0,
            alpha: 0,
            pixels: ptr::null(),
        };
    };
    let view = d.view();
    let l = view.layout();
    Pixels {
        w: l.width() as i32,
        h: l.height() as i32,
        alpha: view.has_alpha() as i32,
        pixels: view.bytes().as_ptr(),
    }
}
#[unsafe(no_mangle)]
extern "C" fn doc_history(d: Option<&Doc>) -> i32 {
    let Some(Doc::Editing(d)) = d else { return 0 };
    d.can_undo() as i32 + 2 * d.can_redo() as i32 + 4 * d.has_filter() as i32
}
#[unsafe(no_mangle)]
extern "C" fn doc_dirty(d: Option<&Doc>) -> i32 {
    matches!(d,Some(Doc::Editing(doc)) if doc.dirty()) as i32
}
#[unsafe(no_mangle)]
unsafe extern "C" fn doc_append(
    d: Option<&mut Doc>,
    data: *const u8,
    len: usize,
    w: i32,
    h: i32,
    b: Area,
) -> i32 {
    (|| {
        let Doc::Still(original) = d? else {
            return None;
        };
        // SAFETY: capture owns the complete new frame until joining finishes.
        let frame = unsafe { frame(data, len, w, h) }?;
        let area = b.rect()?;
        let l = original.view().layout();
        let crop = Layout::packed(b.w as u32, b.h as u32).ok()?.byte_len();
        let current = l.byte_len();
        // Source, old view, incoming crop, successor and row index scratch.
        if frame.layout().byte_len() + current + crop + (current + crop).min(64 << 20) + (2 << 20)
            > crate::image::MAX_LIVE_BYTES
        {
            return None;
        }
        let next = frame.crop(area).ok()?;
        if !stitch::append(original, next.view()).ok()? {
            return Some(1);
        }
        Some(0)
    })()
    .unwrap_or(-1)
}
#[unsafe(no_mangle)]
extern "C" fn doc_action(d: Option<&mut Doc>, action: i32, w: i32, h: i32) -> i32 {
    let Some(Doc::Editing(d)) = d else { return -1 };
    match action {
        0 => d.undo(),
        1 => d.redo(),
        2 => d.apply(Op::Rotate),
        3 => d.apply(Op::Resize(w as u32, h as u32)),
        _ => Err(()),
    }
    .is_err() as i32
}
#[unsafe(no_mangle)]
unsafe extern "C" fn doc_draw(
    d: Option<&mut Doc>,
    id: i32,
    p: *const [i32; 2],
    n: i32,
    rgb: u32,
    width: i32,
    opacity: i32,
    fill: i32,
    mask: *const u8,
    mw: i32,
    mh: i32,
) -> i32 {
    (|| {
        let Doc::Editing(d) = d? else { return None };
        let tool = *TOOLS.get(id as usize)?;
        // SAFETY: the UI retains the initialized stroke array during submission.
        let points = unsafe { points(p, n, d.view().layout()) }?;
        if tool == Tool::Crop {
            return d
                .apply(Op::Crop(Rect::from_drag(points[0], *points.last()?).ok()?))
                .ok();
        }
        let mask = if tool == Tool::Text {
            if mask.is_null()
                || !(1..=16384).contains(&mw)
                || !(1..=16384).contains(&mh)
                || mw * mh > 4 << 20
            {
                return None;
            }
            let len = (mw * mh) as usize;
            let mut coverage = Vec::new();
            coverage.try_reserve_exact(len).ok()?;
            // SAFETY: GTK supplies a packed coverage plane for these exact dimensions.
            coverage.extend_from_slice(unsafe { slice::from_raw_parts(mask, len) });
            Some(Mask {
                width: mw as u32,
                height: mh as u32,
                coverage,
            })
        } else {
            None
        };
        d.apply(Op::Draw(Mark {
            tool,
            points,
            number: d.next_number(),
            color: rgb,
            width: width as u32,
            opacity: u8::try_from(opacity).ok()?,
            fill: fill != 0,
            mask,
        }))
        .ok()
    })()
    .is_none() as i32
}
#[unsafe(no_mangle)]
unsafe extern "C" fn doc_save(
    d: Option<&mut Doc>,
    c: *const c_char,
    quality: i32,
    mark: i32,
) -> i32 {
    let Some(d) = d else { return -1 };
    if !(1..=100).contains(&quality) || !matches!(mark, 0 | 1) {
        return -1;
    }
    // SAFETY: dialog holds destination for the synchronous export.
    let Some(path) = (unsafe { path(c) }) else {
        return -1;
    };
    let ext = path
        .extension()
        .and_then(OsStr::to_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let result = if ext == "png" {
        export::save_png(d.view(), path)
    } else {
        let Ok(bytes) = codecs::encode(d.view(), &ext, quality as u8) else {
            return -1;
        };
        export::save_encoded(&bytes, path, &ext)
    };
    let status = match result {
        Ok(()) => 0,
        Err(export::ExportError::AlreadyExists) => return 1,
        Err(export::ExportError::PublishedCleanup(_)) => 2,
        _ => return -1,
    };
    if mark != 0
        && ext == "png"
        && let Doc::Editing(d) = d
    {
        d.mark_saved()
    }
    status
}
#[unsafe(no_mangle)]
unsafe extern "C" fn doc_redact(d: Option<&Doc>, c: *const c_char, b: Area) -> i32 {
    let Some(Doc::Editing(d)) = d else { return -1 };
    // SAFETY: dialog holds destination for the synchronous export.
    let Some(path) = (unsafe { path(c) }) else {
        return -1;
    };
    if d.has_filter() {
        return -1;
    }
    let Some(image) = b.rect().and_then(|r| redact::sanitized(d.view(), r).ok()) else {
        return -1;
    };
    match export::save_png(image.view(), path) {
        Ok(()) => 0,
        Err(export::ExportError::PublishedCleanup(_)) => 2,
        _ => -1,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn name_valid(c: *const c_char) -> i32 {
    // SAFETY: GTK text is live and terminated during validation.
    unsafe { text(c) }.is_some_and(naming::valid) as i32
}
#[unsafe(no_mangle)]
unsafe extern "C" fn make_name(
    out: *mut c_char,
    cap: usize,
    pattern: *const c_char,
    date: *const c_char,
    time: *const c_char,
    w: i32,
    h: i32,
    mode: *const c_char,
    seq: i32,
) -> i32 {
    (|| {
        if w <= 0 || h <= 0 || !(1..=999).contains(&seq) {
            return None;
        }
        // SAFETY: all four strings belong to the save request.
        let stem = unsafe {
            naming::stem(
                text(pattern)?,
                text(date)?,
                text(time)?,
                w as u32,
                h as u32,
                text(mode)?,
                seq as u16,
            )
        }?;
        if stem.len() >= cap || out.is_null() {
            return None;
        }
        // SAFETY: out is a writable caller buffer of cap bytes, disjoint from stem.
        unsafe {
            ptr::copy_nonoverlapping(stem.as_ptr(), out.cast(), stem.len());
            *out.add(stem.len()) = 0
        }
        Some(())
    })()
    .is_none() as i32
}
// Walk the same no-follow directory chain used by image exports. The C
// recorder uses the returned descriptor through cleanup, even on failure.
#[unsafe(no_mangle)]
unsafe extern "C" fn stage_directory(c: *const c_char, gif: i32) -> i32 {
    use std::os::fd::IntoRawFd;
    // SAFETY: the recorder owns this optional C path for the call.
    let Some(path) = (unsafe { path(c) }) else {
        return -1;
    };
    let ext = if gif == 0 { "mp4" } else { "gif" };
    if path.extension().and_then(OsStr::to_str) != Some(ext) {
        return -1;
    }
    export::local::validate_extension(path, ext).map_or(-1, IntoRawFd::into_raw_fd)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn publish_fd(fd: i32, c: *const c_char) -> i32 {
    // SAFETY: caller owns open staging descriptor and destination string.
    let Some(path) = (unsafe { path(c) }) else {
        return -1;
    };
    let ext = match path.extension().and_then(OsStr::to_str) {
        Some(e @ ("mp4" | "gif")) => e,
        _ => return -1,
    };
    export::local::validate_extension(path, ext)
        .and_then(|parent| export::local::link(fd, path, &parent))
        .is_err() as i32
}
#[cfg(test)]
#[path = "bridge_tests.rs"]
mod bridge_tests;
