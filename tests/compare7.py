"""Reuse the unchanged 4-5 sampling schedule and observer for both controls.
Raw legacy labels '32' and '45' mean reference and candidate respectively.
The host header identifies the actual files by SHA-256.
"""
import argparse
import json
from pathlib import Path
import performance45 as bench


ORIGINAL = bench.BASE


def setup(name):
    bench.BASE = ORIGINAL
    if name == "81":
        bench.CONTROL = bench.ROOT / "target/control81"
        manifest = json.loads((bench.ROOT / "docs/research/phase_8_1/manifest.json").read_text())
        bench.BASE = {"builds": {"32": {n: [sha, (bench.CONTROL/n).stat().st_size]
                                         for n,sha in manifest["payload"].items() if n.endswith(".exe")}}}
    if name in ("6", "7", "8"):
        bench.CONTROL = bench.ROOT / ("target/control"+name)
        baseline = (bench.ROOT / f"docs/research/phase_{name}/imports.jsonl").read_text("utf-8-sig")
        entries = [json.loads(line) for line in baseline.splitlines()]
        release = {e["exe"]: [e["sha256"], e["bytes"]] for e in entries if e["folder"] == "release"}
        bench.BASE = {"builds": {"32": release}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("control", choices=["6","7","8","81"])
    parser.add_argument("suite", choices=["direct","resident","resources","timing","replay"])
    parser.add_argument("path",type=Path)
    parser.add_argument("--reverse", action="store_true", help="swap resident blocks in this run and its replay")
    opt = parser.parse_args()
    if opt.reverse:
        normal = bench.schedule

        def reversed_blocks(suite):
            trials = normal(suite)
            if suite != "resident":
                return trials
            return [(seq, "45" if version == "32" else "32") for seq, version in trials]

        bench.schedule = reversed_blocks
    setup(opt.control)
    candidate = "8.1" if opt.control=="8" else str(int(opt.control)+1)
    if opt.control=="81":
        candidate="12"
    if opt.suite == "replay":
        for path in sorted(opt.path.glob("vs"+opt.control+"-*.jsonl")):
            print(json.dumps({"reference":opt.control,"candidate":candidate,"analysis":bench.replay(path)}))
    else:
        path = opt.path / ("vs"+opt.control+"-"+opt.suite+".jsonl")
        with path.open("x", encoding="utf-8", newline="\n") as out:
            def write(row):
                if row["kind"] == "host":
                    row.update(reference=opt.control, candidate=candidate, reverse=opt.reverse)
                print(json.dumps(row,separators=(",",":")),file=out,flush=True)
            bench.collect(opt.suite,write,"target/timing8" if opt.control in ("8","81") else "target/timing"+candidate)
