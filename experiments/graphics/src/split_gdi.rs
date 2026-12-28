//! Acquisition only. Included by tests/native_sdr.rs for a consented, private
//! dual-display desktop with the fixed layered scene from observe.covered().
//! A pair of overlapping BitBlt calls does not imply simultaneous exposure.

use super::{CROP, DESKTOP, Fail, RestoreDpi, Route, attempt, mismatches, resources, tick};
use kirizen::{
    image::{ImageView, Layout, Rect},
    windows::{self, Desktop},
};
use serde_json::{Value, json};
use std::{ptr::null_mut, thread};
use windows_sys::Win32::{
    Foundation::HANDLE,
    Graphics::Gdi::*,
    System::{
        Performance::QueryPerformanceFrequency, StationsAndDesktops::*,
        Threading::GetCurrentThreadId,
    },
    UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
};

const WIDTH: i32 = 1920;
const HEIGHT: i32 = 1080;
const PITCH: usize = WIDTH as usize * 4;
const BOUNDS: [[i32; 4]; 2] = [[-WIDTH, 0, 0, HEIGHT], [0, 0, WIDTH, HEIGHT]];
const ORDER: [[&str; 3]; 6] = [
    ["span", "serial", "parallel"],
    ["span", "parallel", "serial"],
    ["serial", "span", "parallel"],
    ["serial", "parallel", "span"],
    ["parallel", "span", "serial"],
    ["parallel", "serial", "span"],
];

fn guard(name: &str) -> Result<(), Fail> {
    let matches = |handle: HANDLE, expected: &str| {
        let mut buffer = [0u16; 64];
        let mut needed = 0;
        // SAFETY: live desktop or station, writable UTF-16 array and byte count.
        !handle.is_null()
            && unsafe {
                GetUserObjectInformationW(
                    handle,
                    UOI_NAME,
                    buffer.as_mut_ptr().cast(),
                    size_of_val(&buffer) as u32,
                    &mut needed,
                ) != 0
            }
            && buffer
                .into_iter()
                .take_while(|&v| v != 0)
                .eq(expected.encode_utf16())
    };
    // SAFETY: the station and thread desktop are borrowed. Open a read-only
    // handle to the active desktop and release it even on a name mismatch.
    unsafe {
        if !matches(GetProcessWindowStation(), "WinSta0")
            || !matches(GetThreadDesktop(GetCurrentThreadId()), name)
        {
            return Err("wrong desktop");
        }
        let input = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if input.is_null() {
            return Err("input desktop");
        }
        let valid = matches(input, name);
        if CloseDesktop(input) == 0 || !valid {
            return Err("inactive desktop");
        }
    }
    Ok(())
}

fn physical() -> Result<RestoreDpi, Fail> {
    // SAFETY: applies only to the caller. The thread-bound guard restores
    // the previous non-null context on both normal exit and unwind.
    let old = unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if old.is_null() {
        return Err("DPI context");
    }
    Ok(RestoreDpi(old))
}

#[derive(Default)]
struct Surface {
    screen: HDC,
    memory: HDC,
    previous: HGDIOBJ,
    bitmap: HBITMAP,
}

impl Surface {
    fn detach(&mut self) -> Result<(), Fail> {
        let mut ok = true;
        // SAFETY: each DC belongs to this thread and was acquired once.
        // Restore the borrowed stock object before deleting its memory DC.
        unsafe {
            if !self.previous.is_null() {
                ok &= !SelectObject(self.memory, self.previous).is_null();
                self.previous = null_mut();
            }
            if !self.memory.is_null() {
                if DeleteDC(self.memory) == 0 {
                    ok = false;
                } else {
                    self.memory = null_mut();
                }
            }
            if !self.screen.is_null() {
                ok &= ReleaseDC(null_mut(), self.screen) == 1;
                self.screen = null_mut();
            }
        }
        if ok { Ok(()) } else { Err("DC cleanup") }
    }

