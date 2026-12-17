"""Replay the two complete Phase 3.2 release comparisons without desktop access."""
import argparse
import json
from pathlib import Path

from replay_app import busy, describe, identity, require, resources, sample, stats


def cpu_ms(row):
    return (row["kernel_100ns"] + row["user_100ns"]) / 10_000


def replay(directory, mode):
    path = directory / (mode + ".jsonl")
    host, *records, end = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    hz = host["freq"]
    require(host["kind"] == "host" and hz > 0 and end["kind"] == "end", "incomplete study")
    require([(d["x"], d["y"], d["w"], d["h"], d["color"]) for d in host["displays"]]
            == [(0, 0, 1920, 1080, "SDR"), (-1920, 0, 1920, 1080, "SDR")], "display geometry")
    resident = mode == "resident"
    trials = [r for r in records if r["kind"] == "trial"]
    # Direct order AB BA, resident order in five-activation blocks AB BA.
    order = [(n, v) for n in range(20) for v in ((31, 32) if n % 2 == 0 else (32, 31))]
    if resident:
        order = [(n, v) for start, v in [(0, 31), (0, 32), (5, 32), (5, 31)]
                 for n in range(start, start + 5)]
    require([(r["seq"], r["version"]) for r in trials] == order, "trial schedule")
    kinds = (["registration"] + ["trial"] * 5 + ["resident"]) * 4 if resident else ["trial"] * 40
    require([r["kind"] for r in records] == kinds, "listener schedule")
    seen = set()
    previous = 0
    starts = {31: [], 32: []}
    stops = {31: [], 32: []}
    for row in records:
        if row["kind"] == "registration":
            initial = row["initial"]
            require(identity(initial) not in seen, "repeated listener identity")
            seen.add(identity(initial))
            continue
        if row["kind"] == "resident":
            sample(initial, identity(row))
            require(row["code"] == 0 and row["created"] <= row["exit_filetime"]
                    and row["request"] < row["ready"] <= initial["sample_start"]
                    and previous <= row["shutdown"][0] <= row["exit"], "listener exit")
            starts[version].append(initial)
            stops[version].append(row)
        else:
            version = row["version"]
            require(row["mode"] == mode and row["case"] == "fast" and row["status"] == "ok"
                    and row["freq"] == hz and row["index"] == row["seq"] + 45
                    and row["points"] == [-170, 250, 195, 460]
                    and "timing" not in row and "result" not in row, "workload mismatch")
            require(identity(row) not in seen and previous < row["request"], "worker overlap")
            seen.add(identity(row))
            require(("listener" in row) == resident, "wrong topology")
            if resident:
                listener = row["listener"]
                sample(listener, identity(initial))
                require(initial["created"] <= row["created"] and initial["pid"] != row["pid"]
                        and initial["sample_end"] < row["request"]
                        and row["worker"]["sample_end"] <= listener["sample_start"]
                        and listener["sample_end"] <= row["finish"][0], "listener sample order")
        previous = row["exit"]

    report = {"host_busy_percent": busy(host["before"], end["after"])}
    for v in (31, 32):
        group = [r for r in trials if r["version"] == v]
        # describe also checks timing bounds, sample identities, geometry and exit.
        summary = describe(group, hz)
        report[str(v)] = summary
        summary["host_busy_percent_per_trial"] = stats(busy(r["before"], r["after"]) for r in group)
        summary["response_fraction"] = {k: n / len(group) for k, n in summary["response_ms_le"].items()}
        worker_cpu = sum(cpu_ms(r) for r in group)
        listener_cpu = sum(cpu_ms(r) for r in stops[v])
        summary["lifetime_cpu_ms"] = dict(workers=worker_cpu, listeners=listener_cpu,
                                          aggregate=worker_cpu + listener_cpu)
        if resident:
            summary["listener_initial"] = resources(starts[v])
            summary["combined"]["sample_span_ms"] = stats(
                (r["listener"]["sample_end"] - r["worker"]["sample_start"]) * 1000 / hz
                for r in group)

    pairs = {(r["seq"], r["version"]): r for r in trials}
    # Keep every row in the totals above. A compiler visible at the end
    # flags *both* members of that pair for separate interpretation.
    flagged = {r["seq"] for r in trials if r["compiler_after"]}
    report["compiler_after_sequences"] = sorted(flagged)
    for name, sequences in (("matched", {r["seq"] for r in trials} - flagged), ("possible_overlap", flagged)):
        if not sequences:
            continue
        category = {}
        for v in (31, 32):
            rows = [pairs[n, v] for n in sorted(sequences)]
            category[str(v)] = describe(rows, hz)
            category[str(v)]["host_busy_percent_per_trial"] = stats(
                busy(r["before"],r["after"]) for r in rows)
        for endpoint in ("response", "visible"):
            def ticks(n, v):
                row = pairs[n, v]
                return row[endpoint] - row["request"]
            differences = [round((ticks(n, 32) - ticks(n, 31)) * 1000 / hz, 6)
                           for n in sequences]
            category[endpoint + "_32_minus_31_ms"] = stats(differences) | {
                "32_earlier": sum(t < 0 for t in differences), "ties": differences.count(0)}
        report[name] = category
    return report


def idle_resources(directory):
    host, *records, end = [json.loads(line) for line in
                           (directory / "resources.jsonl").read_text(encoding="utf-8").splitlines()]
    require(host["suite"] == "resources" and end["kind"] == "end", "incomplete resources")
    report = {}
    for tray in (False, True):
        start, *group, stop = records[:28]
        records = records[28:]
        require(start["kind"]=="registration" and stop["kind"]=="resident" and
                stop["code"]==0 and identity(start["initial"])==identity(stop), "registration")
        require(group[-1]["kind"]=="post" and group[-1]["tray"]==tray, "post-work snapshot")
        cycles = group[10:15]
        require([r["case"] for r in cycles]==["fast","save","fast","fast","save"],"cycle order")
        for r in cycles:
            require(r["tray"]==tray and r["code"]==0 and r["kind"]=="cycle", "cycle status")
            sample(r["listener"],identity(stop))
            sample(r["worker"],identity(r))
            require(r["case"]!="save" or r["decoded"],"PNG decode")
        result = {"decoded":sum(r.get("decoded",False) for r in cycles),
                  "listener_active":resources([r["listener"] for r in cycles])}
        for phase, rows in (("before",group[:10]),("after",group[15:25])):
            for i,r in enumerate(rows):
                require(r["phase"]==phase and r["tray"]==tray and r["n"]==i,"rest schedule")
                sample(r,identity(stop))
            first,last=rows[0],rows[-1]
            since = cycles[-1]["exit"] if phase=="after" else start["initial"]["sample_end"]
            require(first["sample_start"]-since>=30*host["freq"], "idle settle")
            require(last["sample_end"] < (stop["shutdown"][0] if phase=="after" else cycles[0]["request"]), "idle overlap")
            result[phase] = resources(rows) | {
                "cpu_ms":cpu_ms(last)-cpu_ms(first),
                "within":sum(r["private_ws"]<=1048576 for r in rows),
                "elapsed":(last["sample_end"]-first["sample_start"])/host["freq"]}
        report["tray" if tray else "minimal"]=result
    require(not records,"extra listener")
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    result = {mode: replay(args.directory, mode) for mode in ("direct", "resident")}
    result["resources"] = idle_resources(args.directory)
    print(json.dumps(result, indent=2, sort_keys=True))
