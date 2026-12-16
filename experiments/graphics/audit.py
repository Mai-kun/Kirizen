"""Replay the private-data-free event stream using only Python's standard library.

Checks marker ordering, identities and the recorded exact RGB mismatch counts.
Pixels themselves are discarded at measurement time and cannot be re-inspected.
"""

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import re


def require(ok, label):
    if not ok:
        raise ValueError(label)


def order(*values):
    require(all(a <= b for a, b in zip(values, values[1:])), f"QPC order {values}")


def sequence(obj, names):
    order(*(obj[k] for k in names.split()))


def identity(row):
    return row["pid"], row["created"], row["freq"]


def check_sample(r, s):
    require(identity(s) == identity(r), "resource identity")
    order(r["launched"], s["sample_start"], s["sample_end"], s["done"], r["exit"])
    require(0 < s["private_ws"] <= s["ws"] <= s["peak_ws"], "working sets")
    require(s["private_commit"] <= s["peak_commit"], "commit")
    require(s["handles"] > 0 and s["threads"] > 0 and s["modules"], "sample contents")
    require(all(n is None or n >= 0 for n in s["gpu"].values()), "GPU counters")


def readback(d, w, h):
    width, height = d["size"]
    require(d.get("content", d["size"]) == [w, h] and width >= w and height >= h
            and d["pitch"] >= 4*width and d["format"] == 87, "BGRA8")
    sequence(d, "acquire_start available native stage_start copy_start copy_submitted "
                "mapped cpu unmapped")


def capture_side(d, api, w, h, case):
    sequence(d, "init acquire_start available cleanup_end")
    if case == "inject_loss":
        require(api == "dxgi" and d["injected_loss"] and d["hr"] == "887A0026"
                and d["released"] and "bad" not in d, "injected loss")
        sequence(d, "available release_start release_end cleanup_end")
        return
    require("hr" not in d and "cleanup_error" not in d, "capture error")
    sequence(d, "available native cpu cleanup_start cleanup_end")
    if api == "gdi":
        sequence(d, "init dc_start dc_end dib_start dib_end acquire_start blit_end available")
        require(d["pitch"] == w * 4, "DIB stride")
    else:
        readback(d, w, h)
        sequence(d, "init device_start device_end session_start session_end acquire_start")
        if api == "dxgi":
            require(d["released"] and not d["masked"] and d["last_present"] > 0, "duplication")
            sequence(d, "available image_available native unmapped release_start "
                        "release_end cleanup_start")
            if case == "change":
                order(d["change_start"], d["last_present"])
                for present, acquired, released in d.get("stale_present_acquire_release", []):
                    require(present < d["change_start"], "stale frame timestamp")
                    order(d["available"], acquired, released, d["image_available"])
        else:
            require(api in ("window", "wgc") and d["supported"] and not d["cursor"], "WGC")
            require(d["item_size"] == d["content"] == [w, h], "WGC dimensions")
            sequence(d, "item_start item_end device_start device_end pool_start pool_end "
                        "session_start session_configured start_capture session_end")
            sequence(d, "unmapped frame_released cleanup_start session_closed pool_closed cleanup_end")