    fn close(&mut self) -> Result<(), Fail> {
        let result = self.detach();
        if !self.bitmap.is_null() {
            // SAFETY: private DIB, never shared. No borrowed bytes remain.
            if !self.memory.is_null() || unsafe { DeleteObject(self.bitmap) } == 0 {
                return Err("DIB cleanup");
            }
            self.bitmap = null_mut();
        }
        result
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

struct Times {
    start: i64,
    blit_start: i64,
    blit_end: i64,
    flush: i64,
    detached: i64,
    packed: i64,
    closed: i64,
}

impl Times {
    fn report(&self) -> Value {
        json!({"start":self.start, "blit_start":self.blit_start, "blit_end":self.blit_end,
               "flush":self.flush, "detached":self.detached, "packed":self.packed,
               "closed":self.closed})
    }
}

fn half(name: &str, x: i32, rows: Vec<&mut [u8]>) -> Result<Times, Fail> {
    let start = tick();
    guard(name)?;
    let _dpi = physical()?;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: WIDTH,
            biHeight: -HEIGHT,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut surface = Surface::default();
    let mut bits = null_mut();
    let len = HEIGHT as usize * PITCH;
    let (blit_start, blit_end, flush);
    // SAFETY: fixed validated output bounds, top-down packed BGRX DIB.
    // All handles and the bitmap stay on this thread. Initialize even the
    // reserved byte before selection, then flush before CPU access.
    unsafe {
        surface.screen = GetDC(null_mut());
        if surface.screen.is_null() {
            return Err("screen DC");
        }
        surface.memory = CreateCompatibleDC(surface.screen);
        if surface.memory.is_null() {
            return Err("memory DC");
        }
        surface.bitmap = CreateDIBSection(
            surface.screen,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            null_mut(),
            0,
        );
        if surface.bitmap.is_null() || bits.is_null() {
            return Err("DIB");
        }
        bits.cast::<u8>().write_bytes(0, len);
        surface.previous = SelectObject(surface.memory, surface.bitmap);
        if surface.previous.is_null() {
            return Err("DIB selection");
        }
        blit_start = tick();
        let copied = BitBlt(
            surface.memory,
            0,
            0,
            WIDTH,
            HEIGHT,
            surface.screen,
            x,
            0,
            SRCCOPY | CAPTUREBLT,
        );
        blit_end = tick();
        let flushed = GdiFlush();
        flush = tick();
        if copied == 0 || flushed == 0 {
            return Err("blit or flush");
        }
    }
    surface.detach()?;
    let detached = tick();
    // SAFETY: exact initialized extent of the detached live DIB. All reads
    // finish before close. Only disjoint Rust destination slices cross threads.
    let pixels = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), len) };
    for (dst, src) in rows.into_iter().zip(pixels.as_chunks::<PITCH>().0) {
        dst.copy_from_slice(src);
    }
    let packed = tick();
    surface.close()?;
    Ok(Times {
        start,
        blit_start,
        blit_end,
        flush,
        detached,
        packed,
        closed: tick(),
    })
}

