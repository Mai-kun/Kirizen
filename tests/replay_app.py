"""Replay sanitized Phase 3.1 observations without desktop access or native dependencies."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path


def require(ok, what):
    if not ok:
        raise ValueError(what)


def stats(values):
    data = sorted(values)
    if not data:
        return {"n": 0}
    out = dict(n=len(data), min=data[0], max=data[-1])
    for pct in (50, 95, 99):
        out[f"p{pct}"] = data[(len(data) * pct - 1) // 100]
    return out


def busy(a, b):
    idle, kernel, user = (b[k] - a[k] for k in ("system_idle", "system_kernel", "system_user"))
    total = kernel + user
    require(0 <= idle <= total and total > 0, "system times")
    return round(100 * (total - idle) / total, 3)


def identity(s):
    return s["pid"], s["created"]


def sample(s, expected):
    require(identity(s) == expected and min(expected) > 0, "sample identity")
    require(s["sample_start"] <= s["sample_end"]
            and 0 < s["private_ws"] <= s["ws"] <= s["peak_ws"]
            and 0 < s["private_commit"] <= s["peak_commit"], "sample counters")


def resources(samples):
    return {k: stats(s[k] for s in samples)
            for k in ("private_ws", "ws", "peak_ws", "private_commit", "peak_commit",
                      "threads", "handles")}


def idle(samples, expected, freq):
    require([s["seq"] for s in samples] == list(range(301)), "idle count")
    previous = 0
    for s in samples:
        sample(s, expected)
        require(s["sample_start"] >= previous and s["freq"] == freq, "idle order")
        previous = s["sample_end"]
    a, b = samples[0], samples[-1]
    settle = (a["sample_start"] - a["start"]) / freq
    elapsed = (b["sample_end"] - a["sample_start"]) / freq
    require(settle >= 30 and elapsed >= 300, "idle window")
    cpu = sum(b[k] - a[k] for k in ("kernel_100ns", "user_100ns")) / 10000
    return resources(samples) | dict(
        settle_s=settle, elapsed_s=elapsed, cpu_ms=cpu,
        percent_core=round(cpu / (10 * elapsed), 6),
        within_1_mib=sum(s["private_ws"] <= 1048576 for s in samples),
        longest_gap_s=max((y["sample_start"] - x["sample_start"]) / freq
                          for x, y in zip(samples, samples[1:])),
        host_busy_percent=busy(a, b))


PNG_CASES = {"reverse", "single", "save", "collision"}
NO_DRAG = {"held", "focus", "empty", "paint", "display", "busy", "quit", "terminate"}


def intervals(row, freq):
    a, z = row["request"], row["exit"]
    expected_exit = 43 if row["case"] == "terminate" else 0
    require(row["created"] <= row["exit_filetime"] and row["code"] == expected_exit
            and not row.get("forced"), "worker exit")
    require(a <= row["launched"] <= row["foreground"] <= row["vis_start"]
            <= row["visible"] <= z, "visibility order")
    case = row["case"]
    if case == "terminate":
        require(row["mode"] == "A" and row["visible"] <= row["injected"] <= z
                and "down_start" not in row and "finish" not in row, "controlled termination")
    else:
        require("injected" not in row, "unexpected termination")

    def ms(start, end):
        require(a <= start <= end <= z, "interval order")
        return round((end - start) * 1000 / freq, 6)

    values = dict(visible_ms=ms(a, row["visible"]),
                  visible_read_ms=ms(row["vis_start"], row["visible"]),
                  cpu_ms=(row["user_100ns"] + row["kernel_100ns"]) / 10000)
    if "finish" in row:
        values["finish_to_exit_ms"] = ms(row["finish"][0], z)
    if case not in NO_DRAG:
        require(row["visible"] <= row["down_start"] <= row["down_end"]
                <= row["response_start"] <= row["response"] <= z, "drag order")
        values.update(response_ms=ms(a, row["response"]),
                      response_read_ms=ms(row["response_start"], row["response"]),
                      down_to_response_ms=ms(row["down_start"], row["response"]))
        if case != "lost":
            x, y, u, v = row["points"]
            x0, x1 = sorted((x + 1920 + (case == "reverse"), u + 1920 + (case == "reverse")))
            y0, y1 = sorted((y, v))
            require(row["rect"] == [x0, y0, x1 + 1, y1 + 1]
                    and 0 <= x0 <= x1 < 3840 and 0 <= y0 <= y1 < 1080, "selection")
            worker = row["worker"]
            sample(worker, identity(row))
            require(row["response"] <= worker["sample_start"] <= worker["sample_end"]
                    <= row["finish"][0], "worker sample interval")
    if case == "paint":
        require(row["paint"], "repaint")
    if case == "held":
        require(row["predown"][0] <= a < row["visible"] <= row["release"][0]
                <= row["finish"][0] and "down_start" not in row, "orphan release")
    if case == "busy":
        require(row["duplicate"] == 2, "duplicate worker")
    if case == "collision":
        require(row["preserved"], "existing file")
    if case in PNG_CASES | {"cancel_save"}:
        require(row["rgb"] and row["index"] == 37
                and row["finish"][0] <= row["dialog"] <= row["opened"] <= z,
                "save interaction")
        values["open_ms"] = ms(row["finish"][0], row["opened"])
    if case in PNG_CASES:
        require(row.get("decoded") and row["size"] > 0
                and row["opened"] <= row["submitted"] <= row["published"] <= z, "decoded PNG")
        values["submit_to_file_ms"] = ms(row["submitted"], row["published"])
    else:
        require("decoded" not in row and "published" not in row, "unexpected file")
    if row["mode"] == "control":
        t = row["result"]
        require(identity(t) == identity(row) and t["bad"] == 0 and "cancel" in t
                and t["main"] <= t["frozen"] <= t["submit"] <= row["visible"], "control")
        values.update(main_ms=ms(a, t["main"]), pixels_ms=ms(a, t["frozen"]))
    if "timing" in row:
        t = row["timing"]
        require(a <= t["main"] <= t["capture"] <= t["pixels"] <= t["submit"] <= row["visible"]
                <= t["closed"] <= t["exit"] <= z, "worker markers")
        values.update(main_ms=ms(a, t["main"]), pixels_ms=ms(a, t["pixels"]),
                      capture_ms=ms(t["capture"], t["pixels"]))
        if case in PNG_CASES | {"cancel_save"}:
            require(row["finish"][0] <= t["crop"] <= t["cropped"] <= t["closed"]
                    <= row["opened"], "crop markers")
            values["crop_ms"] = ms(t["crop"], t["cropped"])
        else:
            require("crop" not in t, "unexpected crop")
        if case in PNG_CASES:
            require(t["closed"] <= t["save"] <= t["saved"] <= t["exit"], "PNG markers")
            values["encode_and_publish_ms"] = ms(t["save"], t["saved"])
        else:
            require("save" not in t, "unexpected save")
    if "timing" in row or "result" in row:
        require(t["submit"] <= t["returned"] <= z, "submission")
        values["submit_ms"] = ms(a, t["submit"])
        values["return_ms"] = ms(a, t["returned"])
        pixels = t["pixels"] if "timing" in row else t["frozen"]
        values["pixels_to_submit_ms"] = ms(pixels, t["submit"])
    return values


def describe(rows, freq):
    values = defaultdict(list)
    counters = Counter(r["status"] for r in rows)
    for r in rows:
        if r["status"] == "ok":
            for name, value in intervals(r, freq).items():
                values[name].append(value)
    result = dict(attempts=len(rows), successes=counters["ok"],
                  errors=len(rows) - counters["ok"],
                  timeouts=sum(r.get("reason") in ("TimeoutError", "TimeoutExpired") for r in rows),
                  decoded=sum(bool(r.get("decoded")) for r in rows))
    for name in ("response_ms", "visible_ms", "submit_ms"):
        if values.get(name):
            result[name + "_le"] = {str(limit): sum(v <= limit for v in values[name])
                                    for limit in (16.7, 50)}
    for name, readings in values.items():
        result[name] = stats(readings)
    workers = [r["worker"] for r in rows if "worker" in r]
    if workers:
        result["worker"] = resources(workers)
    sampled = [r for r in rows if "listener" in r]
    if sampled:
        result["listener"] = resources([r["listener"] for r in sampled])
        result["combined"] = {name: stats(r["worker"][name] + r["listener"][name] for r in sampled)
                              for name in ("private_ws", "private_commit")}
    return result


def replay(path):
    rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    if not rows:
        return dict(complete=False, attempted=0)
    host = rows[0]
    require(host["kind"] == "host", "host")
    hz, suite = host["freq"], host["suite"]
    require(hz > 0 and [(d["x"], d["y"], d["w"], d["h"], d["color"])
                        for d in host["displays"]] == [(0, 0, 1920, 1080, "SDR"),
                                                       (-1920, 0, 1920, 1080, "SDR")], "host")
    trials = [r for r in rows if r["kind"] == "trial"]
    failures = [r["seq"] for r in trials if r["status"] != "ok"]
    result = dict(suite=suite, complete=rows[-1]["kind"] == "end",
                  attempted=len(trials), failed_sequences=failures)
    if not result["complete"]:
        # An interrupted study stays separate. Never count its prefix as a complete batch.
        result["partial"] = describe(trials, hz)
        result["issues"] = [[r["seq"], r.get("reason"), r.get("detail")]
                            for r in trials if r["status"] != "ok"]
        return result
    schedules = {
        "smoke": [("B", case) for case in ("reverse", "single", "collision", "cancel_save",
                  "paint", "focus", "display", "lost", "held", "empty", "save")],
        "paired": [(mode, "fast") for mode in ("control", "B", "B", "control")] * 10,
        "direct": [("B", "fast")] * 20,
        "resident": [("A", case) for case in ("busy", "reverse", "single", "quit")],
        "recovery": [("A", "terminate"), ("A", "fast")],
        "idle": ([("A", "fast")] * 9 + [("A", "save")]) * 10,
    }
    require([(r["mode"], r["case"]) for r in trials] == schedules[suite], "trial order")
    result["host_busy_percent"] = busy(host["before"], rows[-1]["after"])
    starts = [r["initial"] for r in rows if r["kind"] == "registration"]
    stops = [r for r in rows if r["kind"] == "resident"]
    expected = {"resident": 2, "idle": 1, "recovery": 1}.get(suite, 0)
    require(len(starts) == len(stops) == expected, "registration")
    for s, z in zip(starts, stops):
        sample(s, identity(z))
        require(z["code"] == 0 and z["request"] < s["sample_start"] < z["exit"]
                and z["exit_filetime"] >= z["created"], "listener exit")

    def one(name):
        record, = (r for r in rows if r["kind"] == name)
        return record

    if suite == "resident":
        require(one("collision")["code"] == 1 and one("missing")["pid"] == starts[1]["pid"]
                and "quit" in trials[-1], "listener checks")
    if suite == "recovery":
        require(trials[0]["exit"] < trials[1]["request"] < trials[1]["exit"] < stops[0]["exit"]
                and "listener" in trials[1] and "shutdown" in stops[0], "worker recovery")
    if suite == "idle":
        result["cycles_busy_percent"] = busy(one("pre_cycles")["before"], one("post_cycles")["after"])
        for phase in ("before", "after"):
            subset = [r for r in rows if r["kind"] == "idle" and r["phase"] == phase]
            result[phase] = idle(subset, identity(starts[0]), hz)
            require(subset[-1]["sample_end"] < trials[0]["request"] if phase == "before"
                    else subset[0]["start"] >= trials[-1]["exit"], "idle overlap")

    previous, seen = 0, set()
    groups = defaultdict(list)
    for seq, row in enumerate(trials):
        require(row["seq"] == seq and row["freq"] == hz, "sequence")
        name = row["mode"] if suite == "paired" else row["case"] if suite == "idle" else suite
        groups[name].append(row)
        if row["status"] != "ok":
            continue
        require(identity(row) not in seen and previous < row["request"], "overlap")
        previous = row["exit"]
        seen.add(identity(row))
        if "listener" in row:
            sample(row["listener"], identity(starts[0]))
            require(row["worker"]["sample_end"] <= row["listener"]["sample_start"]
                    <= row["listener"]["sample_end"] <= row["finish"][0], "listener sample")
        if row["mode"] == "A":
            require(starts[0]["sample_end"] < row["request"]
                    and row["created"] >= starts[0]["created"]
                    and row["pid"] != starts[0]["pid"], "listener age")
            require(("listener" in row) == ("worker" in row), "combined snapshot")
    result["groups"] = {name: describe(group, hz) for name, group in groups.items()}
    if suite == "paired":
        diffs = defaultdict(list)
        for i in range(0, len(trials), 2):
            x, y = sorted(trials[i:i+2], key=lambda r: r["mode"])
            require(x["mode"] == "B" and y["mode"] == "control"
                    and x["index"] == y["index"] and x["points"] == y["points"], "matched inputs")
            if x["status"] == y["status"] == "ok":
                for endpoint in ("visible", "response"):
                    delta = (x[endpoint] - x["request"]) - (y[endpoint] - y["request"])
                    diffs[endpoint].append(round(delta * 1000 / hz, 6))
        result["B_minus_control_ms"] = {
            k: stats(v) | {"B_earlier": sum(t < 0 for t in v)} for k, v in diffs.items()}
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+", type=Path)
    args = parser.parse_args()
    print(json.dumps({p.name: replay(p) for p in args.logs}, indent=2, sort_keys=True))
