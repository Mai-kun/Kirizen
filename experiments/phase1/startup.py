"""P1-A release launch pairs. Run from 64-bit Windows CPython with observer.py."""

import _winapi
import argparse
import ctypes as ct
import hashlib
import json
import struct
import subprocess
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from observer import FREQ, creation, modules, process_times, qpc, snapshot, system_times
from pages import private_pages


READY = struct.Struct("<qqq")
TIMEOUT = 5
kernel = ct.WinDLL("kernel32", use_last_error=True)
kernel.GetSystemTimePreciseAsFileTime.argtypes = [ct.POINTER(ct.c_uint64)]
kernel.GetSystemTimePreciseAsFileTime.restype = None


def anchor():
    """Bracket UTC with QPC ticks. FILETIME process stamps can be coarser."""
    stamp = ct.c_uint64()
    before = qpc()
    kernel.GetSystemTimePreciseAsFileTime(ct.byref(stamp))
    after = qpc()
    return [before, stamp.value, after]


def exit_times(p, row):
    created, ended, kernel_time, user_time = process_times(p)
    row.update(exit_filetime=ended, kernel_100ns=kernel_time, user_100ns=user_time)
    if created != row["created"] or not 0 < created <= ended:
        raise ValueError("process identity or FILETIME mismatch")


def launch(exe, diagnostic, row):
    # This harness is the only launcher. Scope the CPython hook to one call so
    # startupinfo and pipe setup fall outside the narrower CreateProcess bracket.
    original = _winapi.CreateProcess

    def timed_create(*args):
        row["launch_start"] = qpc()
        try:
            return original(*args)
        finally:
            row["launch_end"] = qpc()

    stdin = subprocess.PIPE if diagnostic else subprocess.DEVNULL
    _winapi.CreateProcess = timed_create
    try:
        row["request"] = qpc()
        return subprocess.Popen(
            [exe], executable=exe, stdin=stdin, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL, bufsize=0,
        )
    finally:
        _winapi.CreateProcess = original


def read_signal(pipe):
    # Dedicated reader permits a timeout without polling. Its scheduling
    # contributes to receipt latency, never to the child's own ready marker.
    start = qpc()
    data = pipe.read(READY.size)
    return start, data, qpc()


def validate(row):
    # The child can run before the parent's CreateProcess call returns.
    if row["pid"] != row["child_pid"]:
        raise ValueError("unexpected child PID")
    if not (
        row["request"] <= row["launch_start"] <= row["launch_end"]
        <= row["read_start"] <= row["received"] <= row["exit"]
        and row["launch_start"] <= row["main"] <= row["ready"] <= row["received"] + 1
    ):
        raise ValueError("event order")
    if row["exit_code"] != 0:
        raise ValueError("child exit")


def measure(reader, exe, storage, stage, pair, digest):
    diagnostic = stage == "diagnostic"
    row = dict(kind="startup", storage=storage, stage=stage, pair=pair,
               sha256=digest, pid=None, created=None, freq=FREQ, status="error",
               cache="unknown" if stage == "prime" else "warm")
    try:
        row.update(system_times())
        row["anchor_before"] = anchor()
        with launch(exe, diagnostic, row) as p:
            try:
                row["pid"] = p.pid
                signal = reader.submit(read_signal, p.stdout)
                row["created"] = creation(p)
                row["read_start"], data, row["received"] = signal.result(TIMEOUT)
                row["main"], row["child_pid"], row["ready"] = READY.unpack(data)
                if diagnostic:
                    row.update(counters=snapshot(p), modules=modules(p),
                               pages=private_pages(p))
                    p.stdin.write(b"Q")
                row["exit_code"] = p.wait(timeout=TIMEOUT)
                row["exit"] = qpc()  # Parent observation, not the kernel exit instant.
                row["anchor_after"] = anchor()
                exit_times(p, row)
                validate(row)
                row["status"] = "ok"
            finally:
                if p.poll() is None:
                    p.kill()
                    p.wait(timeout=TIMEOUT)
                    row.update(forced_exit=qpc(), exit_code=p.returncode)
    except (TimeoutError, subprocess.TimeoutExpired):
        row["status"] = "timeout"
    except (OSError, ValueError, struct.error) as error:
        # Preserve numeric errors without machine-specific paths.
        row["error"] = type(error).__name__
        if isinstance(error, ValueError):
            row["reason"] = str(error)
        row["winerror"] = getattr(error, "winerror", None)
    row.update({name + "_end": ticks for name, ticks in system_times().items()})
    return row


def schedule(pairs):
    for drive in ("hdd", "ssd"):
        yield "prime", 0, drive
    for i in range(pairs):
        for drive in (("ssd", "hdd") if i % 2 else ("hdd", "ssd")):
            yield "warm", i, drive
    for drive in ("hdd", "ssd"):
        yield "diagnostic", 0, drive


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--hdd", type=Path, required=True)
    parser.add_argument("--ssd", type=Path, required=True)
    parser.add_argument("--pairs", type=int, default=30)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    paths = {name: getattr(args, name).resolve(strict=True) for name in ("hdd", "ssd")}
    if args.pairs < 1 or paths["hdd"].samefile(paths["ssd"]):
        parser.error("use positive pair count and two distinct files")
    hashes = {hashlib.sha256(path.read_bytes()).hexdigest() for path in paths.values()}
    if len(hashes) != 1:
        parser.error("binary SHA-256 mismatch")
    digest = hashes.pop()
    failures = 0
    with args.out.open("x", encoding="utf-8", newline="\n") as out, ThreadPoolExecutor(1) as reader:
        reader.submit(qpc).result(TIMEOUT)  # Warm the observer, not the image loader.
        for stage, pair, drive in schedule(args.pairs):
            row = measure(reader, paths[drive], drive, stage, pair, digest)
            row["volume"] = paths[drive].drive
            print(json.dumps(row, separators=(",", ":")), file=out, flush=True)
            failures += row["status"] != "ok"
    if any(hashlib.sha256(path.read_bytes()).hexdigest() != digest for path in paths.values()):
        raise SystemExit("binary changed during measurement")
    if failures:
        raise SystemExit(f"{failures} failed launch trials retained")


class ProtocolTests(unittest.TestCase):
    def test_child_can_run_before_api_returns(self):
        row = dict(request=1, launch_start=2, main=3, ready=4, launch_end=5,
                   read_start=6, received=7, exit=8, pid=9, child_pid=9, exit_code=0)
        validate(row)
        for bad in (dict(pid=10), dict(ready=11), dict(exit_code=1), dict(main=0)):
            with self.assertRaises(ValueError):
                validate(row | bad)

    def test_balanced_pairs(self):
        self.assertEqual(
            [drive for stage, _, drive in schedule(2) if stage == "warm"],
            ["hdd", "ssd", "ssd", "hdd"],
        )


if __name__ == "__main__":
    main()
