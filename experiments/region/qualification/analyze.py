"""Replay Phase 1.4 JSONL with Phase 1 nearest ranks. All durations in ms."""

import argparse
from collections import defaultdict
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from analyze_region import counts, load_percent, stats


def intervals(row):
    """Keep the reference entirely external. Retain dim observations on missed drags."""
    start = row["request"]

    def ms(a, b):
        return round((b - a) * 1000 / row["freq"], 6)

    values = {}
    if "visible" in row:
        values["visible"] = ms(start, row["visible"])
        values["visible_read"] = ms(row["vis_start"], row["visible"])
    if "near_response" in row:
        # Secondary diagnostic only. This never changes the strict outcome.
        values["near_response"] = ms(start, row["near_response"])
    if row["status"] != "ok":
        return values
    if "response" in row:
        values.update(response=ms(start, row["response"]),
                      response_read=ms(row["response_start"], row["response"]),
                      down_injection=ms(row["down_start"], row["down_end"]),
                      down_to_response=ms(row["down_start"], row["response"]))
    if row["case"] == "reference":
        values.update(chord=ms(start, row["launched"]),
                      dim_to_move=ms(row["visible"], row["move_start"]),
                      move_to_response=ms(row["move_start"], row["response"]))
        return values
    result = row.get("result", {})
    launch = row.get("launch")
    if launch:
        values["hotkey"] = ms(start, launch["hotkey"])
        values["launch"] = ms(launch["start"], launch["end"])
    else:
        values["launch"] = ms(start, row["launched"])
    for name in ("main", "frozen", "submit", "returned", "focused", "first_change_return"):
        if name in result:
            values[name] = ms(start, result[name])
    for a, b in (("dib", "blit_start"), ("blit_start", "blit_end"), ("blit_end", "flush"),
                 ("transfer_start", "frozen"), ("dim_start", "dim_end"),
                 ("window_start", "window_end"), ("show", "submit"), ("submit", "returned"),
                 ("down", "first_change_return"), ("confirm", "crop")):
        if a in result and b in result:
            values[f"{a}_to_{b}"] = ms(result[a], result[b])
    if "down" in result and "down_start" in row:
        values["down_delivery"] = ms(row["down_start"], result["down"])
    return values


def describe(rows, internal_only):
    samples = defaultdict(list)
    for row in rows:
        if "request" in row:
            for name, value in intervals(row).items():
                if internal_only and name not in ("main", "frozen", "submit", "returned",
                                                  "blit_start_to_blit_end", "show_to_submit"):
                    continue
                samples[name].append(value)
    return counts(rows) | {k: stats(v) for k, v in samples.items()}


def paired(pairs, left, right, metrics):
    """Subtract within each matched pair before finding the nearest ranks."""
    differences = defaultdict(list)
    for pair in pairs.values():
        if left not in pair or right not in pair:
            continue
        x, y = pair[left], pair[right]
        if "request" not in x or "request" not in y:
            continue
        if x["index"] != y["index"] or x["points"] != y["points"]:
            raise ValueError("unmatched scenes or coordinates")
        a, b = intervals(x), intervals(y)
        for key in metrics:
            if key in a and key in b:
                differences[key].append(round(a[key] - b[key], 6))
    return {k: stats(v) | {"left_faster": sum(n < 0 for n in v)}
            for k, v in differences.items()}


def summarize(rows):
    host = rows[0]
    suite = host["suite"]
    trials = [r for r in rows if r["kind"] == "trial"]
    end = next((r["after"] for r in reversed(rows) if r["kind"] in ("trial", "end")), None)
    result = dict(suite=suite, complete=rows[-1]["kind"] == "end", total=counts(trials),
                  busy_percent=load_percent(host["before"], end) if end else None,
                  qpc_pair_ms=stats(round((b - a) * 1000 / host["freq"], 6)
                                    for a, b in host["calibration"]))
    result["failures"] = [[r["seq"], r["status"], r.get("reason")]
                          for r in trials if r["status"] != "ok"]
    # First in each run is a reused executable. A stall screen, not an exclusion rule.
    result["first_and_ge_100ms_to_main"] = []
    for r in trials:
        if "main" in r.get("result", {}):
            elapsed = (r["result"]["main"] - r["request"]) * 1000 / r["freq"]
            if not result["first_and_ge_100ms_to_main"] or elapsed >= 100:
                launch = r.get("launch", {"start": r["request"], "end": r["launched"]})
                result["first_and_ge_100ms_to_main"].append(dict(
                    seq=r["seq"], main=elapsed, mode=r["mode"],
                    launch=(launch["end"] - launch["start"]) * 1000 / r["freq"]))
    groups, pairs = defaultdict(list), defaultdict(dict)
    for r in trials:
        name = r["case"] if suite == "overhead" else r["mode"]
        groups[name].append(r)
        if suite in ("modes", "pilot", "overhead"):
            p = pairs[r["pair"]]
            if name in p:
                raise ValueError("duplicate member")
            p[name] = r
    if suite == "checks":
        return result
    result["groups"] = {name: describe(group, suite == "overhead") for name, group in groups.items()}
    if suite == "overhead":
        result["deferred_poll_after_return"] = sum(
            r["poll_start"] >= r["result"]["returned"] for r in groups["deferred"]
            if r["status"] == "ok")
        result["fast_minus_deferred"] = paired(
            pairs, "fast", "deferred", ("main", "frozen", "submit", "returned"))
    if suite in ("modes", "pilot"):
        other = "B" if suite == "modes" else "S"
        result[f"A_minus_{other}"] = paired(pairs, "A", other, ("visible", "response", "near_response"))
    if suite == "modes":
        for name, group in groups.items():
            good = [r for r in group if r["status"] == "ok"]
            detail = result["groups"][name]
            detail["down_before_submit"] = sum(r["down_start"] < r["result"]["submit"]
                                               for r in good)
            for case in ("early", "fast"):
                subset = [r for r in group if r["case"] == case]
                detail[case] = counts(subset) | {
                    "response": stats(intervals(r)["response"] for r in subset if r["status"] == "ok")
                }
            for threshold in (16.7, 50):
                for marker in ("submit", "response"):
                    detail[f"{marker}_le_{threshold}"] = sum(
                        intervals(r)[marker] <= threshold for r in good)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", nargs="?", type=Path, default=HERE)
    folder = parser.parse_args().folder
    runs = {}
    for path in sorted(folder.glob("*.jsonl")):
        rows = [json.loads(s) for s in path.read_text(encoding="utf-8").splitlines()]
        if not rows:
            print(path.name, "No records")
            runs[path.stem] = {"complete": False, "total": counts([])}
            continue
        data = summarize(rows)
        runs[path.stem] = data
        print(path.name, data["total"], data["busy_percent"])
    if not runs:
        raise SystemExit("Missing qualification JSONL")
    (folder / "analysis.json").write_text(json.dumps(runs, indent=2, sort_keys=True) + "\n",
                                          encoding="utf-8", newline="\n")