def capture(r):
    d, case, api = r["result"], r["case"], r["backend"]
    w, h = r["box"][2:]
    require(d["event"] == "result" and d["pid"] == r["pid"], "capture identity")
    order(r["request"], d["main"], d["init"], d["cleanup_end"], d["observed"], r["exit"])
    if case == "pair":
        require(r["box"] == [-1920, 0, 3840, 1080] and r["screen"] == "span", "span")
        for side in ("left", "right"):
            capture_side(d[side], api, w//2, h, case)
        order(d["init"], d["left"]["init"], d["left"]["cleanup_end"], d["right"]["init"],
              d["right"]["cleanup_end"], d["cpu"], d["cleanup_end"])
    else:
        capture_side(d, api, w, h, case)
    if case == "inject_loss":
        return {}
    require("hr" not in d and d["bad"] == 0, "capture RGB")
    sequence(d, "cleanup_end verified observed")
    if case in ("change", "resize", "close"):
        t = r["transition"]
        order(d["init"], t["tick"], t["observed"], t["resume"], d["cleanup_start"])
        if case == "change":
            order(t["resume"], d["acquire_start"])
        elif case == "resize":
            w, h = w-64, h-64
            second = d["resized"]
            require(d["initial_bad"] == 0 and second["content"] == [w, h], "resize")
            readback(second, w, h)
            order(d["frame_released"], t["tick"], t["resume"], d["recreate_start"],
                  d["recreate_end"], second["acquire_start"], second["unmapped"],
                  second["frame_released"], d["cleanup_start"])
        else:
            require(d["closed"], "closed notification")
            order(d["frame_released"], t["tick"], d["closed_observed"], d["cleanup_start"])
    if case in ("occluded", "popup", "popup_include"):
        require(r["cover_bad"] == 0, "occluder")
    if case == "popup_include":
        require(d["include_secondary"], "secondary window setting")
    if r["diagnostic"]:
        order(d["cpu"], r["sample"]["sample_start"], r["sample"]["done"], d["cleanup_start"])
    require(d["bytes"] == 4*w*h, "output length")
    metrics = {"init_to_cpu": d["cpu"]-d["init"], "request_to_cpu": d["cpu"]-r["request"]}
    if case == "pair":
        metrics["sequential_native_skew"] = d["right"]["native"]-d["left"]["native"]
    else:
        metrics["init_to_native"] = d["native"]-d["init"]
    return metrics


def visibility(frame, full):
    require(frame["attempts"] > 0, "desktop attempts")
    order(frame["observed"], frame.get("miss_start", frame["observed"]),
          frame["marker_start"], frame["marker"])
    if full:
        require(frame["bad"] == 0, "overlay RGB")
        sequence(frame, "marker check_start check_end")
        return frame["check_end"]
    return frame["marker"]


def overlay(r):
    d, case, frames = r["ready"], r["case"], r["frames"]
    require(d["event"] == "ready" and d["pid"] == r["pid"] and d["rect"] == [0]*4
            and d["presents"] == 1, "overlay identity")
    order(r["request"], d["main"])
    sequence(d, "main image_start image_end dim_end window_start window_end compose_start "
                "show_start show_end submit returned observed")
    if r["backend"] == "flip":
        sequence(d, "window_end device_start device_end swap_start swap_end "
                    "upload_start upload_end compose_start")
    w, h = r["box"][2:]
    moves = {"pace": 48, "visual": 24, "fast": 4}[case]
    require(len(frames) == moves + 3, "drag length")
    anchor = (w//4, h//4)
    last = visibility(d, True) if case == "visual" else d["observed"]
    previous = [0]*4
    changes = 0
    for i, f in enumerate(frames):
        require(f["event"] == "frame", "input response")
        order(last, f["trigger"], f["posted"], f["observed"])
        sequence(f, "trigger received updated observed")
        msg, key = (0x201, 1) if i == 0 else (0x200, 1)
        step = min(i, moves)
        x, y = [a + (size//2)*step//moves for a, size in zip(anchor, (w, h))]
        expected = [*anchor, x+1, y+1]
        if i == moves+1:
            msg, key = 0x202, 0
        if i == moves+2:
            msg, key, x, y = 0x100, 0x27, 0, 0
            expected[0] += 1
            expected[2] += 1
        require((f["message"], f["key"], f["xy"]) == (msg, key, x + (y << 16)), "input")
        require(f["rect"] == expected and f["changed"] == (expected != previous), "selection")
        last, previous = f["observed"], expected
        if f["changed"]:
            changes += 1
            sequence(f, "updated submit returned observed")
            full = i >= moves and case != "fast"
            if full or case != "pace":
                last = visibility(f, full)
        else:
            require(f["submit"] is None and f["returned"] is None, "duplicate present")
        require(f["presents"] == 1 + changes + f["paints"], "present count")
    if r["diagnostic"]:
        a, b = r["idle_start"], r["idle_end"]
        require(a["event"] == b["event"] == "idle" and a["presents"] == b["presents"]
                and a["paints"] == b["paints"], "static redraw")
        order(last, r["sample"]["sample_start"], r["sample"]["done"], a["trigger"],
              a["observed"], b["trigger"], b["observed"], r["rest"]["sample_start"])
        last = r["rest"]["done"]
    c = r["cancel"]
    require(c["event"] == "exit" and c["message"] == 0x100 and c["key"] == 27, "Escape")
    require(c["presents"] == 1 + changes + c["paints"], "final presents")
    order(last, c["trigger"], c["received"], c["cleanup_start"], c["cleanup_end"],
          c["observed"], r["exit"])
    metrics = {"request_to_return": d["returned"]-r["request"],
               "first_trigger_to_update": frames[0]["updated"]-frames[0]["trigger"]}
    if case != "pace":
        metrics["request_to_response_marker"] = frames[0]["marker"]-r["request"]
    return metrics


def verify(r, seen):
    require(r["status"] in ("ok", "timeout", "error"), "status")
    if "pid" in r:
        pid, created, freq = identity(r)
        require(min(pid, created, freq) > 0 and (pid, created) not in seen, "identity")
        seen.add((pid, created))
        require(re.fullmatch("[0-9a-f]{64}", r["sha256"]), "image hash")
        sequence(r, "request launched exit")
        order(created, r["exit_filetime"])
        for field in ("sample", "rest"):
            if field in r:
                check_sample(r, r[field])
    if r["status"] != "ok":
        return {}
    require(r["fixture_bad"] == 0 and not r.get("forced") and r["exit_code"] == 0, "lifecycle")
    require(r["diagnostic"] == ("sample" in r), "resource barrier")
    return capture(r) if r["kind"] == "capture" else overlay(r)


def audit(path, seen):
    tallies, values = defaultdict(Counter), defaultdict(lambda: defaultdict(list))
    prior = -1
    for line in path.read_text(encoding="utf-8").splitlines():
        row = json.loads(line)
        key = (row["backend"], row["case"], row["screen"], row["diagnostic"])
        try:
            require(row["seq"] > prior, "sequence")
            prior = row["seq"]
            metrics = verify(row, seen)
        except (ValueError, KeyError, TypeError) as error:
            raise ValueError(f"{path.name} seq={row['seq']} {key}: {error}") from error
        tallies[key][row["status"]] += 1
        for name, ticks in metrics.items():
            values[key][name].append(ticks * 1000 / row["freq"])
    require(tallies, "empty run")
    for key, counts in tallies.items():
        p50 = {name: round(sorted(v)[(len(v)-1)//2], 4) for name, v in values[key].items()}
        print(path.name, *key, dict(counts), "p50_ms", p50)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", nargs="+", type=Path)
    args = parser.parse_args()
    seen = set()
    for path in args.paths:
        audit(path, seen)
    print("Unique process identities", len(seen))
