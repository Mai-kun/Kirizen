"""Reproduce the Phase 1.2 descriptive summaries offline."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "phase1"))
from analyze import counts, load_percent, stats

CAPTURE = [
    ("init", "native"), ("init", "cpu"), ("init", "available"),
    ("dc_start", "dc_end"), ("dib_start", "dib_end"), ("acquire_start", "blit_end"),
    ("select_start", "select_end"), ("device_start", "device_end"),
    ("session_start", "session_end"), ("item_start", "item_end"),
    ("pool_start", "pool_end"), ("start_capture", "session_end"),
    ("acquire_start", "available"), ("available", "native"),
    ("native", "cpu"), ("stage_start", "copy_start"), ("copy_start", "copy_submitted"),
    ("copy_submitted", "mapped"), ("mapped", "cpu"), ("cpu", "unmapped"),
    ("release_start", "release_end"), ("cleanup_start", "cleanup_end"),
    ("recreate_start", "recreate_end"), ("cleanup_end", "verified"),
]
OVERLAY = [
    ("image_start", "image_end"), ("image_end", "dim_end"),
    ("window_start", "window_end"), ("device_start", "device_end"),
    ("swap_start", "swap_end"), ("upload_start", "upload_end"),
    ("show_start", "show_end"), ("compose_start", "submit"), ("submit", "returned"),
    ("submit", "marker"), ("submit", "check_end"),
]


def metrics(r):
    freq = r["freq"]
    def ms(delta):
        return delta * 1000 / freq

    def times(obj, pairs, prefix=""):
        for a, b in pairs:
            if obj.get(a) is not None and obj.get(b) is not None:
                yield prefix + a + "_" + b + "_ms", ms(obj[b] - obj[a])

    yield "cpu_ms", (r["kernel_100ns"] + r["user_100ns"]) / 10000
    yield "lifetime_ms", (r["exit_filetime"] - r["created"]) / 10000
    if "sample" in r:
        sample = r["sample"]
        for key in ("private_ws", "ws", "private_commit", "peak_ws", "peak_commit",
                    "threads", "handles", "system_commit"):
            yield key, sample[key]
        for key, v in sample["gpu"].items():
            if v is not None:
                yield "gpu_" + key, v
        yield "observer_ms", ms(sample["done"] - sample["sample_start"])
    t = r.get("ready", r.get("result"))
    yield from times(r | t, [("request", "launched"), ("request", "main"), ("request", "exit")])
    if r["kind"] == "capture":
        yield from times(t, CAPTURE)
        yield from times(r | t, [("request", "native"), ("request", "cpu")])
        if "right" in t:
            for field in ("native", "cpu", "available", "last_present"):
                if field in t["left"]:
                    yield "skew_" + field + "_ms", ms(t["right"][field] - t["left"][field])
            if "frame_100ns" in t["left"]:
                yield "skew_source_ms", (t["right"]["frame_100ns"] - t["left"]["frame_100ns"]) / 10000
        return

    yield from times(t, OVERLAY)
    yield from times(r | t, [("request", "returned"), ("request", "marker"),
                             ("request", "check_end"), ("main", "returned")])
    yield from times(r["cancel"], [("trigger", "received"), ("cleanup_start", "cleanup_end")],
                     "cancel_")
    yield from times(r | r["cancel"], [("trigger", "exit")], "cancel_")
    first = r["frames"][0]
    yield from times(r | first, [("request", "marker"), ("trigger", "marker"),
                                 ("trigger", "received"), ("trigger", "updated")], "down_")
    if "idle_start" in r:
        yield "idle_ms", ms(r["idle_end"]["trigger"] - r["idle_start"]["observed"])
        yield "idle_presents", r["idle_end"]["presents"] - r["idle_start"]["presents"]
    drag = [f for f in r["frames"] if f["message"] == 0x200]
    for f in drag:
        yield from times(f, [("trigger", "received"), ("trigger", "updated"),
                             ("trigger", "marker"), ("submit", "returned"),
                             ("marker_start", "marker")], "drag_")
    for a, b in zip(drag, drag[1:]):
        for key in ("submit", "returned", "marker"):
            if key in a and key in b:
                interval = ms(b[key] - a[key])
                yield "drag_" + key + "_gap_ms", interval
                if r["screen"] in ("primary", "secondary"):
                    hz = r["displays"][int(r["screen"] == "secondary")]["hz"]
                    yield "drag_" + key + "_over_1.5_periods", int(interval > 1500/hz)


def summarize(rows):
    groups = defaultdict(list)
    for r in rows:
        key = "/".join((r["backend"], r["screen"], r["case"]))
        groups[key].append(r)
    result = {"total": counts(rows), "groups": {}}
    launched = [r for r in rows if "after" in r]
    if launched:
        result["host_busy_percent"] = load_percent(launched[0]["before"], launched[-1]["after"])
    for key, group in groups.items():
        values = defaultdict(list)
        faults = Counter()
        for r in group:
            if r["status"] == "ok":
                for metric, value in metrics(r):
                    values[metric].append(value)
            else:
                faults[r.get("reason", r["status"])] += 1
        report = counts(group) | {"errors": dict(faults)}
        for name, numbers in values.items():
            report[name] = stats(numbers)
            if name.endswith("_periods"):
                report[name]["over"] = sum(numbers)
        result["groups"][key] = report
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    rows = list(map(json.loads, args.raw.read_text(encoding="utf-8").splitlines()))
    output = json.dumps(summarize(rows), indent=2, sort_keys=True)
    if args.out:
        args.out.write_text(output + "\n", encoding="utf-8", newline="\n")
    else:
        print(output)
