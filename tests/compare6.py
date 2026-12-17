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
    if name == "32to45":
        import app
        app.BIN = bench.ROOT / "target/control45"
    if name == "45":
        bench.CONTROL = bench.ROOT / "target/control45"
        baseline = (bench.ROOT / "docs/research/phase_4_5/direct.jsonl").read_text()
        bench.BASE = {"builds": {"32": json.loads(baseline.splitlines()[0])["builds"]["45"]}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("control", choices=["32","45","32to45"])
    parser.add_argument("suite", choices=["direct","resident","resources","timing","replay"])
    parser.add_argument("path",type=Path)
    opt = parser.parse_args()
    setup(opt.control)
    candidate = "45" if opt.control=="32to45" else "6"
    if opt.suite == "replay":
        for path in sorted(opt.path.glob("vs"+opt.control+"-*.jsonl")):
            print(json.dumps({"reference":opt.control,"candidate":candidate,"analysis":bench.replay(path)}))
    else:
        path = opt.path / ("vs"+opt.control+"-"+opt.suite+".jsonl")
        with path.open("x", encoding="utf-8", newline="\n") as out:
            def write(row):
                if row["kind"] == "host":
                    row.update(reference=opt.control, candidate=candidate)
                print(json.dumps(row,separators=(",",":")),file=out,flush=True)
            bench.collect(opt.suite,write,"target/timing6")
