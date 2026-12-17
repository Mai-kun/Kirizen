"""Lead-only x64 activation screen. Replay reads only the retained JSONL.

Use an unattended dual-monitor desktop with free Ctrl+Alt+F8/F9. Releases,
the preserved control and optional timing worker run from separate disposable
portable directories. Every capture ends with Escape. No clipboard access.
"""
import argparse
import ctypes
import json
from pathlib import Path
import shutil
import tempfile
import time

from replay_app import busy, describe, identity, require, resources, sample, stats


ROOT = Path(__file__).resolve().parents[1]
BASE = json.loads((ROOT / "docs/research/phase_3_2/resources.jsonl")
                  .read_text(encoding="utf-8").splitlines()[0])
CONTROL = ROOT / "target/control32"
VERSIONS = ("32", "45")
SUITES = ("direct", "resident", "resources", "timing")


def schedule(suite):
    if suite == "direct":
        return [(n, v) for n in range(6) for v in VERSIONS[::1 if n % 2 == 0 else -1]]
    if suite == "resident":
        return [(start + n, v) for start, v in ((0, "32"), (0, "45"), (3, "45"), (3, "32"))
                for n in range(3)]
    if suite == "timing":
        return [(n, "timing") for n in range(3)]
    return [(n, state) for state in ("minimal", "tray", "disabled") for n in range(2)]


def collect(suite, write, timing_dir="target/timing45"):
    import product as product
    from app import r
    a = product.a
    require(not any(r.find(name, None) for name in
                    ("KirizenSettings", "KirizenListener", "KirizenEditor", "KirizenOverlay")),
            "existing application")
    displays = r.monitor_details()
    require([(d["x"], d["y"], d["w"], d["h"], d["rotation"], d["color"]) for d in displays]
            == [(0, 0, 1920, 1080, 0, "SDR"), (-1920, 0, 1920, 1080, 0, "SDR")],
            "fixture geometry")
    deferred = 0.0

    def quiet():
        nonlocal deferred
        start = time.monotonic()
        while product.compilers():
            if deferred + time.monotonic() - start >= 60:
                write(dict(kind="deferred", reason="compiler", seconds=60))
                raise TimeoutError("no compilation-free window")
            time.sleep(2)
        waited = time.monotonic() - start
        deferred += waited
        return round(waited, 3)

    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        root = Path(tmp)
        builds = {}
        sources = {"32": CONTROL, "45": a.BIN,
                   "timing": ROOT / timing_dir}
        variants = ("timing",) if suite == "timing" else ("45",) if suite == "resources" else VERSIONS
        for label in variants:
            dest = root / label
            dest.mkdir()
            (dest / "kirizen.portable").touch()
            builds[label] = {}
            for name in ["kirizen.exe"] + ([] if label == "timing" else ["kirizen-listener.exe"]):
                file = dest / name
                shutil.copyfile(sources[label] / name, file)
                builds[label][name] = [r.digest(file), file.stat().st_size]
                if label == "32":
                    require(builds[label][name] == BASE["builds"]["32"][name], "wrong control")
        write(dict(kind="host", suite=suite, freq=a.FREQ, builds=builds,
                   displays=displays, context=a.context(), before=a.system_times()))
        a.ensure_idle()
        saved = ctypes.wintypes.POINT()
        a.check(r.cursor(ctypes.byref(saved)))

        def capture(n, version, listener=None, job=None):
            require(r.monitor_details() == displays, "display changed")
            a.APP = root / ("45" if suite == "resources" else version) / "kirizen.exe"
            row = dict(kind="trial", case="fast", seq=n, version=version,
                       index=45+n, freq=a.FREQ, mode="A" if listener else "B",
                       deferred_s=quiet(), status="error")
            try:
                with tempfile.TemporaryDirectory(dir=root) as out, a.covered(45+n, row) as scene:
                    row["before"] = a.system_times()
                    a.trial(row, scene, listener, job, Path(out))
                    row["after"] = a.system_times()
                    row["status"] = "ok"
            except Exception as exc:
                row["reason"] = type(exc).__name__
                raise
            finally:
                row["compiler_after"] = product.compilers()
                write(row)

        def rest(proc, label):
            time.sleep(5)
            for i in range(5):
                if i:
                    time.sleep(1)
                write(dict(kind="idle", phase=label, seq=i, deferred_s=quiet(), **a.snapshot(proc)))
            write(dict(kind="modules", phase=label, pid=proc.pid, modules=r.modules(proc)))

        def configure(tray):
            (root / "45/settings.ini").write_text(
                "version=1\nlanguage=english\ntheme=system\naccent=14796c\naction=copy\n"
                "modifiers=3\nkey=119\nresident=true\ntray=" + str(tray).lower() +
                "\nhints=true\nnotifications=false\nanimations=true\nsound=false\ndirectory=\n",
                encoding="utf-8")

        try:
            if suite == "resources":
                for label in ("minimal", "tray"):
                    configure(label == "tray")
                    quiet()
                    with a.resident(write, root / "45/kirizen-listener.exe") as (proc, job):
                        rest(proc, label + "_before")
                        for n in range(2):
                            capture(n, label, proc, job)
                        rest(proc, label)
                        if label == "tray":
                            endpoint = r.find("KirizenListener", None)
                            require(endpoint and proc.poll() is None and a.pid(endpoint) == proc.pid,
                                    "foreign endpoint")
                            configure(False)
                            reply = a.P()
                            a.check(a.send_timeout(endpoint, 0x8014, 0, 0, 2, 3000, ctypes.byref(reply)))
                            require(reply.value == 1, "tray disable failed")
                            for n in range(2):
                                capture(n, "disabled", proc, job)
                            rest(proc, "disabled")
            elif suite == "resident":
                pairs = schedule(suite)
                for start in range(0, len(pairs), 3):
                    v = pairs[start][1]
                    quiet()
                    with a.resident(write, root / v / "kirizen-listener.exe") as (proc, job):
                        for n, label in pairs[start:start+3]:
                            capture(n, label, proc, job)
            else:
                for n, label in schedule(suite):
                    capture(n, label)
        finally:
            a.user.SetCursorPos(saved.x, saved.y)
        write(dict(kind="end", after=a.system_times(), context=a.context(),
                   compiler=product.compilers(), deferred_s=round(deferred, 3)))


