"""Assemble the public files once, after qualification. Run from repository root."""
import hashlib
import json
import shutil
import sys
import tomllib
import zipfile
from pathlib import Path

import candidate
import manifest132
from notices import assemble

VERSION = "0.2.0"
APPROVED = ["portable", "inno", "full", "appimage"]
REF = Path("docs/research/release_0_2_0")


def build(root):
    source, dest = root/"signed", root/"files"
    dest.mkdir(exist_ok=True)
    if any(dest.iterdir()) or candidate.VERSION != VERSION:
        raise ValueError("Expected an empty release directory and the selected version")
    manifest132.verify(source, VERSION, APPROVED)
    pins = json.loads((REF/"manifest.json").read_bytes())["artifacts"]
    if set(pins) != {manifest132.targets(VERSION)[k][2] for k in APPROVED}:
        raise ValueError("Unexpected package names")
    for name in ("update.json", "update.json.sig"):
        if (source/name).read_bytes() != (REF/name).read_bytes():
            raise ValueError("Catalog changed")
    for p in source.iterdir():
        if p.name in pins and hashlib.sha256(p.read_bytes()).hexdigest() != pins[p.name]:
            raise ValueError("Package changed")
        shutil.copyfile(p, dest/p.name)

    sbom = Path("docs/research/phase_13_2/cargo.cdx.json")
    inventory = json.loads(sbom.read_bytes())["components"]
    lock = tomllib.loads(Path("Cargo.lock").read_text("utf8"))
    if {(c["name"], c["version"], c["hashes"][0]["content"]) for c in inventory} != {
            (p["name"], p["version"], p["checksum"]) for p in lock["package"] if "source" in p}:
        raise ValueError("Refresh the dependency inventory")
    assemble()  # checks the pinned toolchain license input
    # Retain the exact prequalified metadata ZIP including runtime notices.
    metadata = root/"release-metadata.zip"
    if hashlib.sha256(metadata.read_bytes()).hexdigest() != (
            "04edc0c4e5fee978cc806873763988975c06f16e0a4acd5883b0629866fea4c7"):
        raise ValueError("Unexpected metadata archive")
    with zipfile.ZipFile(metadata) as z:
        if z.testzip() or z.read("release-1.der") != manifest132.KEY.read_bytes():
            raise ValueError("Unexpected metadata contents")
    shutil.copyfile(metadata, dest/metadata.name)
    files = sorted(dest.iterdir())
    if len(files) != 7:
        raise ValueError("Unexpected public inventory")
    with (dest/"SHA256SUMS.txt").open("x", encoding="ascii", newline="\n") as out:
        for p in files:
            print(hashlib.sha256(p.read_bytes()).hexdigest(), p.name, sep="  ", file=out)


if __name__ == "__main__":
    build(Path(sys.argv[1]))
