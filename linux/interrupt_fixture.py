"""Use the prebuilt Linux libtest and its authenticated inventories.

Run from the checkout as a non-root user on a FUSE-capable Linux host.
Only the fixture's private copy of Kirizen.AppImage is ever executed.
"""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile


TEST = "updates::delivery::qualification::published_to_evaluation"
POINTS = ("created", "written", "flushed", "verified", "renamed", "sync-error", "synced")


def inventory(folder):
    doc = json.loads((folder / "update.json").read_bytes())
    asset = doc["assets"][f"kirizen-{doc['version']}-experimental-linux-x86_64.AppImage"]
    return doc["version"], asset["size"], asset["sha256"]


def regular(path):
    info = path.lstat()
    assert stat.S_ISREG(info.st_mode) and info.st_nlink == 1 and info.st_uid == os.geteuid()
    return info


def exact(path, asset):
    _, size, digest = asset
    assert regular(path).st_size == size
    with path.open("rb") as source:
        assert hashlib.file_digest(source, "sha256").hexdigest() == digest


def exercise(harness, point, work, old, new):
    environment = {
        "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "HOME": str(work),
        "TMPDIR": str(work), "XDG_RUNTIME_DIR": str(work),
        "XDG_CONFIG_HOME": str(work / "config"), "XDG_DATA_HOME": str(work / "data"),
        "PULSE_SERVER": f"unix:{work}/no-audio",
    }
    sentinels = {
        work / "config/kirizen/settings.ini": b"[Kirizen]\nversion=1\nhistory=0\nlanguage=1\n",
        work / "config/kirizen/recorder.ini": b"private fixture recorder settings",
        work / "data/kirizen/history/synthetic.png": b"private fixture history",
    }
    for path, contents in sentinels.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(contents)

    # This exact test checks the production signature, distinct fixture key,
    # candidate signature and asset bytes before it enters replace_image().
    result = subprocess.run(
        [harness, "--ignored", "--exact", TEST, "--nocapture"],
        env=dict(environment, KZ_IMAGE_STOP=point), capture_output=True, timeout=90,
    )
    if point == "sync-error":
        # replace_image reports the durability failure to its caller. The
        # test's unwrap must fail for this specific injected error only.
        ok = (result.returncode != 0 and
              b"incomplete update, recovery required" in result.stderr + result.stdout)
    else:
        ok = result.returncode == 87
    if not ok:
        sys.stderr.buffer.write(result.stdout + result.stderr)
        raise RuntimeError(f"{point} did not reach its checkpoint, status {result.returncode}")

    [install] = work.glob("kirizen-client-*")
    assert install.is_dir() and not install.is_symlink()
    image = install / "Kirizen.AppImage"
    for member in ("settings.ini", "recorder.ini", "Kirizen-History-v1/synthetic.png"):
        sentinels[install / member] = b"preserve"

    committed = point in ("renamed", "sync-error", "synced")
    expected = new if committed else old
    exact(image, expected)
    assert stat.S_IMODE(regular(image).st_mode) == 0o755
    stages = list(install.glob(".kirizen-image-*"))
    if committed:
        assert not stages
    else:
        [orphan] = stages
        if point == "created":
            assert regular(orphan).st_size == 0
        else:
            exact(orphan, new)
        # A foreign or corrupted stage must never displace the prior image.
        orphan.chmod(0o600)
        orphan.write_bytes(b"invalid stage, never execute")
        sentinels[orphan] = orphan.read_bytes()

    for mode in ([], ["--appimage-extract-and-run"]):
        with image.open("rb") as current:
            fcntl.flock(current, fcntl.LOCK_EX | fcntl.LOCK_NB)
        exact(image, expected)
        probe = subprocess.run(
            [image, *mode, "--diagnose"], env=environment, cwd=install,
            text=True, capture_output=True, timeout=25,
        )
        assert probe.returncode == 0, (point, mode, probe.stderr)
        assert "session=headless" in probe.stdout and "preferences=valid" in probe.stdout
        assert ("image_identity=1" in probe.stdout.splitlines()) == committed
        exact(image, expected)
        for path, contents in sentinels.items():
            assert path.read_bytes() == contents, (point, mode, path.name)
    print(point, expected[0], expected[2], "lease released, FUSE and extraction relaunched, data intact", flush=True)


def main():
    if not __debug__ or sys.platform != "linux" or os.geteuid() == 0:
        raise SystemExit("Run under ordinary Linux user credentials with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("harness", type=Path, help="trusted prebuilt Kirizen libtest executable")
    harness = parser.parse_args().harness.resolve(strict=True)
    old = inventory(Path("target/public-download011-signed"))
    new = inventory(Path("target/final016/evaluation"))
    assert old[0] == "0.1.1" and old[2] != new[2]
    os.umask(0o077)
    for point in POINTS:
        with tempfile.TemporaryDirectory(dir="/tmp", prefix="kirizen-image-") as directory:
            exercise(harness, point, Path(directory), old, new)


if __name__ == "__main__":
    main()
