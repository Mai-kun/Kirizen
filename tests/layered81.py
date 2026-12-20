"""Functional RGB and fault assertions only. Use observe.py for timing."""
from pathlib import Path
import argparse
import json

import observe
from profiles8 import harnesses


def functional(log, write):
    rig = observe.rig
    displays = rig.monitor_details()
    rig.require([(m["x"], m["y"], m["w"], m["h"], m["rotation"], m["color"])
                 for m in displays] == [(0, 0, 1920, 1080, 0, "SDR"),
                                         (-1920, 0, 1920, 1080, 0, "SDR")], "fixture geometry")
    images = harnesses(log)
    write(dict(kind="host", functional_only=True, displays=displays,
               compiler=observe.background()["compiler_visible"]))

    def result(row):
        if row["kind"] == "trial":
            rig.require(row["bad"] == row["crop_bad"] == 0 and row["status"] == "ok", "RGB")
            write({k: row[k] for k in ("kind","path","seq","bad","crop_bad","status")})
        elif row["kind"] == "process":
            write({k: row[k] for k in ("kind","test","sha256","code")})
        else:
            write(row)

    with observe.covered() as expected:
        def safe():
            rig.pump()
            rig.require(rig.monitor_details() == displays and
                        not rig.difference(rig.read(*rig.BOX), expected), "unsafe scene")
        for key, name in [("lib","windows::tests::native_failures"),("native_sdr","native_sdr")]:
            safe()
            observe.observe(images[key], name, result)
        safe()
    write(dict(kind="end", status="ok"))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("log", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    with args.output.open("x", encoding="utf8") as out:
        functional(args.log, lambda row: print(json.dumps(row), file=out, flush=True))
