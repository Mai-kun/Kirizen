//! Synthetic output trials. Use the fixture controller, never a user's clipboard.
#![cfg(all(windows, feature = "timing"))]

use kirizen::{
    clipboard, export,
    image::{ImageView, Layout, Rect},
};
use png::DeflateCompression as Compression;
use serde_json::json;
use std::{env, path::PathBuf, time::Instant};
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError},
    System::Threading::{
        GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources, GetProcessHandleCount,
    },
};

// Pattern, fixture width and height, source padding per row, repetitions.
const CASES: &[(&str, u32, u32, usize, u32)] = &[
    ("indexed", 17, 9, 12, 1),
    ("gradient", 319, 211, 8, 1),
    ("solid", 1024, 768, 0, 1),
    ("seam", 3840, 1080, 0, 1),
    ("entropy", 641, 479, 4, 3),
    ("indexed", 1920, 1080, 0, 5),
    ("indexed", 3840, 1080, 0, 5),
    ("indexed", 1, 1, 4, 1),
];

fn pixel(pattern: &str, x: u32, y: u32) -> [u8; 4] {
    let (r, g, b) = match pattern {
        "indexed" => (37 + (x >> 8) + 17 * (y >> 8), y, x),
        "gradient" => (x, y, x + y),
        "solid" => (203, 91, 17),
        "entropy" => {
            let mut v = (y << 16) + x + 1;
            v = (v ^ (v >> 16)).wrapping_mul(0x7feb_352d);
            v = (v ^ (v >> 15)).wrapping_mul(0x846c_a68b);
            v ^= v >> 16;
            (v >> 16, v >> 8, v)
        }
        _ => unreachable!(),
    };
    [b as u8, g as u8, r as u8, (x ^ y) as u8]
}

