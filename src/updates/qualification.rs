//! Generates an isolated release with a throwaway test key. The replacement
//! binaries are inert byte fixtures. The helper is an actual copied test image.
use super::*;
use std::{fs, process::Command};

#[cfg(windows)]
#[test]
fn settings_parent() {
    let root = root().unwrap();
    if std::env::current_exe().unwrap().file_name().unwrap() != "kirizen-settings.exe" {
        return;
    }
    assert!(lease());
    let read = |name: &str| fs::read(root.join(name)).unwrap();
    super::super::helper::spawn(
        &read("update.json"),
        &read("update.json.sig"),
        &read("package"),
        false,
    )
    .unwrap();
}

#[test]
fn signed_upgrade() {
    use signature::KeyPair;
    let root = std::env::temp_dir().join(format!("Kirizen Тест {}", std::process::id()));
    fs::create_dir(&root).unwrap();
    // Build both reference formats with a separate writer.
    let script = r#"from pathlib import Path
import sys
sys.path.insert(0,'packaging')
from test_update import make_release
from manifest132 import create
import rehearse_update as recipes
from unittest.mock import patch
base=Path(sys.argv[1])
with patch.object(recipes,'NATIVE',recipes.NATIVE-{'kirizen-recorder'}):
    files=make_release(base/'release','0.2.0')
create(base/'release','0.2.0',['stills' if k=='native' else k for k in files],'Test only')
(base/'package').write_bytes(files['portable' if sys.platform=='win32' else 'native'].read_bytes())
(base/'update.json').write_bytes((base/'release/update.json').read_bytes())"#;
    assert!(
        Command::new(if cfg!(windows) { "python" } else { "python3" })
            .args(["-B", "-c", script])
            .arg(&root)
            .status()
            .unwrap()
            .success()
    );
    let doc = signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let signer = signature::Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap();
    let key = signer.public_key().as_ref();
    let read = |name: &str| fs::read(root.join(name)).unwrap();
    let raw = read("update.json");
    let sig = signer.sign(&raw);
    fs::write(root.join("fixture.pub"), key).unwrap();
    fs::write(root.join("update.json.sig"), sig.as_ref()).unwrap();
    let stamp = now().unwrap();
    assert!(authenticate(&raw, sig.as_ref(), &SPKI[12..], stamp).is_err());
    assert!(authenticate(&raw, sig.as_ref(), key, stamp + 181 * 86400).is_err());
    assert!(authenticate(&raw[1..], sig.as_ref(), key, stamp).is_err());
    let offer = authenticate(&raw, sig.as_ref(), key, stamp).unwrap();
    let bytes = read("package");
    assert!(offer.install(&root, &bytes[1..]).is_err());
    let new = archive::unpack(&bytes, MEMBERS, offer.name.strip_suffix(".tar.xz")).unwrap();
    for &file in MEMBERS {
        fs::write(
            root.join(file),
            if file == "kirizen.portable" {
                ""
            } else {
                "old"
            },
        )
        .unwrap();
    }
    fs::write(root.join("settings.ini"), "keep").unwrap();
    let shared = lock(&root, false).unwrap();
    assert!(lock(&root, true).is_err());
    drop(shared);
    #[cfg(windows)]
    {
        let copy = root.join("kirizen-settings.exe");
        fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        assert!(
            Command::new(&copy)
                .args([
                    "--exact",
                    "updates::delivery::qualification::settings_parent"
                ])
                .status()
                .unwrap()
                .success()
        );
        for _ in 0..200 {
            if fs::read(&copy).is_ok_and(|v| v == new[new.len() - 2].1)
                && lock(&root, false).is_ok()
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    #[cfg(not(windows))]
    offer.install(&root, &bytes).unwrap();
    for (name, data) in new {
        assert!(read(name) == data, "wrong member {name}");
    }
    assert_eq!(read("settings.ini"), b"keep");
    // The Windows helper releases its lease before the loader unmaps its
    // executable. Only retry cleanup of this disposable fixture.
    #[cfg(windows)]
    for _ in 0..50 {
        match fs::remove_dir_all(&root) {
            Ok(()) => return,
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 145)) => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => panic!("fixture cleanup: {e}"),
        }
    }
    fs::remove_dir_all(root).unwrap();
}