def replay(path):
    rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    host = rows[0]
    suite, hz = host["suite"], host["freq"]
    require(host["kind"] == "host" and suite in SUITES and hz > 0, "header")
    if suite in ("direct", "resident"):
        for name in ("kirizen.exe", "kirizen-listener.exe"):
            require(host["builds"]["32"][name] == BASE["builds"]["32"][name], "baseline")
    trials = [r for r in rows if r["kind"] == "trial"]
    result = dict(complete=rows[-1]["kind"] == "end", suite=suite, attempted=len(trials),
                  failures=sum(t["status"] != "ok" for t in trials))
    if not result["complete"]:
        result["partial"] = describe(trials, hz)
        return result
    require([(r["seq"], r["version"]) for r in trials] == schedule(suite), "schedule")
    result["host_busy_percent"] = busy(host["before"], rows[-1]["after"])
    owner = None
    seen = set()
    end = 0
    for r in rows:
        if r["kind"] == "registration":
            require(owner is None, "two listeners")
            owner = identity(r["initial"])
            sample(r["initial"], owner)
        if r["kind"] == "resident":
            require(identity(r) == owner and r["code"] == 0 and
                    end <= r["shutdown"][0] <= r["exit"], "listener exit")
            owner = None
        if r["kind"] == "idle":
            sample(r, owner)
        if r["kind"] == "trial":
            require(r["freq"] == hz and r["status"] == "ok" and r["case"] == "fast" and
                    r["index"] == 45+r["seq"] and r["points"] == [-170, 250, 195, 460] and
                    r["request"] > end and identity(r) not in seen and
                    ("timing" in r) == (suite == "timing"), "worker")
            seen.add(identity(r))
            end = r["exit"]
            require((owner is not None) == ("listener" in r) == (suite in ("resident", "resources")),
                    "worker topology")
            if owner:
                sample(r["listener"], owner)
                require(r["worker"]["sample_end"] <= r["listener"]["sample_start"]
                        <= r["listener"]["sample_end"] <= r["finish"][0], "sample order")
    require(owner is None, "surviving listener")
    for v in sorted({r["version"] for r in trials}):
        group = [r for r in trials if r["version"] == v]
        result[v] = describe(group, hz)
        result[v]["busy_percent"] = stats(busy(t["before"], t["after"]) for t in group)
        result[v]["trigger_interval_ms"] = stats((t["launched"]-t["request"])*1000/hz for t in group)
        result[v]["compiler_after"] = [t["seq"] for t in group if t["compiler_after"]]
    if suite in ("resident", "direct"):
        flagged = {r["seq"] for r in trials if r["compiler_after"]}
        latency = {(t["seq"], t["version"]): (t["response"]-t["request"])*1000/hz for t in trials}
        for name, sequences in (("possible_overlap", flagged), ("no_compiler_seen", set(range(6))-flagged)):
            result[name] = dict(difference_ms=stats(latency[n,"45"]-latency[n,"32"] for n in sequences),
                                **{v: stats(latency[n,v] for n in sequences) for v in VERSIONS})
    elif suite == "timing":
        for t in trials:
            m = t["timing"]
            require(m["main"] <= m["settings"] <= m["configured"] <= m["capture"], "config")
        result["timing"]["settings_read_ms"] = stats(
            (t["timing"]["configured"]-t["timing"]["settings"])*1000/hz for t in trials)
    else:
        result["idle"] = {}
        for name in ("minimal_before", "minimal", "tray_before", "tray", "disabled"):
            samples = [r for r in rows if r["kind"] == "idle" and r["phase"] == name]
            require([r["seq"] for r in samples] == list(range(5)), "idle protocol")
            a, b = samples[0], samples[-1]
            result["idle"][name] = resources(samples) | dict(
                within=sum(s["private_ws"] <= 1048576 for s in samples),
                elapsed_s=(b["sample_end"]-a["sample_start"])/hz, busy_percent=busy(a, b),
                cpu_ms=sum(b[k]-a[k] for k in ("user_100ns", "kernel_100ns"))/10000)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suite", choices=(*SUITES, "replay"))
    parser.add_argument("paths", nargs="+", type=Path)
    args = parser.parse_args()
    if args.suite == "replay":
        print(json.dumps({p.name: replay(p) for p in args.paths}, indent=2))
    else:
        require(len(args.paths) == 1, "one output log per suite")
        with args.paths[0].open("x", encoding="utf-8", newline="\n") as out:
            collect(args.suite, lambda r: print(json.dumps(r, separators=(",", ":")), file=out, flush=True))
