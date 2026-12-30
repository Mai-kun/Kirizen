//! Independent, on-demand recording process. Ordinary screenshot entry points
//! never import this binary's codec, DXGI or WASAPI modules.
#![windows_subsystem = "windows"]
#![deny(unsafe_op_in_unsafe_fn)]
#[path = "../record/animation.rs"]
mod animation;
#[path = "../record/audio.rs"]
mod audio;
#[path = "../record/delivery.rs"]
#[cfg_attr(all(test, feature = "timing"), allow(dead_code))]
mod delivery;
#[path = "../record/desktop.rs"]
mod desktop;
#[path = "../record/engine.rs"]
mod engine;
#[path = "../record/file.rs"]
mod file;
#[cfg(all(test, feature = "timing"))]
#[path = "../record/loop_fixture.rs"]
mod loop_fixture;
#[path = "../record/mp4.rs"]
mod mp4;
#[path = "../notification.rs"]
#[allow(dead_code)]
mod notification;
#[path = "../record/prefs.rs"]
mod prefs;
#[path = "../record/request.rs"]
mod request;
#[path = "../record/select.rs"]
mod select;
#[path = "../record/ui.rs"]
mod ui;

use kirizen::locale::{error, set_language, tr};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
        UI::HiDpi::*,
    },
    core::w,
};

fn main() {
    if !kirizen::updates::lease() {
        return;
    }
    // SAFETY: set once, before creating any windows or acquisition threads.
    if unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } == 0 {
        error("Kirizen · DPI");
        return;
    }
    let settings = kirizen::config::load().unwrap_or_default();
    set_language(settings.language);
    if !cfg!(test)
        && std::env::args_os()
            .skip(1)
            .eq([std::ffi::OsStr::new("--cleanup-recordings")])
    {
        if !delivery::uninstall() {
            std::process::exit(1);
        }
        return;
    }
    // Test harness arguments do not describe an interactive capture.
    let request = if cfg!(test) {
        None
    } else {
        let Ok(request) = request::command() else {
            error(tr((
                "Invalid recording options. Select the area again.",
                "Недопустимые параметры записи. Выберите область заново.",
            )));
            return;
        };
        request
    };
    // SAFETY: unowned active-session marker. No mutex wait or release.
    let (handle, exists) = unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, w!("Local\\Kirizen.Recorder.1"));
        (h, GetLastError() == ERROR_ALREADY_EXISTS)
    };
    if handle.is_null() || exists {
        error(tr((
            "Check the existing recorder window.",
            "Проверьте открытое окно записи.",
        )));
        return;
    }
    // SAFETY: successful create returns a private handle. Keep the guard
    // through every error, but a completed save toast need not block reentry.
    let mut instance = Some(unsafe { OwnedHandle::from_raw_handle(handle) });
    if !cfg!(test) {
        delivery::cleanup();
    }
    if let Err(e) = ui::run(settings, request, &mut instance) {
        error(&e)
    }
}

