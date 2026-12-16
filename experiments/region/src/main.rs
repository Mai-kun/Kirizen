#![windows_subsystem = "windows"]
mod image;
mod overlay;

use serde_json::{Value, json};
use std::process::ExitCode;
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::{Performance::QueryPerformanceCounter, Threading::CreateMutexW},
        UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
    },
    core::w,
};

type Fail = &'static str;

fn tick() -> i64 {
    let mut stamp = 0;
    // SAFETY: local aligned storage, available on all target Windows versions.
    unsafe {
        QueryPerformanceCounter(&mut stamp);
    }
    stamp
}

struct Session(HANDLE);
impl Session {
    fn open() -> Result<Self, Fail> {
        // SAFETY: fixed session-local name, default security, no ownership wait.
        // Every live handle pins the name until all request resources are dropped.
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, w!("Local\\KirizenRegionExperiment_v1"));
            let err = GetLastError();
            if handle.is_null() {
                return Err("mutex");
            }
            let session = Self(handle);
            if err == ERROR_ALREADY_EXISTS {
                return Err("busy");
            }
            Ok(session)
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: successful CreateMutexW, sole owner of this handle.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

// Probe-only oracle runs after interaction. Emit mismatch counts, never pixel values.
fn mismatches(pixels: &[u8], rect: [i32; 4], index: u8, layer: bool) -> usize {
    let [l, t, r, b] = rect;
    let mut bad = 0;
    let mut data = pixels.as_chunks::<4>().0.iter();
    for y in t..b {
        for x in l..r {
            let (i, j, k) = if layer && (450..770).contains(&x) && (180..340).contains(&y) {
                (x - 450, y - 180, index.wrapping_add(47))
            } else {
                (x, y, index)
            };
            let red = k.wrapping_add(((i >> 8) + 17 * (j >> 8)) as u8);
            if data
                .next()
                .is_none_or(|p| p[..3] != [i as u8, j as u8, red])
            {
                bad += 1;
            }
        }
    }
    bad + data.count() + pixels.len() % 4
}

fn execute(log: &mut Value, args: &[String]) -> Result<(), Fail> {
    let probe = args.first().is_some_and(|s| s == "--probe");
    if !args.is_empty()
        && (!probe
            || args[1..]
                .iter()
                .any(|a| !matches!(a.as_str(), "--baseline" | "--copy" | "--plain" | "--layer")))
    {
        return Err("arguments");
    }
    let has = |name: &str| args.iter().any(|a| a == name);
    let baseline = has("--baseline");
    let _session = Session::open()?;
    // SAFETY: set only this process's DPI context, before any UI or geometry calls.
    if unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } == 0 {
        return Err("dpi");
    }
    log["discovery"] = json!(tick());
    let d = image::discover()?;
    log["discovered"] = json!(tick());
    log["bounds"] = json!([d.x, d.y, d.w, d.h]);
    let frame = image::capture(&d, baseline || has("--copy"), !has("--plain"), log)?;
    let selection = overlay::select(&d, &frame, baseline, log)?;
    let output = if let Some(rect) = selection {
        if image::discover()? != d {
            return Err("changed");
        }
        let result = image::crop(&d, &frame, rect)?;
        log["crop"] = json!(tick());
        log["rect"] = json!(rect);
        log["bytes"] = json!(result.len());
        Some((rect, result))
    } else {
        None
    };
    if probe {
        // Synthetic scene index bounded to one byte. Never emit a source byte.
        let index = frame.pixels()[2];
        let layer = has("--layer");
        log["bad"] = json!(mismatches(frame.pixels(), [0, 0, d.w, d.h], index, layer));
        if let Some((rect, bytes)) = output {
            log["crop_bad"] = json!(mismatches(&bytes, rect, index, layer));
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let main = tick();
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mut log = json!({"event":"result","pid":std::process::id(),"main":main});
    let status = execute(&mut log, &args);
    log["cleanup"] = json!(tick());
    if let Err(error) = status {
        log["error"] = json!(error);
    }
    if args.first().is_some_and(|s| s == "--probe") {
        use windows_sys::Win32::{
            Foundation::FILETIME,
            System::Threading::{GetCurrentProcess, GetProcessTimes},
        };
        let mut times = [FILETIME::default(); 4];
        let [created, exit, kernel, user] = &mut times;
        // SAFETY: pseudo-handle for this process and four distinct writable outputs.
        if unsafe { GetProcessTimes(GetCurrentProcess(), created, exit, kernel, user) } != 0 {
            log["created"] =
                json!((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime));
        }
        println!("{log}");
    }
    match status {
        Ok(()) => ExitCode::SUCCESS,
        Err("busy") => ExitCode::from(2),
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_offset_and_layer() {
        assert_eq!(
            mismatches(&[0, 0, 20, 0], [256, 256, 257, 257], 2, false),
            0
        );
        assert_eq!(
            mismatches(&[0, 0, 49, 255], [450, 180, 451, 181], 2, true),
            0
        );
        assert_eq!(mismatches(&[255; 4], [0, 0, 1, 1], 2, false), 1);
    }
}
