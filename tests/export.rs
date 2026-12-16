#![cfg(windows)]

use kirizen::{
    export::{ExportError, save_png},
    image::{ImageView, Layout},
};
use std::{fs, path::Path, sync::Barrier};

fn pixel() -> ImageView<'static> {
    ImageView::new(Layout::packed(1, 1).unwrap(), &[11, 22, 33, 44]).unwrap()
}

#[test]
fn rejects_aliases_devices_and_nonlocal_paths() {
    for path in [
        "",
        "relative.png",
        r"C:name.png",
        r"\\server\share\x.png",
        r"\\?\C:\x.png",
        r"\\.\C:\x.png",
        r"C:\folder\..\x.png",
        r"C:\folder.\x.png",
        r"C:\folder \x.png",
        r"C:\x:stream.png",
        r"C:\NUL.png",
        r"C:\con .png",
        r"C:\LPT¹.png",
        r"C:\COM1.png",
        r"C:\x.png.",
        r"C:\x.png ",
        r"C:\x.png\",
        "C:\\nul\0.png",
        r"C:\x.bmp",
    ] {
        assert!(matches!(
            save_png(pixel(), Path::new(path)),
            Err(ExportError::InvalidPath)
        ));
    }
}

#[test]
fn existing_missing_unicode_and_racing_publications() {
    let dir = std::env::temp_dir().join(format!("kirizen-export-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dest = dir.join("画像-é-снимок.PNG");
    let missing = dir.join("missing");
    assert!(
        matches!(save_png(pixel(), &missing.join("x.png")), Err(ExportError::Create(e)) if e.kind()==std::io::ErrorKind::NotFound)
    );
    assert!(!missing.exists());
    let gate = Barrier::new(2);
    let results = std::thread::scope(|s| {
        let attempt = || {
            gate.wait();
            save_png(pixel(), &dest)
        };
        let first = s.spawn(attempt);
        let second = attempt();
        [first.join().unwrap(), second]
    });
    assert_eq!(
        results.iter().filter(|r| r.is_ok()).count(),
        1,
        "{results:?}"
    );
    let saved = fs::read(&dest).unwrap();
    assert!(!saved.is_empty());
    assert!(matches!(
        save_png(pixel(), &dest),
        Err(ExportError::AlreadyExists)
    ));
    assert_eq!(fs::read(&dest).unwrap(), saved);
    fs::remove_file(&dest).unwrap();
    // Removing only the empty directory also proves there are no temp files.
    fs::remove_dir(&dir).unwrap();
}
