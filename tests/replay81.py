"""Replay retained Phase 8.1 JSONL only. Exit status describes evidence completeness.

Response is the first external selection observation. Keep all trials, including
first use and busy intervals, in each batch's descriptive nearest-rank results.
Loaded stability is supplemental and cannot satisfy the ordinary idle gate.
"""
import argparse
import json
from pathlib import Path
import re

import replay_app as app
from replay_app import require, stats


CONTROL = Path(__file__).resolve().parents[1] / "docs/research/phase_8"
EXES = ("kirizen.exe", "kirizen-listener.exe")
VERSIONS = {"32": "8", "45": "8.1"}
SUITES = {"direct", "resident", "timing", "dispatch", "idle", "lifecycle"}


def read(path):
    return [json.loads(line) for line in path.read_text("utf-8-sig").splitlines()]


def release(folder, names=EXES):
    return {r["exe"]: [r["sha256"], r["bytes"]] for r in read(folder / "imports.jsonl")
            if r["folder"] == "release" and r["exe"] in names}


def candidate_hashes(folder):
    names = {*EXES, "kirizen-recorder.exe", "kirizen-settings.exe"}
    imports = manifest = None
    if (folder / "imports.jsonl").is_file():
        imports = {name: pair[0] for name, pair in release(folder, names).items()}
    if (folder / "manifest.json").is_file():
        payload = json.loads((folder / "manifest.json").read_text("utf-8-sig"))["payload"]
        manifest = {name: digest for name, digest in payload.items() if name.endswith(".exe")}
    for hashes in (imports, manifest):
        if hashes is not None:
            require(hashes.keys() == names and all(re.fullmatch("[0-9a-f]{64}", digest)
                                                    for digest in hashes.values()), "release hashes")
    if imports is not None and manifest is not None:
        require(imports == manifest, "manifest and release import hashes differ")
    return imports or manifest


