"""Lead-only MP4 check on the vacant dual-SDR fixture. No clipboard access. The optional loopback flag requires an isolated,
controlled non-default playback endpoint, no other audio and explicit consent.

Use the prebuilt timing recorder and reader, a new local output path, a spec
like 1920,1080,60,4,fixture,auto,moving8 and the append-only JSONL log.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import time

import numpy as np

import app as a
import fixture as gdi
from gpu8 import Engines


WIDTH, HEIGHT = 12 * 32, 64
TARGET_HZ = 120


def animate(row, process, scene, seconds, engines):
    # Keep WM_PAINT's full-window backing store in sync with the compact DIB.
    region = scene.pixels[:HEIGHT, :WIDTH]
    marker = region.copy()
    base_red = marker[:, :, 2].copy()
    bit = np.arange(WIDTH) // 32
    header = gdi.info(WIDTH, HEIGHT)
    ticks = row["updates"]
    deadline = row["start"] + (seconds + 45) * a.FREQ
    sample_at = row["start"] + a.FREQ // 10
    period = a.FREQ // TARGET_HZ
    # Start Windows' asynchronous pipe reader once so a long timing report
    # cannot block the worker. The caller collects its output on exit.
    try:
        process.communicate(timeout=0)
        return
    except subprocess.TimeoutExpired:
        pass
    next_draw = a.qpc()
    while process.poll() is None:
        a.r.pump()
        a.require(a.fg() == scene.hwnd and not scene.failed, "lost fixture")
        a.r.unheld(*a.r.modifiers, 1, 2, 4)
        if a.qpc() > deadline:
            raise TimeoutError("recorder timeout")

        # Initial covered scene is index 0. Submission n carries n mod 4096,
        # LSB at desktop x=0 relative to the signed virtual desktop origin.
        index = (len(ticks) + 1) & 4095
        marker[:, :, 2] = base_red + 32 * ((index >> bit) & 1)
        region[:] = marker
        dc = a.check(gdi.get_dc(scene.hwnd))
        try:
            lines = gdi.draw(dc, 0, 0, WIDTH, HEIGHT, 0, 0, 0, HEIGHT,
                             marker.ctypes.data, header, 0)
            a.require(lines == HEIGHT, "incomplete marker upload")
            a.check(gdi.flush())
            ticks.append(a.qpc())  # GDI submission only. DWM may skip updates.
        finally:
            a.check(gdi.release_dc(scene.hwnd, dc))

        # Keep resource sampling independent of motion.
        if ticks[-1] >= sample_at:
            try:
                row["resources"].append(a.snapshot(process))
            except (ValueError, OSError):
                if process.poll() is None:
                    row["sample_errors"] = row.get("sample_errors", 0) + 1
            engines.sample()
            sample_at = ticks[-1] + a.FREQ // 10
        # Skip missed deadlines instead of sending a burst of stale indices.
        now = a.qpc()
        next_draw += (1 + (now - next_draw) // period) * period
        time.sleep((next_draw - now) / a.FREQ)


def run(row, exe, reader, path, scenario):
    args = scenario.split(",")
    a.require(len(args) >= 7 and args[4] == "fixture" and args[5] in ("auto", "software")
              and "moving8" in args[6:] and set(args[6:]) <= {"moving8", "pause", "loopback"},
              "expected moving8 fixture")
    w, h, fps, seconds = map(int, args[:4])
    a.require(WIDTH <= w <= a.r.BOX[2] and HEIGHT <= h <= a.r.BOX[3]
              and fps in (30, 60) and 1 <= seconds <= 7200, "invalid MP4 geometry or timing")
    a.require(path.suffix == ".mp4" and not path.exists(), "expected new MP4")
    env = dict(os.environ, KIRIZEN_SAMPLE=scenario, KIRIZEN_RECORD_PATH=str(path.absolute()))
    row.update(scenario=scenario, binary=a.r.digest(exe), resources=[], freq=a.FREQ,
               target_hz=TARGET_HZ, updates=[], before=a.system_times(), load=a.context())
    a.ensure_idle()
    # covered verifies every visible pixel before launch. The recorder's
    # fixture mode checks all captured RGB values before encoding changes.
    with a.covered(37, row) as scene:
        row["start"] = a.qpc()
        with subprocess.Popen([exe, "--ignored", "--nocapture", "synthetic_recording"],
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env) as p:
            engines=Engines(p,row)
            try:
                animate(row, p, scene, seconds, engines)
            finally:
                engines.close()
                # Never remove the synthetic cover while capture is running.
                if p.poll() is None:
                    p.kill()
                output = p.communicate()[0].decode("utf8", "replace")
                row.update(code=p.returncode, output=output, exit=a.qpc(), after=a.system_times())
                ticks = row["updates"]
                if len(ticks) > 1:
                    row["update_hz"] = (len(ticks) - 1) * a.FREQ / (ticks[-1] - ticks[0])
    print(output[:335], flush=True)
    a.require(p.returncode == 0 and "1 passed" in output and path.is_file(), "recording failed")
    a.require("update_hz" in row, "insufficient marker updates")
    row.update(bytes=path.stat().st_size, sha256=a.r.digest(path))
    read = subprocess.run([reader, "--ignored", "--nocapture", "decode_recording"],
                          env=env, capture_output=True, timeout=60)
    row.update(reader=read.returncode, decoded=(read.stdout + read.stderr).decode("utf8", "replace"))
    print(row["decoded"][-740:])
    a.require(read.returncode == 0 and "1 passed" in row["decoded"], "decode failed")
    row.update(status="ok")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("recorder", type=Path)
    cli.add_argument("decoder", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("spec")
    cli.add_argument("log", type=Path)
    opts = cli.parse_args()
    result = dict(status="failed")
    with opts.log.open("a", encoding="utf-8") as file:
        try:
            run(result, opts.recorder, opts.decoder, opts.output, opts.spec)
        finally:
            print(json.dumps(result, separators=(",", ":")), file=file)
