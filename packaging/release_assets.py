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

VERSION = "0.1.6"
APPROVED = ["portable", "inno", "full", "appimage"]
REF = Path("docs/research/release_0_1_6")


def build(root):
    source, dest = root/"signed", root/"files"
    dest.mkdir(exist_ok=True)
    if any(dest.iterdir()) or candidate.VERSION != VERSION:
        raise ValueError("Expected an empty release directory and the selected version")
    manifest132.verify(source, VERSION, APPROVED)
    pins = json.loads((REF/"manifest.json").read_bytes())["artifacts"]
    for name in ("update.json", "update.json.sig"):
        if (source/name).read_bytes() != (REF/name).read_bytes():
            raise ValueError("Catalog changed")
    for p in source.iterdir():
        if p.name in pins and hashlib.sha256(p.read_bytes()).hexdigest() != pins[p.name]:
            raise ValueError("Windows package changed")
        shutil.copyfile(p, dest/p.name)

    sbom = Path("docs/research/phase_13_2/cargo.cdx.json")
    inventory = json.loads(sbom.read_bytes())["components"]
    lock = tomllib.loads(Path("Cargo.lock").read_text("utf8"))
    if {(c["name"], c["version"], c["hashes"][0]["content"]) for c in inventory} != {
            (p["name"], p["version"], p["checksum"]) for p in lock["package"] if "source" in p}:
        raise ValueError("Refresh the dependency inventory")
    assemble()  # checks the pinned toolchain license input
    runtime = root/"meta/RUNTIME.txt"
    if hashlib.sha256(runtime.read_bytes()).hexdigest() != "034d68be8a67c228d6e870ecba433b02bae72c786846315497b7e297c9866375":
        raise ValueError("Runtime notices changed")
    members = [Path("LICENSE"), Path("THIRD_PARTY_NOTICES.txt"), sbom, REF/"COMPONENTS.md",
               Path("docs/APPIMAGE.md"), Path("target/COPYRIGHT-library.html"),
               Path("src/release-1.der"), runtime, REF/"PIPEWIRE.txt"]
    archive = dest/"release-metadata.zip"
    with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_DEFLATED) as z:
        for p in members:
            z.writestr(p.name, p.read_bytes())
    with zipfile.ZipFile(archive) as z:
        if z.namelist() != [p.name for p in members] or any(z.read(p.name) != p.read_bytes() for p in members):
            raise ValueError("Unexpected metadata archive contents")
    files = sorted(dest.iterdir())
    if len(files) != 7:
        raise ValueError("Unexpected public inventory")
    with (dest/"SHA256SUMS.txt").open("x", encoding="ascii", newline="\n") as out:
        for p in files:
            print(hashlib.sha256(p.read_bytes()).hexdigest(), p.name, sep="  ", file=out)


if __name__ == "__main__":
    build(Path(sys.argv[1]))
