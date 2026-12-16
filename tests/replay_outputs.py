"""Regenerate the output distributions and verify process, sample and trial identities."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "experiments/phase1"))
from analyze import stats


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def replay(path):
    data = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    require(data[0]["type"] == "preflight" and data[-1] == {"type": "end", "cleaned": True},
            "partial run")
    procs, groups = {}, {}
    samples, last, decoded = {}, 0, []
    for r in data:
        if r["type"] == "process":
            name = r["test"]
            require(name not in procs and last <= r["start"] <= r["exit"] and r["code"] == 0
                    and r["created"] <= r["exit_filetime"] and not r.get("forced")
                    and not r.get("timeout"), "process lifecycle")
            procs[name] = r
            last = r["exit"]
            for s in r["samples"]:
                require((s["pid"], s["created"]) == (r["pid"], r["created"])
                        and r["start"] <= s["sample_start"] <= s["sample_end"] <= r["exit"]
                        and 0 < s["private_ws"] <= s["ws"] <= s["peak_ws"], "sample")
            samples[name] = {k: stats(s[k] for s in r["samples"]) for k in
                             ("private_ws", "ws", "peak_ws", "private_commit", "peak_commit")}
        if r["type"] == "decode":
            require(r["rgb_exact"] and r["metadata_free"], "decoder")
            decoded.append(r["seq"])
        if r["type"] == "trial":
            require(r["pid"] == procs[r["test"]]["pid"], "trial identity")
            require(r["stride"] >= 4 * r["width"] and r["source_bytes"] == r["height"] * r["stride"],
                    "storage")
            require(r["seq"] == len(groups.setdefault(r["test"], [])), "sequence")
            groups[r["test"]].append(r)
            if r["kind"] == "prepare":
                require(r["ns"][1] is None, "unobserved publication")
            values = [n for n in r["ns"] if n is not None]
            require(all(n >= 0 for n in values) and sum(values) <= r["total_ns"], "intervals")
    png = groups["png_series"]
    require(len(png) in (36, 54) and decoded == list(range(len(png))), "PNG trials")
    if "clipboard_prepare" in groups:
        require("clipboard::tests::contention" in procs and len(groups["clipboard_prepare"]) == 18,
                "preparation")
        if not any(r["type"] == "deferred" for r in data):
            require(len(groups["clipboard_series"]) == 18 and len(groups["clipboard_once"]) == 1
                    and sum(r["type"] == "reader" and r["exact"] for r in data) == 2, "handoff")
    result = {"sample_bytes": samples, "trials": {}}
    for name, rows in groups.items():
        by_size = {}
        for r in rows:
            mode = r.get("mode") or ("fast" if r.get("fast") else "balanced")
            key = f'{r["width"]}x{r["height"]}'
            if r["kind"] == "png":
                key += "-" + mode
            by_size.setdefault(key, []).append(r)
        for key, batch in by_size.items():
            first = batch[0]
            is_png = first["kind"] == "png"
            require([r["iteration"] for r in batch] == list(range(len(batch))), "repetitions")
            fields = ["convert", "encode", "file", "cleanup"] if is_png else ["prepare", "publish", "cleanup"]
            logical = first["source_bytes"] + (12 * first["width"] if is_png else 1 + first["bytes"])
            item = {"bytes": stats(r["bytes"] for r in batch), "logical_image_bytes": logical,
                    "total_ms": stats(r["total_ns"] / 1e6 for r in batch)}
            for i, stage in enumerate(fields):
                item[stage + "_ms"] = stats(r["ns"][i] / 1e6 for r in batch if r["ns"][i] is not None)
            result["trials"].setdefault(name, {})[key] = item
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+", type=Path)
    args = parser.parse_args()
    print(json.dumps({p.name: replay(p) for p in args.logs}, sort_keys=True, indent=2))
