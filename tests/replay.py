"""Replay a Phase 2.1 native run without accessing a display or reading any pixels."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "experiments/phase1"))
from analyze import load_percent, stats


def require(ok, label):
    if not ok:
        raise ValueError(label)


def intervals(row):
    def ms(a, b):
        return round((row[b] - row[a]) * 1000 / row["freq"], 6)

    spans = dict(discovery=("request", "gdi_start"), setup=("gdi_start", "blit_start"),
                 blit=("blit_start", "blit_end"), finish=("blit_end", "frozen"),
                 acquisition=("gdi_start", "frozen"), request_f=("request", "frozen"),
                 crop=("crop_start", "crop_end"), release=("cleanup_start", "cleanup_end"))
    if row["detached"] is not None:
        spans.update(detach=("blit_end", "detached"), recheck=("detached", "frozen"))
    return {name: ms(*bounds) for name, bounds in spans.items()}


def analyze(data):
    host = data[0]
    require(host["kind"] == "host" and data[-1]["kind"] == "end", "partial series")
    subjects = [r for r in data if r["kind"] == "process"]
    require([p["test"] for p in subjects] == ["windows::tests::native_failures", "native_sdr"],
            "expected failure and acquisition tests")
    for p in subjects:
        require(p["code"] == 0 and not p.get("forced") and p["created"] <= p["exit_filetime"],
                "incomplete process")
        for s in p["samples"]:
            require((s["pid"], s["created"]) == (p["pid"], p["created"]), "sample identity")
            require(0 < s["private_ws"] <= s["ws"] <= s["peak_ws"], "invalid resource sample")
    failure, subject = subjects
    require(failure["exit"] <= subject["start"], "overlapping subjects")
    faults = [r for r in data if r["kind"] == "fault"]
    require([r["round"] for r in faults] == [0, 1, 2], "incomplete fault rounds")
    for r in faults:
        require(r["pid"] == failure["pid"] and r["before_gdi"] == r["after_gdi"],
                "fault cleanup")
    rows = [r for r in data if r["kind"] == "trial"]
    require(len(rows) == 48, "incomplete comparison")
    groups = {"baseline": [], "production": []}
    for i, row in enumerate(rows):
        path = "baseline" if i % 2 == (i // 2) % 2 else "production"
        require((row["seq"], row["pair"], row["path"]) == (i, i // 2, path), "schedule")
        require(row["pid"] == subject["pid"] and row["freq"] == host["freq"], "identity")
        require(row["status"] == "ok" and row["bad"] == row["crop_bad"] == 0, "pixel check")
        require(row["source_bytes"] == 3840 * 1080 * 4 and
                row["crop_bytes"] == 1800 * 580 * 4, "image sizes")
        require((row["detached"] is None) == (path == "baseline"), "detach marker")
        ticks = [row[k] for k in ("request", "gdi_start", "blit_start", "blit_end", "frozen",
                                  "crop_start", "crop_end", "cleanup_start", "cleanup_end")]
        require(ticks == sorted(ticks) and subject["start"] <= ticks[0] <= ticks[-1] <= subject["exit"]
                and (not i or rows[i-1]["cleanup_end"] <= ticks[0]), "timing order")
        require(row["after"]["gdi"] == row["before"]["gdi"] and
                row["live"]["gdi"] > row["after"]["gdi"], "bitmap lifetime")
        spans = intervals(row)
        require(min(spans.values()) >= 0, "negative interval")
        groups[path].append(spans)
    baseline, production = groups.values()
    result = dict(attempted=len(rows), successful=len(rows), failed=0, timeouts=0,
                  peak_image_bytes=rows[0]["source_bytes"] + rows[0]["crop_bytes"],
                  host_busy_percent=load_percent(subject["before"], subject["after"]),
                  cpu_ms=(subject["kernel_100ns"] + subject["user_100ns"]) / 10000,
                  qpc_pair_us=stats(round((b-a)*1e6/host["freq"], 3) for a,b in host["calibration"]),
                  units="ms except where indicated")
    for name, group in groups.items():
        result[name] = {key: stats(v[key] for v in group) for key in group[0]}
    delta = {}
    for key in baseline[0]:
        values = [round(p[key] - b[key], 6) for p, b in zip(production, baseline, strict=True)]
        delta[key] = stats(values) | {"production_faster": sum(v < 0 for v in values)}
    result["production_minus_baseline"] = delta
    result["resources"] = {key: stats(s[key] for s in subject["samples"]) for key in
                           ("private_ws", "ws", "peak_ws", "private_commit", "peak_commit")}
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    data = [json.loads(line) for line in args.raw.read_text(encoding="utf-8").splitlines()]
    summary = json.dumps(analyze(data), sort_keys=True, indent=2)
    if args.out:
        with args.out.open("x", encoding="utf-8", newline="\n") as out:
            print(summary, file=out)
    else:
        print(summary)
