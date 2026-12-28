//! Run only under the verified dual-monitor fixture. No desktop data leaves this test.
#![cfg(all(windows, feature = "timing"))]

use kirizen::{
    image::{Layout, Rect},
    windows,
};
use serde_json::{Value, json};
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError},
    System::{
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        Threading::{GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources, GetProcessHandleCount},
    },
    UI::HiDpi::{
        DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        SetThreadDpiAwarenessContext,
    },
};

// Compile the original direct-DIB control unchanged, without its worker or overlay.
#[path = "../experiments/region/src/image.rs"]
mod baseline;
#[path = "../experiments/graphics/src/split_gdi.rs"]
mod split_gdi;
type Fail = &'static str;

fn tick() -> i64 {
    let mut t = 0;
    // SAFETY: QPC writes to a live, aligned i64.
    unsafe { assert_ne!(QueryPerformanceCounter(&mut t), 0) };
    t
}

fn resources() -> Value {
    let mut handles = 0;
    // SAFETY: current-process pseudo handle needs no close. The out parameter
    // is writable. Disambiguate zero GDI objects from a diagnostic error.
    unsafe {
        let process = GetCurrentProcess();
        assert_ne!(GetProcessHandleCount(process, &mut handles), 0);
        SetLastError(0);
        let gdi = GetGuiResources(process, GR_GDIOBJECTS);
        assert!(gdi != 0 || GetLastError() == 0);
        json!({"gdi":gdi, "handles":handles})
    }
}

struct RestoreDpi(DPI_AWARENESS_CONTEXT);
impl Drop for RestoreDpi {
    fn drop(&mut self) {
        // SAFETY: restore the previous context on the same thread, even on failure.
        let result = unsafe { SetThreadDpiAwarenessContext(self.0) };
        assert!(!result.is_null() || std::thread::panicking());
    }
}

// The crop spans both outputs, the seam at x=1920, and the complete layered window.
const DESKTOP: [u32; 4] = [0, 0, 3840, 1080];
const CROP: [u32; 4] = [400, 130, 2200, 710];

fn mismatches(bytes: &[u8], [l, t, r, b]: [u32; 4]) -> Result<usize, Fail> {
    let width = (r - l) as usize;
    if bytes.len() != width * (b - t) as usize * 4 {
        return Err("wrong storage extent");
    }
    let mut bad = 0;
    for (y, row) in (t..b).zip(bytes.chunks_exact(width * 4)) {
        for (x, pixel) in (l..r).zip(row.as_chunks::<4>().0) {
            let (i, j, index) = if (450..770).contains(&x) && (180..340).contains(&y) {
                (x - 450, y - 180, 84)
            } else {
                (x, y, 37)
            };
            let red = index + (i >> 8) + 17 * (j >> 8);
            bad += usize::from(pixel[..3] != [i as u8, j as u8, red as u8]);
        }
    }
    Ok(bad)
}

enum Route {
    Production,
    Baseline,
    CompareRop { layered: bool },
}