#[cfg(test)]
#[test]
#[ignore = "explicit local synthetic source and fresh output path"]
fn synthetic_recording() {
    use engine::{Control, Plan};
    use std::{sync::Arc, time::Instant};
    let _apt = engine::Apartment::start().unwrap();
    let cfg = std::env::var("KIRIZEN_SAMPLE").unwrap();
    let args: Vec<_> = cfg.split(',').collect();
    let value = |i: usize| args[i].parse::<u32>().unwrap();
    let (width, height, fps, seconds) = (value(0), value(1), value(2), value(3));
    let path = std::path::PathBuf::from(std::env::var_os("KIRIZEN_RECORD_PATH").unwrap());
    let gif = path.extension().unwrap() == "gif";
    let desktop = kirizen::windows::discover().unwrap();
    let pattern = args[4] != "fixture";
    // Test-only controlled playback can be paired with the covered desktop.
    let live_pair = !pattern && args.contains(&"loopback");
    // Keep an otherwise equivalent non-instrumented motion control. It
    // must use the exact same pre-encode privacy oracle as the timed run.
    if !cfg!(feature = "timing") {
        assert!(!pattern && !live_pair && args.contains(&"full") && args.contains(&"moving8"));
    }
    println!("timing_counters={}", cfg!(feature = "timing"));
    let pair = args[4] == "dual";
    #[cfg(feature = "timing")]
    if !pair {
        println!(
            "endpoints {:?} {:?}",
            audio::devices(false).map(|d| d.len()),
            audio::devices(true).map(|d| d.len())
        );
    }
    let single_input = args[4] == "mic-fixture";
    assert!(!(pair || single_input) || !gif);
    assert!(!live_pair || (!gif && seconds <= 60));
    // The fixture option has a mandatory pixel oracle before encoding every frame.
    let (x, y) = if pattern { (0, 0) } else { desktop.origin() };
    let p = Plan {
        desktop,
        rect: [x, y, x + width as i32, y + height as i32],
        cursor: !pattern && args.contains(&"cursor"),
        width,
        height,
        fps,
        bitrate: 8_000_000,
        hardware: args[5] == "auto",
        system: if gif || single_input || args[4] == "no-audio" || (!pattern && !live_pair) {
            None
        } else if pair && args.contains(&"half-system") {
            Some((String::new(), 50))
        } else {
            Some((String::new(), 100))
        },
        mic: (pair || single_input).then(|| {
            (
                String::new(),
                if args.contains(&"half-input") {
                    50
                } else {
                    100
                },
            )
        }),
        gif,
        palette: false,
        seconds,
        path,
        #[cfg(feature = "timing")]
        pattern,
        check_scene: !pattern,
    };
    let c = Arc::new(Control::default());
    let paused = args.contains(&"pause").then(|| {
        let pause = c.clone();
        std::thread::spawn(move || {
            let deadline = Instant::now() + std::time::Duration::from_secs(8);
            while pause.millis.load(std::sync::atomic::Ordering::Relaxed) < 500
                && Instant::now() < deadline
            {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            pause
                .mode
                .store(engine::PAUSE, std::sync::atomic::Ordering::Relaxed);
            let deadline = Instant::now() + std::time::Duration::from_secs(3);
            while pause.mode.load(std::sync::atomic::Ordering::Relaxed) != engine::PAUSED {
                if Instant::now() >= deadline {
                    pause
                        .mode
                        .store(engine::STOP, std::sync::atomic::Ordering::Relaxed);
                    return false;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let at = pause.millis.load(std::sync::atomic::Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(500));
            let stopped = pause.millis.load(std::sync::atomic::Ordering::Relaxed) == at;
            println!("pause_ack_ms={at} frozen={stopped}");
            pause.mode.store(0, std::sync::atomic::Ordering::Relaxed);
            stopped
        })
    });
    let now = Instant::now();
    #[cfg(feature = "timing")]
    if pair && args.contains(&"invalidated") {
        let path = p.path.clone();
        let err = engine::run(p, c).expect_err("device failure published");
        assert_eq!(err, audio::simulated_removal());
        assert!(!path.exists());
        println!("vetoed removed device: {err}");
        return;
    }
    if args[4] == "silent" || (args[4] == "dual" && args.contains(&"lost")) {
        let path = p.path.clone();
        let err = engine::run(p, c.clone()).expect_err("silent AAC was published");
        assert_eq!(c.publish.load(std::sync::atomic::Ordering::Relaxed), 3);
        assert!(!path.exists());
        println!("vetoed silent fixture: {err}");
        return;
    }
    let drop_fixture = args.contains(&"sandbox-drop");
    if drop_fixture {
        assert_eq!(cfg, "320,240,30,4,dual,software,pause,sandbox-drop");
        assert_eq!(std::env::var("KIRIZEN_GUEST_QA").unwrap(), "sandbox-v1");
        assert_eq!(std::env::var("USERNAME").unwrap(), "WDAGUtilityAccount");
        assert_eq!(
            std::fs::read(r"C:\KirizenQA\guest.ok").unwrap(),
            b"sandbox-v1"
        );
        assert_eq!(p.path, std::path::Path::new(r"C:\KirizenQA\dual.mp4"));
    }
    let stats = engine::run(p, c.clone()).unwrap();
    if pair {
        assert!(stats.packets.iter().all(|n| *n > 0));
        assert!(
            stats
                .source_peaks
                .iter()
                .all(|level| (32..=600).contains(level))
        );
        assert!(stats.warning.is_none());
    }
    if args[4] == "quiet" {
        assert!(stats.warning.is_some());
    }
    if let Some(task) = paused {
        assert!(task.join().unwrap());
    }
    if drop_fixture {
        let path = std::path::Path::new(r"C:\KirizenQA\dual.mp4");
        let (_parents, file) = delivery::pin(path, &c.recovery).unwrap();
        delivery::copy(path, &file).unwrap();
    }
    println!("elapsed_ms={} {:?}", now.elapsed().as_millis(), stats);
}

#[cfg(all(test, feature = "timing"))]
#[test]
#[ignore = "temporary desktop with covered synthetic GIF source"]
fn recorder_controls() {
    assert!(std::env::var_os("KIRIZEN_RECORD_PATH").is_some());
    assert_eq!(
        std::env::var("KIRIZEN_SAMPLE").unwrap(),
        "480,272,10,10,fixture,auto"
    );
    main();
}

#[cfg(test)]
#[test]
#[ignore = "private non-input desktop, visual status fixture only"]
fn strip_gallery() {
    assert!(matches!(
        std::env::var("KIRIZEN_STRIP_GALLERY").as_deref(),
        Ok("paused" | "recording" | "receipt" | "compact" | "adaptive")
    ));
    main();
}
