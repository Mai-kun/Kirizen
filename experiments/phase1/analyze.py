"""Reproduce one run's descriptive summary. Times in ms, sizes in bytes."""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path


def stats(values):
    """Nearest-rank quantiles, including for even sample counts."""
    data = sorted(values)
    if not data:
        return {"n": 0}
    out = {"n": len(data), "min": data[0], "max": data[-1]}
    for pct in (50, 95, 99):
        out[f"p{pct}"] = data[(len(data) * pct - 1) // 100]
    return out


def counts(rows):
    statuses = Counter(r["status"] for r in rows)
    return dict(attempted=len(rows), successful=statuses["ok"],
                failed=len(rows) - statuses["ok"] - statuses["timeout"],
                timeouts=statuses["timeout"])


def elapsed(r, start, end):
    return (r[end] - r[start]) * 1000 / r["freq"]


def load_percent(a, b):
    # GetSystemTimes includes idle in kernel time. Do not average quantized
    # sub-tick percentages across short launches.
    idle, kern, user = (b[k] - a[k] for k in ("system_idle", "system_kernel", "system_user"))
    total = kern + user
    return round(100 * (total - idle) / total, 4) if total and 0 <= idle <= total else None


def identity(row):
    return row["pid"], row["created"]


def validate(row):
    """Reject uncorrelated success records. Failed attempts remain in counts."""
    if row["status"] != "ok":
        return
    if min(*identity(row), row["freq"]) <= 0:
        raise ValueError("Invalid process identity or QPC frequency")
    kind = row["kind"]
    if kind == "startup":
        if not (row["request"] <= row["launch_start"] <= row["launch_end"]
                <= row["read_start"] <= row["received"] <= row["exit"]
                and row["launch_start"] <= row["main"] <= row["ready"] <= row["received"] + 1
                and row["created"] <= row["exit_filetime"]
                and row["pid"] == row["child_pid"] and row["exit_code"] == 0):
            raise ValueError("Startup correlation failed")
        if row["stage"] == "diagnostic":
            snap = row["counters"]
            if identity(snap) != identity(row) or not (
                    row["received"] <= snap["sample_start"] <= snap["sample_end"] <= row["exit"]):
                raise ValueError("Wrong diagnostic process or sample interval")
    if kind == "sample" and not (
            0 < row["private_ws"] <= row["ws"] <= row["peak_ws"]
            and row["sample_start"] <= row["sample_end"]):
        raise ValueError("Invalid resource counters")
    if kind == "dispatch" and not (
            row["trigger"] <= row["received"] + 1
            and row["received"] <= row["processed"] <= row["observed"] + 1):
        raise ValueError("Dispatch correlation failed")


def costs(rows, pairs):
    return {f"{a}_to_{b}_ms": stats(elapsed(r, a, b) for r in rows) for a, b in pairs}


def resources(rows):
    result = {k: stats(r[k] for r in rows) for k in (
        "private_ws", "native_private_ws", "ws", "peak_ws", "private_commit",
        "peak_commit", "threads", "handles", "faults", "reads", "read_bytes"
    )}
    result["observer_sample_ms"] = stats(elapsed(r, "sample_start", "sample_end") for r in rows)
    result["above_1_MiB"] = sum(r["private_ws"] > 1048576 for r in rows)
    result["private_counter_disagreements"] = sum(
        r["native_private_ws"] != r["private_ws"] for r in rows
    )
    if len(rows) > 1:
        a, b = rows[0], rows[-1]
        result["period_ms"] = stats((y["sample_start"] - x["sample_start"]) * 1000 / a["freq"]
                                    for x, y in zip(rows, rows[1:]))
        duration = (b["sample_start"] - a["sample_start"]) * 1000 / a["freq"]
        if result["period_ms"]["min"] <= 0:
            raise ValueError("Resource timestamps not increasing")
        result["duration_ms"] = duration
        result["system_busy_pct"] = load_percent(a, b)
        delta = {key: b[key] - a[key] for key in
                 ("user_100ns", "kernel_100ns", "cycles", "faults", "context_switches")}
        result["delta"] = delta
        result["cpu_ms"] = (delta["user_100ns"] + delta["kernel_100ns"]) / 10000
        result["one_cpu_pct"] = 100 * result["cpu_ms"] / duration
    return result


def creation_offsets(row):
    """Two estimates only. FILETIME granularity and clock changes can dominate."""
    for key in ("anchor_before", "anchor_after"):
        lo, utc, hi = row[key]
        if lo > hi:
            raise ValueError("Invalid clock bracket")
        yield (((lo + hi) / 2 - row["request"]) * 1000 / row["freq"]
               + (row["created"] - utc) / 10000)


def batch_busy(rows):
    """Include gaps between launches, including observer work."""
    end = {k.removesuffix("_end"): v for k, v in rows[-1].items()
           if k.startswith("system_") and k.endswith("_end")}
    return load_percent(rows[0], end)


def startup_summary(rows):
    if len({r["sha256"] for r in rows}) != 1:
        raise ValueError("Mixed binaries")
    successful = [r for r in rows if r["status"] == "ok"]
    if len(set(map(identity, successful))) != len(successful):
        raise ValueError("Reused launch identity")
    groups, pairs = defaultdict(list), defaultdict(dict)
    for r in rows:
        groups[r["stage"] + "_" + r["storage"]].append(r)
        if r["stage"] == "warm" and r["status"] == "ok":
            if r["storage"] in pairs[r["pair"]]:
                raise ValueError("Duplicate launch pair member")
            pairs[r["pair"]][r["storage"]] = elapsed(r, "request", "ready")
    out = {}
    for key, group in groups.items():
        good = [r for r in group if r["status"] == "ok"]
        out[key] = counts(group) | costs(good, [
            ("request", "launch_start"), ("launch_start", "launch_end"),
            ("request", "main"), ("launch_start", "main"), ("main", "ready"),
            ("launch_end", "main"),  # Signed. Execution can overlap the launch API.
            ("request", "ready"), ("ready", "received"), ("request", "received"),
            ("received", "exit"), ("request", "exit")
        ])
        estimates = [tuple(creation_offsets(r)) for r in good]
        out[key].update(
            main_before_launch_return=sum(r["main"] < r["launch_end"] for r in good),
            os_lifetime_ms=stats((r["exit_filetime"] - r["created"]) / 10000 for r in good),
            request_to_creation_estimate_ms=stats(a for a, _ in estimates),
            anchor_disagreement_ms=stats(abs(a - b) for a, b in estimates),
            creation_estimates_outside_api=sum(
                not (elapsed(r, "request", "launch_start") <= a
                     <= elapsed(r, "request", "launch_end"))
                for (a, _), r in zip(estimates, good)),
        )
    out["paired_hdd_minus_ssd_ready_ms"] = stats(
        p["hdd"] - p["ssd"] for p in pairs.values() if "hdd" in p and "ssd" in p
    )
    out["system_busy_pct"] = batch_busy(rows)
    warm = [r for r in rows if r["stage"] == "warm"]
    if warm:
        out["warm_system_busy_pct"] = batch_busy(warm)
    return out


def summarize(rows):
    if not rows or len({r["freq"] for r in rows}) != 1:
        raise ValueError("Expected one nonempty run at a single QPC frequency")
    by_kind = defaultdict(list)
    for r in rows:
        validate(r)
        by_kind[r["kind"]].append(r)
    out = {"records": {k: counts(group) for k, group in by_kind.items()},
           "percentiles": "nearest rank, descriptive only"}
    if "startup" in by_kind:
        out["startup"] = startup_summary(by_kind["startup"])
    if "calibration" in by_kind:
        out["qpc_pair_ms"] = stats(elapsed(r, "start", "end") for r in by_kind["calibration"])
    if "sample" in by_kind:
        valid = [r for r in rows if r["status"] == "ok"]
        if len(set(map(identity, valid))) > 1:
            raise ValueError("Mixed listener identities")
        phases, dispatch = defaultdict(list), defaultdict(list)
        for r in by_kind["sample"]:
            phases[r["phase"]].append(r)
        for r in by_kind.get("dispatch", []):
            suffix = "_held" if r.get("downs", 1) > 1 else "_busy" if r.get("busy") else ""
            dispatch[r["mode"] + suffix].append(r)
        out["checks"] = dict(Counter(r["test"] for r in by_kind.get("check", [])))
        out["binding_ms"] = {
            test: stats(elapsed(r, "received", "processed")
                        for r in by_kind.get("check", [])
                        if r["test"] == test and r["status"] == "ok")
            for test in ("register", "collision", "rebind")
        }
        out["injected_with_other_foreground"] = sum(
            r["mode"] == "sendinput" and r["other_foreground"]
            for r in by_kind.get("dispatch", [])
        )
        out["exited_cleanly"] = (
            [r["exit_code"] for r in by_kind.get("exit", [])] == [0]
            and all(r["status"] == "ok" for r in rows)
            and all(k in out["checks"] for k in ("explicit_unregister", "key_free_after_exit"))
        )
        out["resources"] = {
            k: counts(group) | resources([r for r in group if r["status"] == "ok"])
            for k, group in phases.items()
        }
        out["dispatch"] = {
            k: counts(group) | costs([r for r in group if r["status"] == "ok"], [
                ("trigger", "received"), ("received", "processed"),
                ("trigger", "processed"), ("processed", "observed")
            ]) for k, group in dispatch.items()
        }
    return out


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    result = summarize([json.loads(s) for s in args.input.read_text(encoding="utf-8").splitlines()])
    data = json.dumps(result, indent=2, sort_keys=True) + "\n"
    if args.out:
        args.out.write_text(data, encoding="utf-8", newline="\n")
    else:
        print(data, end="")