def schedule(suite, reverse):
    if suite == "direct":
        return [(n, v) for n in range(6) for v in (("45", "32") if n % 2 else ("32", "45"))]
    if suite == "resident":
        blocks = ("45", "32", "32", "45") if reverse else ("32", "45", "45", "32")
        return [(3 * (i // 2) + n, v) for i, v in enumerate(blocks) for n in range(3)]
    return [(n, "timing") for n in range(3)]


def check_workers(rows, suite, hz):
    resident = suite in ("resident", "idle", "dispatch")
    owner = None
    seen = set()
    previous = registrations = count = 0
    for r in rows:
        if r["kind"] == "registration":
            require(resident and owner is None, "unexpected listener")
            owner = app.identity(r["initial"])
            app.sample(r["initial"], owner)
            registrations += 1
            previous = r["initial"]["sample_end"]
            count = 0
        elif r["kind"] == "trial":
            case = "save" if suite == "idle" and r["seq"] % 10 == 9 else "fast"
            require(r["freq"] == hz and r["case"] == case and r["status"] == "ok"
                    and r["mode"] == ("A" if resident else "B")
                    and r["index"] == (37 if case == "save" else 45 + r["seq"])
                    and r["points"] == [-170, 250, 195, 460]
                    and ("timing" in r) == (suite == "timing")
                    and previous < r["request"] and app.identity(r) not in seen, "worker")
            seen.add(app.identity(r))
            previous = r["exit"]
            count += 1
            require(("listener" in r) == resident, "worker topology")
            if resident:
                require(owner is not None and r["pid"] != owner[0], "missing listener")
                app.sample(r["listener"], owner)
                require(r["worker"]["sample_end"] <= r["listener"]["sample_start"]
                        <= r["listener"]["sample_end"] <= r["finish"][0], "sample order")
        elif r["kind"] == "resident":
            require(owner == app.identity(r) and count == (100 if suite == "idle" else 3)
                    and r["code"] == 0 and previous <= r["shutdown"][0] <= r["exit"],
                    "listener exit")
            owner = None
    expected = 4 if suite == "resident" else int(resident)
    require(owner is None and registrations == expected, "listener count")


def segments(trial, marks, baseline=False):
    names = "main settings configured capture gdi_start blit copied detached pixels frame window".split()
    if not baseline:
        names.extend(["hints", "composed"])
    names.extend(["submit", "returned"])
    times = {"request": trial["request"], **{key: marks[key] for key in names}}
    require(list(times.values()) == sorted(times.values()), "worker timing order")
    # Keep window-to-submit comparable with the older, less detailed trace.
    pairs = [*zip(times, names), ("window", "submit")]
    return {a + "-" + b: round((times[b] - times[a]) * 1000 / trial["freq"], 6)
            for a, b in pairs}


def activation(rows, trials, baseline):
    host = rows[0]
    suite, hz = host["suite"], host["freq"]
    require((host["reference"], host["candidate"]) == (("7", "8") if baseline else ("8", "8.1")),
            "version labels")
    require([(r["seq"], r["version"]) for r in trials] == schedule(suite, host["reverse"]),
            "comparison schedule")
    out = dict(reverse=host["reverse"], host_busy_percent=app.busy(host["before"], rows[-1]["after"]))
    if suite == "timing":
        if baseline:
            require(host["builds"] == read(CONTROL / "vs7-timing.jsonl")[0]["builds"], "timing control")
        out["segments_ms"] = [segments(t, t["timing"], baseline) for t in trials]
        labels = {"timing": host["candidate"]}
    else:
        require(host["builds"]["32"] == release(CONTROL), "Phase 8 control")
        labels = VERSIONS
    response = {}
    for label, version in labels.items():
        group = [t for t in trials if t["version"] == label]
        response[label] = [round((t["response"] - t["request"]) * 1000 / hz, 6) for t in group]
        out[version] = app.describe(group, hz) | dict(
            response_by_seq_ms=response[label],
            visible_by_seq_ms=[round((t["visible"] - t["request"]) * 1000 / hz, 6) for t in group],
            trigger_by_seq_ms=[round((t["launched"] - t["request"]) * 1000 / hz, 6) for t in group],
            busy_by_seq_percent=[app.busy(t["before"], t["after"]) for t in group],
            compiler_after_seq=[t["seq"] for t in group if t["compiler_after"]])
    if suite != "timing":
        differences = [round(b - a, 6) for a, b in zip(response["32"], response["45"])]
        out["candidate_minus_control_ms"] = stats(differences) | dict(by_seq=differences)
    return out


def idle_window(samples, owner, hz):
    report = app.idle(samples, owner, hz)
    require(all(b[key] >= a[key] for a, b in zip(samples, samples[1:])
                for key in ("kernel_100ns", "user_100ns")), "decreasing idle CPU counter")
    if any("compiler_visible" in s for s in samples):
        checks = [s for s in samples if "compiler_visible" in s]
        require([s["seq"] for s in checks] == list(range(0, 301, 30))
                and all(isinstance(s["compiler_visible"], bool) for s in checks), "idle compiler checks")
        report["compiler_checks"] = len(checks)
        report["compiler_visible_seq"] = [s["seq"] for s in checks if s["compiler_visible"]]
    return report


def stability(rows, trials, hz):
    # The loaded profile discards launch, response and exit timestamps. Only
    # process snapshots, outcome and exit code survive for each worker.
    require([r["kind"] for r in rows] == ["host", "registration"] + ["idle"] * 301
            + ["trial"] * 100 + ["idle"] * 301 + ["resident", "end"], "stability sequence")
    preflight, = rows[0]["preflight"]
    require(preflight["functional_only"] is True and isinstance(preflight["compiler"], bool)
            and isinstance(rows[-1]["compiler"], bool), "stability preflight or end")
    initial, stop = rows[1]["initial"], rows[-2]
    owner = app.identity(initial)
    app.sample(initial, owner)
    require(owner == app.identity(stop) and initial["freq"] == hz and stop["code"] == 0
            and stop["request"] <= stop["ready"] <= initial["sample_start"]
            and stop["shutdown"][0] <= stop["exit"] and stop["created"] <= stop["exit_filetime"],
            "stability listener")
    out = dict(compiler_preflight=preflight["compiler"], listener_exit_code=stop["code"])
    before, after = ([s for s in rows if s["kind"] == "idle" and s["phase"] == phase]
                     for phase in ("before", "after"))
    out["before"] = idle_window(before, owner, hz)
    out["after"] = idle_window(after, owner, hz)
    for phase in ("before", "after"):
        require("compiler_checks" in out[phase], "missing stability compiler checks")
    require(initial["sample_end"] <= before[0]["start"]
            and after[-1]["sample_end"] <= stop["shutdown"][0], "stability idle boundaries")

    previous = before[-1]["sample_end"]
    seen = set()
    for n, t in enumerate(trials):
        require(t["seq"] == n and t["case"] == ("save" if n % 10 == 9 else "fast")
                and t["status"] == "ok" and t["code"] == 0
                and isinstance(t["compiler_after"], bool), f"stability outcome {n}")
        worker, listener = t["worker"], t["listener"]
        key = app.identity(worker)
        app.sample(worker, key)
        app.sample(listener, owner)
        require(key not in seen and key[0] != owner[0] and key[1] >= owner[1]
                and worker["freq"] == listener["freq"] == hz
                and previous <= worker["sample_start"]
                and worker["sample_end"] <= listener["sample_start"], f"stability samples {n}")
        seen.add(key)
        previous = listener["sample_end"]
    require(previous <= after[0]["start"], "stability worker overlap")
    return out | dict(distinct_workers=len(seen), zero_exit_codes=len(trials),
                      compiler_after_count=sum(t["compiler_after"] for t in trials))


def lifetime(rows, trials, suite, hz):
    initial, = (r["initial"] for r in rows if r["kind"] == "registration")
    stop, = (r for r in rows if r["kind"] == "resident")
    require([t["seq"] for t in trials] == list(range(100 if suite == "idle" else 3)), "cycles")
    out = {case: app.describe([t for t in trials if t["case"] == case], hz)
           for case in sorted({t["case"] for t in trials})}
    if suite == "idle":
        for phase, start, end in (("before", initial["sample_end"], trials[0]["request"]),
                                  ("after", trials[-1]["exit"], stop["shutdown"][0])):
            samples = [r for r in rows if r["kind"] == "idle" and r["phase"] == phase]
            out[phase] = idle_window(samples, app.identity(initial), hz)
            require(start <= samples[0]["start"] and samples[-1]["sample_end"] <= end, "idle overlap")
        return out

    marks, = (r["marks"] for r in rows if r["kind"] == "diagnostics")
    out["dispatch"] = []
    for t, following in zip(trials, trials[1:] + [{"request": stop["shutdown"][0]}]):
        start = t["request"]
        events = [(k, v) for k, v in marks if start <= v < following["request"]]
        m = dict(events)
        require(len(m) == len(events) and m["listener_hotkey"] <= m["listener_dispatch"]
                <= m["listener_spawn"] <= m["listener_spawned"] <= m["listener_complete"],
                "listener timing order")
        app.intervals(t | {"timing": m}, hz)
        out["dispatch"].append(dict(seq=t["seq"], segments_ms=segments(t, m),
                                    spawn_ms=(m["listener_spawned"] - m["listener_spawn"]) * 1000 / hz,
                                    since_request_ms={k: (v - start) * 1000 / hz for k, v in events}))
    require(sum(len(r["since_request_ms"]) for r in out["dispatch"]) == len(marks), "unassigned mark")
    return out


def replay(path, suite, candidate):
    rows = read(path)
    trials = [r for r in rows if r.get("kind") == "trial"]
    if not rows or rows[-1].get("kind") != "end":
        out = dict(complete=False, observations=len(rows), attempted=len(trials))
        if suite == "stability":
            out["idle_samples"] = {p: sum(r.get("kind") == "idle" and r["phase"] == p for r in rows)
                                   for p in ("before", "after")}
            out["zero_exit_codes"] = sum(t.get("code") == 0 for t in trials)
            out["failed_seq"] = [t["seq"] for t in trials if t["status"] != "ok"]
            if rows and rows[0].get("kind") == "host" and candidate is not None:
                require(rows[0]["hashes"] == {name: candidate[name] for name in EXES}, "candidate release")
        elif trials:
            out["partial"] = {}
            for label in sorted({t.get("version", t["case"]) for t in trials}):
                group = [t for t in trials if t.get("version", t["case"]) == label]
                out["partial"][VERSIONS.get(label, label)] = app.describe(group, rows[0]["freq"])
        if rows:
            out["reason"] = rows[-1].get("reason", "missing end")
        return out
    host = rows[0]
    baseline = suite == "before"
    actual = {"lifecycle": "resident", "before": "timing"}.get(suite, suite)
    require(host["kind"] == "host" and host["freq"] > 0 and host["suite"] == actual, "header")
    require([(d["x"], d["y"], d["w"], d["h"], d["dpi"], d["color"]) for d in host["displays"]]
            == [(0, 0, 1920, 1080, 96, "SDR"), (-1920, 0, 1920, 1080, 96, "SDR")], "display")
    out = dict(complete=True, compiler_end=rows[-1].get("compiler"))
    if "builds" in host:
        build = host["builds"]["timing" if actual == "timing" else "45"]
        out["hashes"] = {name: pair[0] for name, pair in build.items()}
    else:
        out["hashes"] = {name: host["hashes"][name] for name in EXES}
    if candidate is not None and suite in ("direct", "resident", "idle", "lifecycle", "stability"):
        require(out["hashes"] == {name: candidate[name] for name in EXES}, "candidate release")
    if suite == "stability":
        require(candidate is not None, "missing stability hash reference")
        return out | stability(rows, trials, host["freq"])
    if suite == "lifecycle":
        report = app.replay(path)
        require(not report["failed_sequences"], "lifecycle failures")
        return out | dict(functional_only=report)
    check_workers(rows, actual, host["freq"])
    if suite in ("idle", "dispatch"):
        return out | lifetime(rows, trials, suite, host["freq"])
    return out | activation(rows, trials, baseline)


def main(folder):
    try:
        candidate = candidate_hashes(folder)
    except (ValueError, KeyError, TypeError, AttributeError) as error:
        print(json.dumps(dict(invalid=str(error), source="candidate hashes")))
        return 1
    completed = set()
    invalid = False
    for path in sorted(folder.rglob("*.jsonl")):
        name = path.stem
        if path.relative_to(folder).as_posix() == "before/vs7-timing.jsonl":
            suite = "before"
        elif match := re.match(r"vs8-(direct|resident|timing)", name):
            suite = match[1]
        elif match := re.match(r"(lifecycle|dispatch|idle|steady|stability)", name):
            suite = "idle" if match[1] == "steady" else match[1]
        else:
            continue
        try:
            result = replay(path, suite, candidate)
            if result["complete"]:
                completed.add(suite)
        except (ValueError, KeyError, TypeError, IndexError) as error:
            result = dict(complete=False, invalid=str(error))
            invalid = True
        if suite == "stability":
            result.update(functional_only=True, scored=False)
        print(json.dumps(dict(source=path.relative_to(folder).as_posix(), suite=suite, **result)))
    missing = sorted(SUITES - completed)
    print(json.dumps(dict(missing=missing, invalid=invalid,
                          candidate_manifest=(folder / "manifest.json").is_file(),
                          candidate_imports=(folder / "imports.jsonl").is_file())))
    return int(bool(missing) or invalid)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    raise SystemExit(main(parser.parse_args().folder))