fn resources() -> [u32; 3] {
    let mut handles = 0;
    // SAFETY: Borrow the current process pseudo handle. The count output is
    // writable. Check the last error immediately when a GUI count is zero.
    unsafe {
        let process = GetCurrentProcess();
        assert_ne!(GetProcessHandleCount(process, &mut handles), 0);
        let count = |kind| {
            SetLastError(0);
            let n = GetGuiResources(process, kind);
            assert!(n != 0 || GetLastError() == 0);
            n
        };
        [handles, count(GR_GDIOBJECTS), count(GR_USEROBJECTS)]
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Output {
    Png,
    Clipboard,
    Prepare,
}

fn run(output: Output, once: bool) {
    assert_eq!(env::var("KIRIZEN_OUTPUT_FIXTURE").as_deref(), Ok("1"));
    let directory = match output {
        Output::Png => Some(PathBuf::from(env::var_os("KIRIZEN_OUTPUT_DIR").unwrap())),
        Output::Clipboard => {
            assert!(clipboard::isolated_test_station());
            None
        }
        Output::Prepare => None,
    };
    let modes = [
        ("fast", Compression::FdeflateUltraFast),
        ("balanced", Compression::Level(6)),
        ("level1", Compression::Level(1)),
    ];
    let mut seq = 0;
    for (case, &(name, w, h, padding, reps)) in CASES.iter().enumerate() {
        let (pattern, x0, y0) = if name == "seam" {
            ("indexed", 1701, 120)
        } else {
            (name, 0, 0)
        };
        let layout = Layout::new(w, h, w as usize * 4 + padding).unwrap();
        let mut bytes = vec![0xdb; layout.byte_len()];
        for (y, row) in bytes.chunks_exact_mut(layout.stride()).enumerate() {
            for (x, p) in row[..w as usize * 4]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .enumerate()
            {
                *p = pixel(pattern, x as u32, y as u32);
            }
        }
        let crop;
        let image = ImageView::new(layout, &bytes).unwrap();
        let view = if name == "seam" {
            crop = image
                .crop(Rect::new(x0, y0, x0 + 511, y0 + 241).unwrap())
                .unwrap();
            drop(bytes);
            crop.view()
        } else {
            image
        };
        let layout = view.layout();
        let (width, height) = (layout.width(), layout.height());
        for iteration in 0..reps {
            // Rotate the first encoder for each repetition and each new fixture.
            for slot in 0..if directory.is_some() { modes.len() } else { 1 } {
                let mut row = json!({
                    "seq":seq, "iteration":iteration, "pid":std::process::id(),
                    "pattern":pattern, "width":width, "height":height, "x0":x0, "y0":y0,
                    "source_bytes":layout.byte_len(), "stride":layout.stride(),
                });
                if let Some(dir) = &directory {
                    let (config, mode) = modes[(iteration as usize + case + slot) % modes.len()];
                    let file = format!("out-{case}-{iteration}-{config}.png");
                    let path = dir.join(&file);
                    row["kind"] = json!("png");
                    row["mode"] = json!(config);
                    row["file"] = json!(file);
                    row["before"] = json!(resources());
                    let start = Instant::now();
                    let result = export::save_png_timed(view, &path, mode);
                    row["total_ns"] = json!(start.elapsed().as_nanos());
                    row["after"] = json!(resources());
                    if result.is_err() {
                        println!("ROW {row}");
                    }
                    row["ns"] = json!(result.unwrap());
                    row["bytes"] = json!(path.metadata().unwrap().len());
                } else {
                    let prepare = output == Output::Prepare;
                    row["kind"] = json!(if prepare { "prepare" } else { "clipboard" });
                    row["file"] = json!(null);
                    row["before"] = json!(resources());
                    let start = Instant::now();
                    let result = if prepare {
                        clipboard::prepare_timed(view)
                    } else {
                        clipboard::publish_timed(view)
                    };
                    row["total_ns"] = json!(start.elapsed().as_nanos());
                    row["after"] = json!(resources());
                    if result.is_err() {
                        println!("ROW {row}");
                    }
                    row["ns"] = json!(result.unwrap());
                    if prepare {
                        row["ns"][1] = json!(null);
                    }
                    row["bytes"] = json!(40 + (width * 3).next_multiple_of(4) * height);
                }
                println!("ROW {row}");
                seq += 1;
            }
        }
        // Check the source, including X and padding, without a second full buffer.
        for (y, line) in view.bytes().chunks_exact(layout.stride()).enumerate() {
            let (rgbx, padding) = line.split_at(width as usize * 4);
            assert!(padding.iter().all(|&b| b == 0xdb));
            for (x, p) in rgbx.as_chunks::<4>().0.iter().enumerate() {
                assert_eq!(*p, pixel(pattern, x0 + x as u32, y0 + y as u32));
            }
        }
        if once {
            return;
        }
    }
}

#[test]
#[ignore = "requires a private synthetic output directory"]
fn png_series() {
    run(Output::Png, false);
}

#[test]
#[ignore = "requires an isolated clipboard station"]
fn clipboard_series() {
    run(Output::Clipboard, false);
}

#[test]
#[ignore = "requires an isolated clipboard station"]
fn clipboard_once() {
    run(Output::Clipboard, true);
}

#[test]
#[ignore = "requires an isolated clipboard station"]
fn clipboard_policy_readback() {
    use windows_sys::Win32::System::{
        DataExchange::{
            CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
            RegisterClipboardFormatW,
        },
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
    };
    use windows_sys::w;

    struct Reader;
    impl Reader {
        fn open() -> Self {
            assert_eq!(env::var("KIRIZEN_OUTPUT_FIXTURE").as_deref(), Ok("1"));
            assert!(clipboard::isolated_test_station());
            // SAFETY: Read only on the private station. No owner window is needed.
            assert_ne!(unsafe { OpenClipboard(std::ptr::null_mut()) }, 0);
            Self
        }

        fn bytes<const N: usize>(&self, id: u32) -> [u8; N] {
            let mut raw = [0; N];
            // SAFETY: The same thread keeps the fixture clipboard open. These
            // immediate formats use system-owned global blocks. Check capacity,
            // copy without modifying them and release only the temporary lock.
            unsafe {
                let block = GetClipboardData(id);
                assert!(!block.is_null() && GlobalSize(block) >= N);
                let ptr = GlobalLock(block);
                assert!(!ptr.is_null());
                std::ptr::copy_nonoverlapping(ptr.cast(), raw.as_mut_ptr(), N);
                SetLastError(0);
                assert!(GlobalUnlock(block) != 0 || GetLastError() == 0);
            }
            raw
        }
    }

    impl Drop for Reader {
        fn drop(&mut self) {
            // SAFETY: One close for each successful open, on the fixture thread.
            let closed = unsafe { CloseClipboard() };
            if !std::thread::panicking() {
                assert_ne!(closed, 0);
            }
        }
    }

    assert_eq!(env::var("KIRIZEN_OUTPUT_FIXTURE").as_deref(), Ok("1"));
    assert!(clipboard::isolated_test_station());
    // SAFETY: Only constant, nul-terminated UTF-16 names are registered.
    let ids = [
        w!("ExcludeClipboardContentFromMonitorProcessing"),
        w!("CanIncludeInClipboardHistory"),
        w!("CanUploadToCloudClipboard"),
    ]
    .map(|name| unsafe { RegisterClipboardFormatW(name) });
    assert!(!ids.contains(&0));
    // SAFETY: this is a static, nul-terminated UTF-16 name.
    let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    assert_ne!(png, 0);
    let available = || {
        // SAFETY: Registration succeeded. Inspect only the isolated fixture.
        ids.map(|id| unsafe { IsClipboardFormatAvailable(id) != 0 })
    };
    let pixels = [12, 34, 56, 0, 1, 2, 3, 255];
    let view = ImageView::bgra(Layout::packed(2, 1).unwrap(), &pixels).unwrap();
    for (history, cloud) in [(true, false), (false, true), (true, true), (false, false)] {
        clipboard::publish_with_policy(view, history, cloud).unwrap();
        let reader = Reader::open();
        if history || cloud {
            assert_eq!(available(), [false, true, true]);
            assert_eq!(reader.bytes::<4>(ids[1]), u32::from(history).to_le_bytes());
            assert_eq!(reader.bytes::<4>(ids[2]), u32::from(cloud).to_le_bytes());
        } else {
            assert_eq!(available(), [true, false, false]);
        }
        let dib = reader.bytes::<48>(8);
        assert_eq!(reader.bytes::<8>(png), *b"\x89PNG\r\n\x1a\n");
        assert_eq!(
            &dib[..16],
            &[40, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 24, 0]
        );
        assert_eq!(&dib[40..], &[255, 255, 255, 1, 2, 3, 0, 0]);
    }
    clipboard::publish_text("K").unwrap();
    let reader = Reader::open();
    assert_eq!(available(), [true, false, false]);
    // SAFETY: only inspect formats on the open private fixture.
    assert_eq!(unsafe { IsClipboardFormatAvailable(png) }, 0);
    assert_eq!(reader.bytes::<4>(13), [b'K', 0, 0, 0]);
}

#[test]
#[ignore = "preparation only, no clipboard access"]
fn clipboard_prepare() {
    run(Output::Prepare, false);
}
