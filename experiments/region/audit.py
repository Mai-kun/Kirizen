"""Offline independent replay. Checks event evidence, never receives image data."""

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path


def require(ok, label):
    if not ok:
        raise ValueError(label)


def order(*values):
    require(all(a <= b for a, b in zip(values, values[1:])), f"order {values}")


def sequence(obj, names):
    order(*(obj[k] for k in names.split()))


def distribution(numbers):
    """Nearest ranks using integer arithmetic, with explicit denominator."""
    data = sorted(numbers)
    if not data:
        return {}
    n = len(data)
    return {"n": n, "min": data[0], "max": data[-1],
            **{f"p{p}": data[(p * n + 99) // 100 - 1] for p in (50, 95, 99)}}


def capture(d):
    require(d["event"] == "result" and d["pid"] > 0 and not d.get("error"), "worker")
    require(d["bounds"] == [-1920, 0, 3840, 1080] and d["bad"] == 0, "source")
    sequence(d, "main discovery discovered capture_start dib_start dib blit_start "
                "blit_end flush transfer_start frozen dim_start dim_end window_start "
                "window_end show submit returned focused closed cleanup")
    require(d["presents"] >= 1 + d["paints"] and d["paints"] >= 0, "present count")
    require(("cancel" in d) != ("confirm" in d), "exactly one outcome")
    if "down" in d:
        sequence(d, "focused down updated first_change_return closed")
        require(d["presents"] >= 2 + d["paints"], "changed presentation")
    if "cancel" in d:
        sequence(d, "focused cancel closed")
        require(not {"crop", "rect", "crop_bad", "bytes"}.intersection(d), "cancel output")
    else:
        sequence(d, "down up confirm closed crop cleanup")
        x0, y0, x1, y1 = d["rect"]
        require(0 <= x0 < x1 <= d["bounds"][2] and
                0 <= y0 < y1 <= d["bounds"][3], "crop bounds")
        require(d["bytes"] == 4 * (x1 - x0) * (y1 - y0) and d["crop_bad"] == 0,
                "crop bytes and RGB")


def pilot(row, fixed=False):
    sequence(row, "request launched vis_start visible down_start down_end "
                  "move_start move_end response_start response cancel_start "
                  "cancel_end dismissed")
    for kind, after in (("vis", "request"), ("response", "move_start")):
        if row[kind + "_misses"]:
            order(row[after], row[kind + "_last_miss"], row[kind + "_start"])
    delay = 0 if fixed else (0, 4, 8, 0, 10, 20, 40, 80, 120, 160)[row["pair"]]
    require(row["delay_ms"] == delay, "paired offset")
    if fixed or row["pair"] >= 3:
        order(*row["preposition"], row["request"])
        first, second = row["steps"]
        order(row["down_end"], *first, *second, row["move_start"])
        require(row["last_classification"] == {
            "exterior_dim": 4, "interior_source": 2, "interior_near": 2, "interior_dim": 0,
        }, "diagnostic marker classification")


def sample(s):
    require(s["created"] > 0 and s["pid"] > 0, "sample identity")
    order(s["sample_start"], s["sample_end"])
    order(1, s["private_ws"], s["ws"], s["peak_ws"])
    require(s["private_commit"] <= s["peak_commit"], "private commit")
    require(s["threads"] and s["handles"], "live subject")


def ident(d):
    return d["pid"], d["created"]


def handle_snapshot(d, owner):
    require(ident(d) == owner, "foreign handle snapshot")
    order(d["start"], d["end"])
    if d["types"] is None:
        require("unavailable" in d, "missing snapshot reason")
    else:
        require(sum(d["types"].values()) == d["before"] == d["after"],
                "unstable handle count")


def attempts(rows, seen):
    """Reconstruct role chronology without treating failed scenarios as missing rows."""
    host = rows[0]
    require(host["kind"] == "host" and host["freq"] > 0, "batch metadata")
    require(len(bytes.fromhex(host["sha"])) == 32, "worker binary hash")
    require([(m["x"], m["y"], m["w"], m["h"]) for m in host["displays"]] ==
            [(0, 0, 1920, 1080), (-1920, 0, 1920, 1080)], "layout")
    prior_exit = index = -1
    active = None
    idle = defaultdict(list)
    for r in rows[1:]:
        kind = r["kind"]
        if kind in ("trial", "registration", "collision", "active_quit") and r.get("created"):
            require(ident(r) not in seen, "duplicate process identity")
            seen.add(ident(r))
        if kind == "registration":
            require(active is None and r["registered"]["pid"] == r["pid"], "registration")
            active = ident(r)
            sample(r["initial"])
            require(ident(r["initial"]) == active, "registration sample identity")
            order(r["request"], r["registered"]["qpc"], r["initial"]["sample_start"])
        elif kind == "resident":
            require(active == ident(r) and r["code"] == 0 and not r.get("forced"), "quit")
            sample(r["last"])
            require(ident(r["last"]) == active, "quit sample identity")
            order(r["last"]["sample_end"], r["quit"]["qpc"], r["exit"])
            order(r["created"], r["exit_filetime"])
            active = None
        elif kind == "handles":
            sample(r["memory"])
            require(ident(r["memory"]) == active, "listener memory identity")
            handle_snapshot(r["objects"], active)
        elif kind == "collision":
            require(active and r["code"] != 0 and r["error"]["code"] == 1409, "collision")
        elif kind == "missing":
            require(active and r["error"]["step"] == "launch", "missing worker")
        elif kind == "active_quit":
            require(active is None, "parallel listener")
            active_quit(r, seen)
            order(prior_exit, r["request"])
            prior_exit = r["exit"]
        elif kind == "idle":
            require(active == ident(r), "idle identity")
            series = idle[r["phase"]]
            require(r["seq"] == len(series), "idle index")
            sample(r)
            if series:
                order(series[-1]["sample_end"], r["sample_start"])
            else:
                require(r["sample_start"] - r["start"] >= 30 * r["freq"], "settle")
            series.append(r)
        elif kind == "trial":
            require(r["status"] in ("ok", "timeout", "error"), "trial outcome")
            require(r["seq"] > index and r["freq"] == host["freq"], "sequence")
            index = r["seq"]
            if "request" in r:
                order(prior_exit, r["request"])
            if "exit" in r:
                prior_exit = r["exit"]
            if r["status"] == "ok":
                trial(r, active, fixed=bool(host.get("preflight")))
            else:
                require("reason" in r, "unclassified failure")
            if "duplicate" in r:
                extra = ident(r["duplicate"])
                require(extra not in seen, "duplicate-control identity")
                seen.add(extra)
        else:
            require(kind == "end", "unknown event")
    for phase, series in idle.items():
        length = (series[-1]["sample_start"] - series[0]["sample_start"]) / host["freq"]
        print(phase, len(series), "span_s", round(length, 4), "private_ws",
              distribution(s["private_ws"] for s in series), "under_limit",
              sum(s["private_ws"] <= 1048576 for s in series))
    if rows[-1]["kind"] == "end":
        require(active is None, "unfinished listener")
        if host["suite"] == "qualify":
            require({phase: len(series) for phase, series in idle.items()}
                    == {"before": 301, "after": 301}, "idle series")


def active_quit(r, seen):
    registration, launch, result = r["registered"], r["launch"], r["result"]
    require(registration["pid"] == r["pid"] and registration["tid"] > 0, "quit owner")
    require(launch["pid"] == r["done"]["pid"] == result["pid"] != r["pid"], "quit worker")
    require(result["created"] == r["worker_created"] and ident(result) not in seen,
            "quit worker identity")
    seen.add(ident(result))
    require(not r.get("forced") and r["code"] == r["done"]["code"] == 0, "active exit")
    require("cancel" in result and "crop" not in result, "active cancellation")
    capture(result)
    order(r["created"], r["worker_created"], r["exit_filetime"])
    order(r["request"], registration["qpc"], r["launch_trigger"][0], launch["hotkey"],
          launch["start"], result["main"], result["show"], r["foreground"],
          r["vis_start"], r["visible"], r["shutdown"][0], result["cancel"],
          result["cleanup"], r["done"]["qpc"], r["quit"]["qpc"], r["exit"])
    order(launch["start"], launch["end"], launch["observed"], r["foreground"])
    order(*r["shutdown"], r["quit"]["observed"], r["exit"])


def trial(r, active, fixed=False):
    mode, case = r["mode"], r["case"]
    require(not r.get("forced"), "forced exit")
    sequence(r, "request launched")
    if case == "reference":
        pilot(r, fixed)
        require(r["points"] == [348, 455, 923, 825], "pilot pointer")
        if mode == "S":
            return
    else:
        require(mode in ("A", "B") and r["code"] == (43 if case == "crash" else 0),
                "exit code")
        sequence(r, "request foreground vis_start visible exit")
        order(r["created"], r["exit_filetime"])
    if mode == "A":
        launch, done = r["launch"], r["done"]
        require(active and launch["pid"] == done["pid"] == r.get("pid", done["pid"]),
                "worker match")
        require(done["code"] == (43 if case == "crash" else 0), "worker completion")
        sequence(launch, "hotkey start end")
        order(r["request"], launch["hotkey"], done["qpc"])
    if case == "crash":
        return
    if "worker" in r:
        sample(r["worker"])
        require(ident(r) == ident(r["worker"]), "active sample identity")
    if "listener" in r:
        sample(r["listener"])
        require(active == ident(r["listener"]), "listener sample identity")
    if "active_handles" in r:
        handle_snapshot(r["active_handles"], active)
        order(r["response"], r["active_handles"]["start"],
              r["active_handles"]["end"], r["finish"][0])
    if case == "manual":
        require(not r["args"], "manual args")
        sequence(r, "visible down_start down_end response_start response exit")
        return
    d = r["result"]
    capture(d)
    require(ident(d) == ident(r), "worker PID and creation FILETIME")
    order(r["request"], d["main"], d["cleanup"], d["observed"])
    if case == "reference":
        require("cancel" in d, "pilot cancellation")
        return
    order(d["cleanup"], r["exit"])
    if "initial_bad" in r:
        require(r["initial_bad"] == r["selected_bad"] == 0, "desktop RGB")
    if "down_start" in r:
        sequence(r, "down_start down_end response_start response exit")
        order(r["down_start"], d["down"], d["updated"], r["response"])
        order(r["response"], *r["up"])
    if case == "busy":
        require(d["pid"] == r["busy"]["pid"], "busy PID")
    if case == "duplicate":
        require(r["duplicate"]["error"] == "busy", "mutex")
    if case == "held":
        order(*r["predown"], r["request"], r["visible"], *r["move"], *r["release"],
              *r["finish"], r["exit"])
        require(not r["fixture_up"] and not {"down", "up", "updated"} & d.keys()
                and d["presents"] == 1 + d["paints"], "orphan button")
    if r["confirm"]:
        x, y, u, v = r["points"]
        rect = [1920 + min(x, u), min(y, v), 1921 + max(x, u), max(y, v) + 1]
        require(d["rect"] == rect == r["expected"], "desktop transform")
        order(r["finish"][0], d["confirm"])
    else:
        require("cancel" in d, "expected cancellation")


def check_summary(saved, rows):
    """Recompute key distributions independently of analyze_region and phase1."""
    groups = defaultdict(list)
    idle = defaultdict(list)
    trials = []
    checked = 0
    for r in rows:
        if r["kind"] == "trial":
            groups[f'{r["mode"]}/{r["variant"]}/{r["case"]}'].append(r)
            trials.append(r)
        if r["kind"] == "idle":
            idle[r["phase"]].append(r)

    def totals(batch):
        counts = Counter(r["status"] for r in batch)
        return dict(attempted=len(batch), successful=counts["ok"],
                    failed=counts["error"], timeouts=counts["timeout"])

    require(saved["total"] == totals(trials), "batch counts")
    require(groups.keys() == saved["groups"].keys(), "missing groups")
    for key, batch in groups.items():
        s = saved["groups"][key]
        require(totals(batch).items() <= s.items(), "group counts")
        good = [r for r in batch if r["status"] == "ok" and "response" in r]
        for marker in ("visible", "response", "returned", "main", "flush", "frozen"):
            field = f"request_{marker}"
            values = []
            for r in good:
                scope = r if marker in {"visible", "response"} else (
                    {} if r["case"] == "reference" else r.get("result", {}))
                if marker in scope:
                    values.append(round((scope[marker] - r["request"]) * 1000 / r["freq"], 6))
            if not values:
                require(field not in s, "unexpected measurements")
                continue
            require(distribution(values) == s[field], field)
            if marker in {"visible", "response", "returned"}:
                for ms in (16.7, 50):
                    require(sum(v <= ms for v in values) == s[field + "_le_" + str(ms)],
                            "threshold mismatch")
            checked += 1
    for phase, series in idle.items():
        s = saved["idle"][phase]
        require(s["met"] == sum(x["private_ws"] <= 1048576 for x in series), "idle target")
        for field in ("private_ws", "private_commit", "ws", "threads", "handles"):
            require(distribution(x[field] for x in series) == s[field], "idle counters")
            checked += 1
    return checked


def replay(path, seen, summaries=None):
    rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    try:
        attempts(rows, seen)
    except (ValueError, KeyError) as error:
        raise ValueError(f"{path.name}: {error}") from error
    trials = [r for r in rows if r["kind"] == "trial"]
    print(path.name, "complete" if rows[-1]["kind"] == "end" else "partial",
          dict(Counter(r["status"] for r in trials)))
    groups = defaultdict(list)
    for r in trials:
        group = groups[(r["mode"], r["variant"], r["case"])]
        if rows[0]["suite"] != "overhead" and r["status"] == "ok" and "response" in r:
            group.append((r["response"] - r["request"]) * 1000 / r["freq"])
    for k, values in groups.items():
        if values:
            print(*k, "request_to_response_ms", distribution(values))
            if rows[0]["suite"] == "modes":
                print("within_50", sum(v <= 50 for v in values),
                      "within_16.7", sum(v <= 16.7 for v in values))
    return check_summary(summaries[path.stem], rows) if summaries is not None else 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw", nargs="*", type=Path)
    parser.add_argument("--summary", type=Path, help="check saved counts and key statistics")
    args = parser.parse_args()
    files = args.raw or sorted(Path(__file__).with_name("evidence").glob("*.jsonl"))
    require(files, "no raw evidence")
    identities = set()
    summaries = json.loads(args.summary.read_text(encoding="utf-8")) if args.summary else None
    checks = sum(replay(path, identities, summaries) for path in files)
    print("Distinct process identities", len(identities))
    if summaries is not None:
        print("Distributions checked", checks)
