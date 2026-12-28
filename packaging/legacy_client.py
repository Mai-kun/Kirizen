"""Prepare an unshipped copy of the exact 0.1.1 client with a single added test.

From the checkout run this once. The lead runs managed cargo test --frozen
--release --lib --manifest-path target/pub016/legacy/Cargo.toml migration_probe
on Windows. Supply the verified 0.1.1 release files under target/public-download011-signed
and the signed 0.1.6 release under target/pub016/signed. The 0.1.1 Linux
client requires manual migration. This driver uses no signing key.
"""
import argparse
import io
from pathlib import Path
import subprocess
import zipfile

BASE = "d0047cb062b1673588dd5af5fbb925dd4ef1e466"
TEST = r"""
#[test]
fn migration_probe() {
    use std::fs;
    assert_eq!(CURRENT, "0.1.1");
    let source = Path::new("../../public-download011-signed");
    let next = Path::new("../signed");
    let read = |f: &str| fs::read(next.join(f)).unwrap();
    let raw = read("update.json");
    let sig = read("update.json.sig");
    let key = SPKI;
    let manifest: Value = serde_json::from_slice(&raw).unwrap();
    let assets: Vec<_> = manifest["assets"].as_object().unwrap().keys()
        .map(|name| serde_json::json!({"state":"uploaded","name":name})).collect();
    let feed = serde_json::json!([{"tag_name":"v0.1.6", "prerelease":true, "draft":false,
                                 "assets":assets}]);
    let (version,_) = super::resolve(feed.to_string().as_bytes(), true, SUFFIX).unwrap().unwrap();
    assert_eq!(version.to_string(), "0.1.6");
    let mut bad = sig.clone();
    bad[0] ^= 1;
    assert!(authenticate(&raw,&bad,&SPKI[12..],now().unwrap()).is_err());
    let release = authenticate(&raw,&sig,&key[12..],now().unwrap()).unwrap();
    assert_eq!(release.version,version);
    let old = fs::read(source.join("update.json")).unwrap();
    signature::UnparsedPublicKey::new(&signature::ED25519, &SPKI[12..])
        .verify(&old,&fs::read(source.join("update.json.sig")).unwrap()).unwrap();
    let baseline: Value = serde_json::from_slice(&old).unwrap();
    let name = format!("kirizen-{CURRENT}-{SUFFIX}");
    let bytes = fs::read(source.join(&name)).unwrap();
    assert_eq!(baseline["assets"][&name]["sha256"],hash(&bytes));
    let root = std::env::temp_dir().join(format!("legacy-{}",std::process::id()));
    fs::create_dir(&root).unwrap();
    for (n,data) in archive::unpack(&bytes,MEMBERS,name.strip_suffix(".tar.xz")).unwrap() {
        fs::write(root.join(n),data).unwrap();
    }
    let profile = b"version=1\nlanguage=russian\ntheme=dark\nclipboard_history=false\nclipboard_cloud=false\nhistory=true\nupdates=0\n";
    let recorder = b"format=1\nmp4=1,0,3,1\ngif=2,0,1,2\ncursor=1\ncountdown=2\n";
    let history = root.join("Kirizen-History-v1");
    fs::create_dir(&history).unwrap();
    fs::write(root.join("settings.ini"),profile).unwrap();
    fs::write(root.join("recorder.ini"),recorder).unwrap();
    fs::write(history.join("kirizen-v1.lock"),b"retain history").unwrap();
    let _lease = lock(&root,true).unwrap();
    release.install(&root,&read(&release.name)).unwrap();
    drop(_lease);
    for n in MEMBERS {
        assert_eq!(release.asset["files"][*n],hash(&fs::read(root.join(n)).unwrap()));
    }
    assert_eq!(fs::read(root.join("settings.ini")).unwrap(),profile);
    assert_eq!(fs::read(root.join("recorder.ini")).unwrap(),recorder);
    assert_eq!(fs::read(history.join("kirizen-v1.lock")).unwrap(),b"retain history");
    fs::remove_dir_all(root).unwrap();
}
"""


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stage", default="pub016", help="existing evaluation folder name under target")
    stage = parser.parse_args().stage
    if not stage.isascii() or not stage.isalnum():
        parser.error("stage must be a single alphanumeric name")
    parent = Path("target") / stage
    if parent.resolve().parent != Path("target").resolve() or parent.is_symlink() or parent.is_junction():
        parser.error("stage must be a direct child of target")
    folder = parent / "legacy"
    folder.mkdir()
    with zipfile.ZipFile(io.BytesIO(subprocess.check_output([
            "git", "archive", "--format=zip", BASE, "Cargo.toml", "Cargo.lock",
            "src", "linux/*.rs", "tests"]))) as tree:
        tree.extractall(folder)
    with (folder / "src/updates/delivery.rs").open("a", encoding="utf-8") as file:
        file.write(TEST)
    manifest = folder / "Cargo.toml"
    manifest.write_text(manifest.read_text().replace("[features]", "[features]\nlegacy016 = []"))
