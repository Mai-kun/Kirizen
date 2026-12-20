"""Run prebuilt test harnesses on a covered desktop. No input injection or pixel logs."""
import argparse
import csv
from contextlib import closing, contextmanager
import ctypes as c
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "experiments/region"))
import run as rig
from counters import collect
sys.path.insert(0, str(ROOT / "experiments/phase1"))
from analyze import load_percent


def background():
    # A BuildMgr slot may contain unrelated non-build work. Inspect actual
    # compiler names locally and never write the process listing to evidence.
    listing = subprocess.check_output(["tasklist", "/fo", "csv", "/nh"], timeout=10)
    compilers = {"rustc", "cargo", "link", "cl", "clang", "clang-cl", "msbuild", "ninja"}
    building = any(row and row[0].lower().removesuffix(".exe") in compilers
                   for row in csv.reader(listing.decode(errors="replace").splitlines()))
    gpu = None
    try:
        line = subprocess.check_output(["nvidia-smi", "--query-gpu=utilization.gpu,memory.used",
                                        "--format=csv,noheader,nounits"], timeout=10)
        gpu = [int(x) for x in line.splitlines()[0].split(b",")]
    except (subprocess.SubprocessError, OSError, ValueError, IndexError):
        pass
    return dict(compiler_visible=building, gpu_percent_mib=gpu,
                disk_queue=collect(r"\PhysicalDisk(*)\Current Disk Queue Length", "_Total"))


def headroom():
    observations = []
    for _ in range(3):
        context = background()
        start = rig.system_times()
        time.sleep(2)
        end = rig.system_times()
        busy = load_percent(start, end)
        observations.append(dict(context=context, before=start, after=end, busy_percent=busy))
        if (not context["compiler_visible"] and busy is not None and busy < 40
                and context["gpu_percent_mib"] and context["gpu_percent_mib"][0] < 60
                and context["disk_queue"] in (0, 1)):
            break
    return observations


@contextmanager
def covered():
    # Keep both windows non-activating. No hotkey registration or pointer changes.
    state = (rig.U * 2)(8, 0)
    rig.check(rig.user.GetLastInputInfo(state))
    rig.require(((rig.kernel.GetTickCount() - state[1]) & 0xffffffff) >= 4000,
                "desktop recently active")
    rig.unheld(*rig.modifiers, 1, 2, 4)
    with closing(rig.Scene(*rig.BOX, 37)) as scene, closing(
            rig.Scene(-1470, 180, 320, 160, 84)) as layer:
        rig.check(rig.style(layer.hwnd, -20, 0x08080088))
        set_alpha = rig.api(rig.user, "SetLayeredWindowAttributes", rig.I,
                            rig.P, rig.U, c.c_ubyte, rig.U)
        rig.check(set_alpha(layer.hwnd, 0, 255, 2))
        layer._commit()
        expected = scene.pixels.copy()
        expected[180:340, 450:770] = layer.pixels
        yield expected


def executable(value, prefix):
    path = Path(value).resolve(strict=True)
    release = (ROOT / "target/release").resolve()
    match = re.fullmatch(prefix + r"-([a-f0-9]+)\.exe", path.name)
    rig.require(match and path.parent in (release / "deps",
                release / "build/kirizen" / match[1] / "out"), "unexpected test path")
    return path


def observe(exe, test, write):
    info = dict(kind="process", test=test, sha256=rig.digest(exe), before=rig.system_times(),
                freq=rig.FREQ, samples=[], start=rig.qpc())
    with subprocess.Popen([exe, "--ignored", "--exact", test, "--test-threads=1", "--nocapture"],
                          env=dict(os.environ, KIRIZEN_FIXTURE="1"), stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          creationflags=subprocess.CREATE_NO_WINDOW) as child:
        info.update(pid=child.pid, created=rig.creation(child), launched=rig.qpc())
        deadline = time.monotonic() + 60
        output = None
        try:
            while True:
                rig.pump()
                try:
                    output = child.communicate(timeout=.20)
                    break
                except subprocess.TimeoutExpired:
                    if time.monotonic() > deadline:
                        info["timeout"] = True
                        break
                    if child.poll() is None:
                        try:
                            info["samples"].append(rig.snapshot(child))
                        except (ValueError, OSError):
                            # Windows can fill the exit time before the process
                            # handle signals. Discard only that dying sample.
                            try:
                                child.wait(timeout=.25)
                            except subprocess.TimeoutExpired:
                                raise
                            info["exit_sample_unavailable"] = True
        finally:
            if child.poll() is None:
                info["forced"] = True
                child.kill()
            stdout, stderr = output or child.communicate(timeout=5)
            rig.record_exit(info, child)
            info.update(code=child.returncode, after=rig.system_times())
            write(info)
        count = 0
        faults = 0
        for line in stdout.splitlines():
            if b"ROW " in line:
                record = json.loads(line.split(b"ROW ", 1)[1])
                write(dict(kind="trial", **record))
                count += 1
            elif b"FAULT " in line:
                record = json.loads(line.split(b"FAULT ", 1)[1])
                write(dict(kind="fault", pid=child.pid, **record))
                faults += 1
        print(test, "exit", child.returncode, "rows", count, "fault rounds", faults, flush=True)
        if child.returncode or b"1 passed" not in stdout:
            # Only the test's own diagnostics reach the local console.
            print(stderr.decode(errors="replace")[:1600])
            raise RuntimeError("native test failed or filter did not run exactly one test")
        expected = (48, 0) if test == "native_sdr" else (0, 3)
        rig.require((count, faults) == expected, "incomplete trial records")


def run(unit, native, write):
    displays = rig.monitor_details()
    rig.require([(m["x"], m["y"], m["w"], m["h"], m["rotation"], m["color"])
                 for m in displays] == [(0, 0, 1920, 1080, 0, "SDR"),
                                         (-1920, 0, 1920, 1080, 0, "SDR")], "fixture geometry")
    write(dict(kind="host", displays=displays, preflight=headroom(), freq=rig.FREQ,
               calibration=[(rig.qpc(), rig.qpc()) for _ in range(30)]))
    with covered() as expected:
        for path, name in [(unit, "windows::tests::native_failures"), (native, "native_sdr")]:
            context = background()
            write(dict(kind="load", test=name, context=context))
            rig.require(not context["compiler_visible"], "competing compilation")
            rig.pump()
            rig.require(rig.monitor_details() == displays and
                        not rig.difference(rig.read(*rig.BOX), expected), "unsafe scene")
            observe(path, name, write)
        rig.require(not rig.difference(rig.read(*rig.BOX), expected), "scene changed")
    write(dict(kind="end", context=background()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("unit")
    parser.add_argument("native")
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    with args.out.open("x", encoding="utf-8", newline="\n") as out:
        run(executable(args.unit, "kirizen"), executable(args.native, "native_sdr"),
            lambda row: print(json.dumps(row, separators=(",", ":")), file=out, flush=True))