fn attempt(row: &mut Value, route: Route) -> Result<(), Fail> {
    let [l, t, r, b] = CROP;
    let rect = Rect::new(l, t, r, b).unwrap();
    let layout = Layout::packed(3840, 1080).unwrap();
    // Also protect the historical control, which lacks native SDR eligibility checks.
    let source = windows::discover().map_err(|_| "fixture eligibility")?;
    let mut bounds: Vec<_> = source
        .outputs()
        .iter()
        .map(|output| output.bounds)
        .collect();
    bounds.sort_unstable();
    if source.origin() != (-1920, 0)
        || source.layout() != layout
        || bounds != [[-1920, 0, 0, 1080], [0, 0, 1920, 1080]]
    {
        return Err("fixture geometry");
    }
    row["before"] = resources();
    let mut log = json!({});
    let (frozen, crop_start, crop_end, cleanup_start, cleanup_end);
    let request = tick();
    if matches!(route, Route::Production) {
        let image = windows::capture().map_err(|_| "production capture")?;
        frozen = tick();
        let [start, blit, end, detached] = image.timings();
        if image.source() != &source || image.view().layout() != layout {
            return Err("changed source");
        }
        crop_start = tick();
        let crop = image.view().crop(rect).map_err(|_| "production crop")?;
        crop_end = tick();
        row["live"] = resources();
        row["source_bytes"] = json!(image.view().bytes().len());
        row["bad"] = json!(mismatches(image.view().bytes(), DESKTOP)?);
        cleanup_start = tick();
        image.close().map_err(|_| "production close")?;
        cleanup_end = tick();
        // Verify the independent crop after releasing the native source.
        if crop.view().layout() != Layout::packed(r - l, b - t).unwrap() {
            return Err("crop layout");
        }
        row["crop_bytes"] = json!(crop.view().bytes().len());
        row["crop_bad"] = json!(mismatches(crop.view().bytes(), CROP)?);
        row["gdi_start"] = json!(start);
        row["blit_start"] = json!(blit);
        row["blit_end"] = json!(end);
        row["detached"] = json!(detached);
    } else {
        let desktop = baseline::discover()?;
        if (desktop.x, desktop.y, desktop.w, desktop.h) != (-1920, 0, 3840, 1080) {
            return Err("changed control source");
        }
        // Compare the same direct-DIB control with only CAPTUREBLT toggled.
        // Never retry on a capture failure or alter the application route.
        let layered = !matches!(route, Route::CompareRop { layered: false });
        let image = baseline::capture(&desktop, false, layered, &mut log)?;
        frozen = tick();
        crop_start = tick();
        let crop = baseline::crop(&desktop, &image, CROP.map(|i| i as i32))?;
        crop_end = tick();
        row["live"] = resources();
        row["source_bytes"] = json!(image.pixels().len());
        row["bad"] = json!(mismatches(image.pixels(), DESKTOP)?);
        cleanup_start = tick();
        drop(image);
        cleanup_end = tick();
        row["crop_bytes"] = json!(crop.len());
        row["crop_bad"] = json!(mismatches(&crop, CROP)?);
        row["gdi_start"] = log["capture_start"].take();
        row["blit_start"] = log["blit_start"].take();
        row["blit_end"] = log["blit_end"].take();
        if matches!(route, Route::CompareRop { .. }) {
            row["flush"] = log["flush"].take();
            if windows::discover().as_ref() != Ok(&source) {
                return Err("display configuration changed");
            }
        }
        row["detached"] = Value::Null;
    }
    row["request"] = json!(request);
    row["frozen"] = json!(frozen);
    row["crop_start"] = json!(crop_start);
    row["crop_end"] = json!(crop_end);
    row["cleanup_start"] = json!(cleanup_start);
    row["cleanup_end"] = json!(cleanup_end);
    if row["bad"] != 0 || row["crop_bad"] != 0 {
        return Err("source or crop RGB mismatch");
    }
    Ok(())
}

#[test]
#[ignore = "requires a verified full-desktop synthetic layered fixture"]
fn native_sdr() {
    compare(false);
}

#[test]
#[ignore = "requires a verified full-desktop synthetic layered fixture"]
fn compare_rop() {
    compare(true);
}

fn compare(rop: bool) {
    assert!(std::env::var("KIRIZEN_FIXTURE").as_deref() == Ok("1"));
    let mut freq = 0;
    // SAFETY: writable frequency output. PMv2 is a valid thread context and
    // the previous non-null context is restored at the end of this function.
    let previous = unsafe {
        assert_ne!(QueryPerformanceFrequency(&mut freq), 0);
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
    };
    assert!(!previous.is_null());
    let _restore = RestoreDpi(previous);
    for seq in 0..48 {
        let pair = seq / 2;
        let (path, route) = match (rop, seq % 2 != pair % 2) {
            (false, false) => ("baseline", Route::Baseline),
            (false, true) => ("production", Route::Production),
            (true, false) => ("captureblt", Route::CompareRop { layered: true }),
            (true, true) => ("srccopy", Route::CompareRop { layered: false }),
        };
        let mut row = json!({"seq":seq, "pair":pair, "path":path, "freq":freq,
                             "pid":std::process::id(), "status":"ok"});
        let outcome = attempt(&mut row, route);
        row["after"] = resources();
        if let Err(message) = outcome {
            row["status"] = json!("error");
            row["error"] = json!(message);
        }
        println!("ROW {row}");
        outcome.unwrap();
    }
}
