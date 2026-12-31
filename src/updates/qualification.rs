//! Generates an isolated release with a throwaway test key. The replacement
//! binaries are inert byte fixtures. The helper is an actual copied test image.
use super::*;
use std::{fs, process::Command};

#[cfg(windows)]
fn run(ru: bool, mode: u8) -> Result<String, ()> {
    // The portable fixture has its own disposable profile and test key.
    run_with_channel(ru, mode, true)
}

#[cfg(windows)]
#[test]
fn settings_parent() {
    let root = root().unwrap();
    if std::env::current_exe().unwrap().file_name().unwrap() != "kirizen-settings.exe" {
        return;
    }
    if journal::pending(&root).unwrap() {
        assert!(!lease());
        return;
    }
    assert!(lease());
    if root.join("kirizen.installed").is_file() {
        return installed_bridge(&root);
    }
    for policy in [0, 1] {
        assert!(run(false, policy).unwrap().starts_with('+'));
        assert!(READY.lock().unwrap().is_none());
        assert!(run(false, 3).unwrap().starts_with("Update verified"));
        assert!(!READY.lock().unwrap().as_ref().unwrap().auto);
        discard();
    }
    // Even when Settings closes before discovery ends, a successful
    // unattended download must not trigger the modal notice path.
    assert!(run(false, 2).unwrap().is_empty());
    assert!(READY.lock().unwrap().as_ref().unwrap().auto);
    discard();
    // Policy changes below require the copied portable image.
    if let Some(policy) = std::env::var_os("KZ_PORTABLE_POLICY") {
        use crate::config::{self, Settings};
        assert!(root.join("kirizen.portable").is_file());
        assert_eq!(config::path().unwrap(), root.join("settings.ini"));
        let current = config::load().unwrap();
        let next = Settings {
            onboarded: true,
            early_access: true,
            updates: policy.to_str().unwrap().parse().unwrap(),
            ..current.clone()
        };
        config::save(&current, &next).unwrap();
        if next.updates == 2 {
            // Revoke between staging and Settings close. No handoff even
            // though the previous verified package is still in memory.
            assert!(run(false, 2).unwrap().is_empty());
            config::save(&next, &current).unwrap();
            commit().unwrap();
            assert!(READY.lock().unwrap().is_none());
            assert!(!journal::pending(&root).unwrap());
            config::save(&current, &next).unwrap();
            assert!(run(false, 2).unwrap().is_empty());
        } else {
            assert_eq!(next.updates, 1);
            assert!(run(false, 1).unwrap().starts_with('+'));
            assert!(READY.lock().unwrap().is_none());
            assert!(run(false, 3).unwrap().starts_with("Update verified"));
        }
        fs::copy(config::path().unwrap(), root.join("expected.ini")).unwrap();
        commit().unwrap();
        return;
    }
    assert!(run(false, 0).unwrap().starts_with('+'));
    run(false, 3).unwrap();
    commit().unwrap();
}

// Only this copied test binary exercises old signed Setup transactions.
// The production manual download never enters the helper or stages bytes.
#[cfg(windows)]
fn installed_bridge(root: &Path) {
    let read = |name| fs::read(root.join(name)).unwrap();
    let meta = read("update.json");
    let sig = read("update.json.sig");
    let bytes = read("package");
    let release = authenticate_for(
        &meta,
        &sig,
        &read("fixture.pub"),
        now().unwrap(),
        SINGLE,
        false,
    )
    .unwrap();
    release.verify(&bytes).unwrap();
    {
        let intent = journal::Intent {
            meta: &meta,
            sig: &sig,
            bytes: &bytes,
        };
        // First refusal comes from the active shared lease. The second
        // checks Inno's independent busy check while this Settings image
        // is still mapped but no longer holds the shared lock.
        assert!(lock(root, true).is_err());
        assert!(!journal::pending(root).unwrap());
        LEASE.lock().unwrap().take();
        let exclusive = lock(root, true).unwrap();
        let before = journal::snapshot(root).unwrap();
        assert!(intent.complete(root, false).is_err());
        assert_eq!(
            super::super::installed::EXIT.load(std::sync::atomic::Ordering::Acquire),
            7
        );
        assert_eq!(journal::snapshot(root).unwrap(), before);
        assert!(!journal::pending(root).unwrap());
        super::super::installed::check(root, CURRENT).unwrap();
        drop(exclusive);
        assert!(lease());
    }
    super::super::helper::spawn(&meta, &sig, &bytes, false).unwrap();
}