fn split(
    name: &str,
    source: &Desktop,
    row: &mut Value,
    parallel: bool,
    reverse: bool,
) -> Result<(), Fail> {
    row["before"] = resources();
    let request = tick();
    if windows::discover().as_ref() != Ok(source) {
        return Err("changed source");
    }
    let layout = source.layout();
    let mut pixels = vec![0u8; layout.byte_len()];
    let (left, right): (Vec<_>, Vec<_>) = pixels
        .as_chunks_mut::<{ 2 * PITCH }>()
        .0
        .iter_mut()
        .map(|pair| pair.split_at_mut(PITCH))
        .unzip();
    let mut sides = [(-WIDTH, left), (0, right)];
    if reverse {
        sides.reverse();
    }
    let [(x, first), (y, second)] = sides;
    let mut samples = if parallel {
        thread::scope(|scope| {
            let worker = thread::Builder::new()
                .spawn_scoped(scope, move || half(name, x, first))
                .map_err(|_| "thread creation")?;
            let local = half(name, y, second);
            let remote = worker.join().map_err(|_| "thread panic")?;
            Ok::<_, Fail>([remote?, local?])
        })?
    } else {
        [half(name, x, first)?, half(name, y, second)?]
    };
    if windows::discover().as_ref() != Ok(source) {
        return Err("topology changed");
    }
    let frozen = tick();
    if reverse {
        samples.reverse();
    }
    let [a, b] = samples;
    let [l, t, r, bottom] = CROP;
    let rect = Rect::new(l, t, r, bottom).map_err(|_| "crop extent")?;
    let view = ImageView::new(layout, &pixels).map_err(|_| "source layout")?;
    let crop_start = tick();
    let crop = view.crop(rect).map_err(|_| "crop")?;
    let crop_end = tick();
    row["live"] = resources();
    row["request"] = json!(request);
    row["frozen"] = json!(frozen);
    row["first"] = json!(if reverse { "right" } else { "left" });
    row["left"] = a.report();
    row["right"] = b.report();
    row["overlap"] = json!((a.blit_end.min(b.blit_end) - a.blit_start.max(b.blit_start)).max(0));
    row["blit_start"] = json!(a.blit_start.min(b.blit_start));
    row["blit_end"] = json!(a.blit_end.max(b.blit_end));
    row["detached"] = json!(a.detached.max(b.detached));
    row["crop_start"] = json!(crop_start);
    row["crop_end"] = json!(crop_end);
    row["source_bytes"] = json!(pixels.len());
    row["bad"] = json!(mismatches(&pixels, DESKTOP)?);
    let cleanup = tick();
    drop(pixels);
    let closed = tick();
    row["cleanup_start"] = json!(cleanup);
    row["cleanup_end"] = json!(closed);
    row["crop_bytes"] = json!(crop.view().bytes().len());
    row["crop_bad"] = json!(mismatches(crop.view().bytes(), CROP)?);
    if row["bad"] != 0 || row["crop_bad"] != 0 {
        return Err("RGB mismatch");
    }
    Ok(())
}

#[test]
#[ignore = "requires consented desktop_followup, dual 1080p and observe.covered()"]
fn compare() {
    assert!(std::env::var("KIRIZEN_FIXTURE").as_deref() == Ok("1"));
    let name = std::env::var("KIRIZEN_SPLIT_DESKTOP").expect("missing fixture desktop");
    assert!(name.strip_prefix("KirizenQA_").is_some_and(|id| {
        id.len() == 32
            && id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    }));
    guard(&name).unwrap();
    let _dpi = physical().unwrap();
    let source = windows::discover().expect("SDR topology");
    assert!(source.origin() == (-WIDTH, 0));
    assert!(source.layout() == Layout::packed(3840, 1080).unwrap());
    assert!(source.outputs().iter().map(|o| o.bounds).eq(BOUNDS));
    let mut freq = 0;
    // SAFETY: QPC frequency writes synchronously to one aligned i64.
    unsafe { assert_ne!(QueryPerformanceFrequency(&mut freq), 0) };
    for (block, paths) in ORDER.into_iter().enumerate() {
        for (index, path) in paths.into_iter().enumerate() {
            guard(&name).unwrap();
            assert!(windows::discover().as_ref() == Ok(&source));
            let mut row = json!({"seq":block*3+index, "block":block, "path":path, "freq":freq,
                                 "pid":std::process::id(), "status":"ok"});
            let result = if path == "span" {
                attempt(&mut row, Route::Production)
            } else {
                split(&name, &source, &mut row, path == "parallel", block % 2 == 1)
            };
            row["after"] = resources();
            if let Err(error) = result {
                row["status"] = json!("error");
                row["error"] = json!(error);
            }
            println!("ROW {row}");
            result.unwrap();
            guard(&name).unwrap();
            assert!(windows::discover().as_ref() == Ok(&source));
        }
    }
}