#[test]
fn crash_worker() {
    let Some(dir) = std::env::var_os("KZ_CRASH_DIR") else {
        return;
    };
    let root = PathBuf::from(dir);
    let _guard = lock(&root, true).unwrap();
    let read = |name: &str| fs::read(root.join(name)).unwrap();
    if journal::pending(&root).unwrap() {
        journal::read(&root, |intent| intent.complete(&root, true)).unwrap();
    } else {
        journal::Intent {
            meta: &read("update.json"),
            sig: &read("update.json.sig"),
            bytes: &read("package"),
        }
        .complete(&root, false)
        .unwrap();
    }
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
from test_update import make_release, synthetic_files
from manifest132 import create
import rehearse_update as recipes
from unittest.mock import patch
base=Path(sys.argv[1])
names=recipes.targets("0.3.0")
kind,arch,filename=names["native"]
names["native"]=(kind,arch,filename.replace(".tar.xz","-full.tar.xz"))
def executable(kind,version):
    data=synthetic_files(kind,version)
    if kind=="native" and sys.platform=="linux":
        data["kirizen"]=Path("/usr/bin/true").read_bytes()
    return data
with patch.object(recipes,"targets",return_value=names),patch("test_update.synthetic_files",executable):
    files=make_release(base/'release','0.3.0')
create(base/'release','0.3.0',['full' if k=='native' else k for k in files],'Test only')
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
    assert!(authenticate_for(&raw, sig.as_ref(), &SPKI[12..], stamp, SUFFIX, false).is_err());
    assert!(authenticate_for(&raw, sig.as_ref(), key, stamp + 181 * 86400, SUFFIX, false).is_err());
    assert!(authenticate_for(&raw[1..], sig.as_ref(), key, stamp, SUFFIX, false).is_err());
    let offer = authenticate_for(&raw, sig.as_ref(), key, stamp, SUFFIX, false).unwrap();
    assert!(offer.early);
    let signed = |doc: &Value, suffix| {
        let body = serde_json::to_vec(doc).unwrap();
        authenticate_for(
            &body,
            signer.sign(&body).as_ref(),
            key,
            stamp,
            suffix,
            false,
        )
    };
    let mut catalog: Value = serde_json::from_slice(&raw).unwrap();
    catalog["channel"] = "other".into();
    assert!(signed(&catalog, SUFFIX).is_err());
    catalog["channel"] = "stable".into();
    assert!(!signed(&catalog, SUFFIX).unwrap().early);
    for bad in [Value::Null, "a".repeat(63).into(), "G".repeat(64).into()] {
        let mut malformed = catalog.clone();
        malformed["assets"][&offer.name]["sha256"] = bad.clone();
        assert!(signed(&malformed, SUFFIX).is_err());
        malformed = catalog.clone();
        malformed["assets"][&offer.name]["files"][MEMBERS[0]] = bad;
        assert!(signed(&malformed, SUFFIX).is_err());
    }
    #[cfg(windows)]
    {
        let name = format!("kirizen-{}-{MANUAL}", offer.version);
        let bytes = b"inert";
        catalog["assets"][name] = serde_json::json!({
            "size": bytes.len(), "sha256": hash(bytes), "files": {}
        });
        let setup = signed(&catalog, MANUAL).unwrap();
        assert!(setup.verify(bytes).is_ok());
        assert!(setup.verify(b"other").is_err());
        assert!(setup.install(&root, bytes).is_err());
        assert!(!journal::pending(&root).unwrap());
    }
    let single = authenticate_for(&raw, sig.as_ref(), key, stamp, SINGLE, false).unwrap();
    assert!(single.name.ends_with(SINGLE));
    assert!(single.verify(&read("package")).is_err());
    assert!(authenticate_for(&raw, sig.as_ref(), key, stamp, "untrusted", false).is_err());
    let bytes = read("package");
    assert!(offer.install(&root, &bytes[1..]).is_err());
    let new = archive::unpack(&bytes, MEMBERS, offer.name.strip_suffix(".tar.xz")).unwrap();
    #[cfg(windows)]
    {
        // The helper may launch only the signed companion for the exact Setup
        // intent it received. These bytes are deliberately inert.
        let package = b"setup";
        let mut manifest: Value = serde_json::from_slice(&raw).unwrap();
        let asset = &mut manifest["assets"][&single.name];
        asset["size"] = serde_json::json!(package.len());
        asset["sha256"] = Value::String(hash(package));
        let meta = serde_json::to_vec(&manifest).unwrap();
        let sig = signer.sign(&meta);
        let stored = journal::Intent {
            meta: &meta,
            sig: sig.as_ref(),
            bytes: package,
        };
        let settings = &new
            .iter()
            .find(|f| f.0 == "kirizen-settings.exe")
            .unwrap()
            .1;
        assert!(stored.permits_retirement(&root, &stored, settings));
        assert!(!stored.permits_retirement(&root, &stored, b"changed"));
        let changed = journal::Intent {
            bytes: b"other",
            ..stored
        };
        assert!(!stored.permits_retirement(&root, &changed, settings));
        assert!(!changed.permits_retirement(&root, &changed, settings));
        let forged = journal::Intent {
            sig: &[0; 64],
            ..stored
        };
        assert!(!forged.permits_retirement(&root, &forged, settings));
    }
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
    fs::write(root.join("history.png"), "keep").unwrap();
    let worker = || {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args([
            "--exact",
            "updates::delivery::qualification::crash_worker",
            "--quiet",
        ])
        .env("KZ_CRASH_DIR", &root)
        .stdout(std::process::Stdio::null());
        cmd
    };
    assert!(
        authenticate_mode(
            &raw,
            sig.as_ref(),
            key,
            stamp + 181 * 86400,
            SUFFIX,
            false,
            true
        )
        .is_ok()
    );
    assert!(
        !worker()
            .env("KZ_KILL_AT", "sync_failure")
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    assert!(!journal::pending(&root).unwrap());
    for name in &MEMBERS[..7] {
        assert_eq!(read(name), b"old")
    }
    let mut cases = [
        "rollback",
        "staged",
        "intent",
        "installed",
        "synced",
        "retired",
    ]
    .map(str::to_owned)
    .to_vec();
    for i in 0..7 {
        cases.extend([format!("before-{i}"), format!("after-{i}")]);
    }
    for point in cases {
        assert_eq!(
            worker().env("KZ_KILL_AT", &point).status().unwrap().code(),
            Some(87),
            "{point}"
        );
        if point == "staged" {
            assert!(!journal::pending(&root).unwrap());
            for name in &MEMBERS[..7] {
                assert_eq!(read(name), b"old")
            }
            continue;
        }
        if point != "retired" {
            assert!(journal::pending(&root).unwrap());
            if point == "intent" {
                let path = root.join(".kirizen-pending-v1");
                let valid = fs::read(&path).unwrap();
                let mut bad = valid.clone();
                *bad.last_mut().unwrap() ^= 1;
                fs::write(&path, bad).unwrap();
                assert!(journal::read(&root, |intent| intent.complete(&root, true)).is_err());
                fs::write(&path, valid).unwrap();
            }
            assert!(worker().status().unwrap().success());
        }
        assert!(!journal::pending(&root).unwrap());
        for (name, data) in &new {
            assert_eq!(hash(&read(name)), hash(data), "{point} {name}");
        }
        for name in &MEMBERS[..7] {
            fs::write(root.join(name), "old").unwrap();
        }
        for name in ["history.png", "settings.ini"] {
            assert_eq!(read(name), b"keep");
        }
    }
    // Terminate after replacing executable members, then enter through
    // the real startup lease in a newly launched process. On Linux the
    // signed replacement is a harmless native executable that exits 0.
    assert_eq!(
        worker()
            .env("KZ_KILL_AT", "after-5")
            .status()
            .unwrap()
            .code(),
        Some(87)
    );
    let entry = if cfg!(windows) {
        "kirizen-settings.exe"
    } else {
        "kirizen"
    };
    let app = root.join(entry);
    fs::copy(std::env::current_exe().unwrap(), &app).unwrap();
    let mut launch = Command::new(&app);
    #[cfg(windows)]
    launch.args([
        "--exact",
        "updates::delivery::qualification::settings_parent",
    ]);
    #[cfg(target_os = "linux")]
    launch.args([
        "--exact",
        "updates::delivery::qualification::startup_replay",
    ]);
    assert!(launch.status().unwrap().success());
    for _ in 0..200 {
        if !journal::pending(&root).unwrap() && lock(&root, false).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(!journal::pending(&root).unwrap());
    for (name, data) in &new {
        assert_eq!(hash(&read(name)), hash(data));
    }
    for name in &MEMBERS[..7] {
        fs::write(root.join(name), "old").unwrap();
    }
    let shared = lock(&root, false).unwrap();
    assert!(lock(&root, true).is_err());
    drop(shared);
    #[cfg(windows)]
    {
        let copy = root.join("kirizen-settings.exe");
        for policy in 0..=2 {
            for name in &MEMBERS[..7] {
                fs::write(root.join(name), "old").unwrap();
            }
            fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
            let mut launch = Command::new(&copy);
            launch.env_remove("KZ_PORTABLE_POLICY");
            if policy != 0 {
                launch.env("KZ_PORTABLE_POLICY", policy.to_string());
            }
            assert!(
                launch
                    .args([
                        "--exact",
                        "updates::delivery::qualification::settings_parent"
                    ])
                    .status()
                    .unwrap()
                    .success()
            );
            for _ in 0..200 {
                // Do not open the executable for reading during replacement.
                if fs::metadata(&copy).is_ok_and(|m| m.len() == new[new.len() - 2].1.len() as u64)
                    && let Ok(_guard) = lock(&root, false)
                    && fs::read(&copy).is_ok_and(|v| v == new[new.len() - 2].1)
                {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            assert!(!journal::pending(&root).unwrap());
            for (name, data) in &new {
                assert_eq!(hash(&read(name)), hash(data), "policy {policy}: {name}");
            }
            assert_eq!(read("history.png"), b"keep");
            if policy == 0 {
                assert_eq!(read("settings.ini"), b"keep");
                fs::rename(root.join("settings.ini"), root.join("saved.ini")).unwrap();
            } else {
                assert_eq!(read("settings.ini"), read("expected.ini"));
            }
        }
        fs::rename(root.join("saved.ini"), root.join("settings.ini")).unwrap();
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

/// Authenticate the downloaded control before opening any member. The local
/// catalog has a one-use rehearsal identity and cannot authorize production.
#[test]
#[ignore = "requires verified public 0.1.1 and private evaluation inventories"]
fn published_to_evaluation() {
    let source = PathBuf::from("target/public-download011-signed");
    let eval = PathBuf::from("target/final016/evaluation");
    let control = fs::read(source.join("update.json")).unwrap();
    assert_eq!(
        &control,
        include_bytes!("../../docs/research/release_0_1_1/update.json")
    );
    let sig = fs::read(source.join("update.json.sig")).unwrap();
    signature::UnparsedPublicKey::new(&signature::ED25519, &SPKI[12..])
        .verify(&control, &sig)
        .unwrap();
    let raw = fs::read(eval.join("update.json")).unwrap();
    let signed = fs::read(eval.join("update.json.sig")).unwrap();
    let key = fs::read(eval.join("TEST-ONLY.der")).unwrap();
    assert_ne!(&key, SPKI);
    signature::UnparsedPublicKey::new(&signature::ED25519, &key[12..])
        .verify(&raw, &signed)
        .unwrap();
    let old: Value = serde_json::from_slice(&control).unwrap();
    let new: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(new["version"], CURRENT);
    assert!(Version::parse(CURRENT).unwrap() > Version::parse("0.1.1").unwrap());
    assert!(authenticate_for(&raw, &signed, &SPKI[12..], now().unwrap(), SUFFIX, false).is_err());
    let read = |folder: &Path, doc: &Value, suffix: &str| {
        let version = doc["version"].as_str().unwrap();
        let name = format!("kirizen-{version}-{suffix}");
        let bytes = fs::read(folder.join(&name)).unwrap();
        let asset = &doc["assets"][&name];
        assert_eq!(asset["sha256"], hash(&bytes));
        assert_eq!(asset["size"], bytes.len());
        (bytes, name)
    };
    #[cfg(windows)]
    let (legacy, names) = (SUFFIX, MEMBERS);
    #[cfg(target_os = "linux")]
    let (legacy, names) = (
        "experimental-linux-x86_64.tar.xz",
        &[
            "LICENSE",
            "THIRD_PARTY_NOTICES.txt",
            "USAGE.md",
            "DEPENDENCIES.md",
            "check-runtime.sh",
            "kirizen",
        ][..],
    );
    let root = std::env::temp_dir().join(format!("kirizen-client-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for (folder, doc) in [(&source, &old), (&eval, &new)] {
        let (bytes, name) = read(folder, doc, legacy);
        let mut files = archive::unpack(&bytes, names, name.strip_suffix(".tar.xz")).unwrap();
        assert_eq!(
            doc["assets"][&name]["files"].as_object().unwrap().len(),
            names.len()
        );
        for (n, data) in &files {
            assert_eq!(doc["assets"][&name]["files"][*n], hash(data));
        }
        if folder == &source {
            for (n, data) in files {
                fs::write(root.join(n), data).unwrap();
                #[cfg(target_os = "linux")]
                if matches!(n, "kirizen" | "check-runtime.sh") {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(root.join(n), fs::Permissions::from_mode(0o755)).unwrap();
                }
            }
            fs::create_dir(root.join("Kirizen-History-v1")).unwrap();
            for config in [
                "settings.ini",
                "recorder.ini",
                "Kirizen-History-v1/synthetic.png",
            ] {
                fs::write(root.join(config), b"preserve").unwrap();
            }
        } else {
            if cfg!(windows) {
                files.pop();
            }
            let _guard = lock(&root, true).unwrap();
            transaction::install(&root, &files, &names[..files.len()]).unwrap();
            for (n, data) in files {
                assert!(fs::read(root.join(n)).unwrap() == data);
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let release =
            authenticate_for(&raw, &signed, &key[12..], now().unwrap(), SUFFIX, true).unwrap();
        let (full, _) = read(&eval, &new, SUFFIX);
        let _guard = lock(&root, true).unwrap();
        release.install(&root, &full).unwrap();
        assert!(release.install(&root, &full).is_err());
        let installed = fs::read(root.join("kirizen-recorder")).unwrap();
        assert_eq!(hash(&installed), release.asset["files"]["kirizen-recorder"]);
        let path = root.join("Kirizen.AppImage");
        fs::write(&path, read(&source, &old, SINGLE).0).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let image = File::open(&path).unwrap();
        image.try_lock().unwrap();
        let update = read(&eval, &new, SINGLE).0;
        // The current harness is compiled from the candidate. Verify the
        // signed inventory of the candidate installed over the older image.
        let target = authenticate_mode(
            &raw,
            &signed,
            &key[12..],
            now().unwrap(),
            SINGLE,
            false,
            true,
        )
        .unwrap();
        target.verify(&update).unwrap();
        transaction::replace_image(&path, &image, &update).unwrap();
        assert!(fs::read(&path).unwrap() == update);
        assert!(transaction::replace_image(&path, &image, &update).is_err());
        for mode in [None, Some("--appimage-extract-and-run")] {
            let probe = Command::new(&path)
                .env_clear()
                .env("HOME", &root)
                .env("PATH", "/usr/bin:/bin")
                .env("LANG", "C.UTF-8")
                .env("PULSE_SERVER", "unix:/nonexistent")
                .args(mode)
                .arg("--diagnose")
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(probe.status.success());
            assert!(
                String::from_utf8_lossy(&probe.stdout)
                    .lines()
                    .any(|line| line == "image_identity=1")
            );
        }
    }
    for config in [
        "settings.ini",
        "recorder.ini",
        "Kirizen-History-v1/synthetic.png",
    ] {
        assert_eq!(fs::read(root.join(config)).unwrap(), b"preserve");
    }
    fs::remove_dir_all(root).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn startup_replay() {
    if std::env::current_exe().unwrap().file_name().unwrap() == "kirizen" {
        lease();
        panic!("successful recovery must replace this process")
    }
}
