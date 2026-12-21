"""Windows x64. Exercise prebuilt tests only. Evidence contains no output pixels or user paths."""
import argparse
from contextlib import contextmanager
import ctypes as c
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile
import time
import zlib

import numpy as np
import output_station as station

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "experiments/phase1"))
import observer as obs
from analyze import load_percent


def require(ok, message):
    if not ok:
        raise ValueError(message)


def check_status(status):
    if status:
        raise RuntimeError(f"GDI+ decoder status {status}")


@contextmanager
def decoder():
    """Independent system PNG decoder. Startup and reads run after the timed process exits."""
    dll = c.WinDLL("gdiplus")
    ptr, i, u = c.c_void_p, c.c_int32, c.c_uint32

    class Input(c.Structure):
        _fields_ = [("version", u), ("debug", ptr), ("no_thread", i), ("no_codecs", i)]

    class Bits(c.Structure):
        _fields_ = [("width", u), ("height", u), ("stride", i), ("format", i),
                    ("data", ptr), ("reserved", c.c_size_t)]

    start = station.api(dll, "GdiplusStartup", i, ptr, ptr, ptr)
    stop = station.api(dll, "GdiplusShutdown", None, ptr)
    load = station.api(dll, "GdipCreateBitmapFromFile", i, c.c_wchar_p, ptr)
    dispose = station.api(dll, "GdipDisposeImage", i, ptr)
    lock = station.api(dll, "GdipBitmapLockBits", i, ptr, ptr, u, i, ptr)
    unlock = station.api(dll, "GdipBitmapUnlockBits", i, ptr, ptr)
    token = ptr()
    check_status(start(c.byref(token), c.byref(Input(1, None, 0, 1)), None))

    def verify(path, row):
        bmp, bits = ptr(), Bits()
        check_status(load(str(path), c.byref(bmp)))
        try:
            # Load the whole bitmap as PixelFormat32bppARGB with read-only lock.
            check_status(lock(bmp, None, 1, 0x26200A, c.byref(bits)))
            try:
                w, h = row["width"], row["height"]
                require((bits.width, bits.height) == (w, h) and bits.data
                        and abs(bits.stride) >= w * 4, "decoded extent")
                x = np.arange(w, dtype=np.uint32) + row["x0"]
                for y in range(h):
                    # Only inspect initialized pixel bytes while the GDI+ image is locked.
                    data = c.string_at(bits.data + bits.stride * y, w * 4)
                    line = np.frombuffer(data, np.uint8).reshape((w, 4))
                    bgr = expected(row["pattern"], x, y + row["y0"])
                    for channel, values in enumerate((*bgr, 255)):
                        require(np.all(line[:, channel] == (values & 255)), "decoded channel mismatch")
            finally:
                check_status(unlock(bmp, c.byref(bits)))
        finally:
            check_status(dispose(bmp))

    try:
        yield verify
    finally:
        stop(token)


def expected(pattern, x, y):
    if pattern == "indexed":
        return x, y, 37 + (x >> 8) + 17 * (y >> 8)
    if pattern == "gradient":
        return x + y, y, x
    if pattern == "solid":
        return 17, 91, 203
    require(pattern == "entropy", "unknown pattern")
    v = x + (y << 16) + 1
    v = (v ^ (v >> 16)) * np.uint32(0x7feb352d)
    v = (v ^ (v >> 15)) * np.uint32(0x846ca68b)
    v ^= v >> 16
    return v, v >> 8, v >> 16


def check_chunks(path, row):
    data = path.read_bytes()
    require(len(data) == row["bytes"] and data[:8] == b"\x89PNG\r\n\x1a\n", "PNG size/signature")
    offset, kinds = 8, []
    while offset < len(data):
        size, kind = struct.unpack_from(">I4s", data, offset)
        kinds.append(kind)
        end = offset + size + 8
        crc, = struct.unpack_from(">I", data, end)
        require(zlib.crc32(data[offset+4:end]) == crc, "PNG checksum")
        offset = end + 4
    require(offset == len(data) and kinds[0] == b"IHDR" and kinds[-1] == b"IEND"
            and set(kinds[1:-1]) == {b"IDAT"} and data[24:26] == b"\x08\x02", "unexpected PNG metadata")


def subject(exe, test, directory, write, startup=None):
    before = obs.system_times()
    info = dict(type="process", test=test, sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
                start=obs.qpc(), freq=obs.FREQ, samples=[])
    with subprocess.Popen([exe, "--ignored", "--exact", test, "--test-threads=1", "--nocapture"],
                          startupinfo=startup, creationflags=subprocess.CREATE_NO_WINDOW,
                          env=dict(os.environ, KIRIZEN_OUTPUT_FIXTURE="1", KIRIZEN_OUTPUT_DIR=str(directory)),
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        info.update(pid=child.pid, created=obs.creation(child))
        deadline = time.monotonic() + 90
        try:
            while True:
                try:
                    out, err = child.communicate(timeout=.025)
                    break
                except subprocess.TimeoutExpired:
                    if time.monotonic() > deadline:
                        info["timeout"] = True
                        raise
                    try:
                        s = obs.snapshot(child)
                        info["samples"].append({k: s[k] for k in (
                            "pid", "created", "sample_start", "sample_end", "private_ws", "ws",
                            "peak_ws", "private_commit", "peak_commit", "handles", "threads")})
                    except (ValueError, OSError):
                        if child.poll() is None:
                            raise
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=5)
                info["forced"] = True
            created, exit_time, kernel, user = obs.process_times(child)
            info.update(code=child.returncode, exit=obs.qpc(), exit_filetime=exit_time,
                        cpu_100ns=kernel+user, busy_percent=load_percent(before, obs.system_times()))
            write(info)
            require(info["created"] == created <= exit_time, "process identity")
    rows = [json.loads(line.split(b"ROW ", 1)[1]) for line in out.splitlines() if b"ROW " in line]
    for row in rows:
        write(dict(type="trial", test=test, **row))
    if child.returncode or b"1 passed" not in out:
        print(err.decode(errors="replace")[:800], file=sys.stderr)
        raise RuntimeError(f"{test} did not pass")
    print(test, "passed", len(rows), "timings", flush=True)
    return rows


def preflight():
    checks = []
    for _ in range(3):
        before = obs.system_times()
        time.sleep(2)
        busy = load_percent(before, obs.system_times())
        tasks = subprocess.check_output(["tasklist", "/fo", "csv", "/nh"], timeout=10)
        compiler = bool(re.search(rb'^"(rustc|cargo|cl|link|msbuild|ninja|clang-cl)\.exe"', tasks, re.M | re.I))
        checks.append(dict(busy_percent=busy, compiler=compiler))
        if not compiler and busy is not None and busy < 40:
            break
    require(not checks[-1]["compiler"], "competing compiler")
    return checks


def run(unit, outputs, write, png_only):
    write(dict(type="preflight", samples=preflight()))
    with tempfile.TemporaryDirectory(prefix="kirizen-", dir=ROOT / "target") as tmp:
        folder = Path(tmp)
        if not png_only:
            subject(unit, "clipboard::tests::contention", folder, write)
            subject(outputs, "clipboard_prepare", folder, write)
        rows = subject(outputs, "png_series", folder, write)
        require(len(rows) == 54 and set(p.name for p in folder.iterdir()) ==
                {r["file"] for r in rows}, "unexpected export or staging files")
        with decoder() as verify:
            for row in rows:
                path = folder / row["file"]
                check_chunks(path, row)
                verify(path, row)
                write(dict(type="decode", seq=row["seq"], rgb_exact=True, metadata_free=True))
        print("GDI+ independent round trips", len(rows), flush=True)
        if not png_only:
            try:
                with station.isolated() as (name, startup):
                    subject(unit, "clipboard::tests::isolated_failures", folder, write, startup)
                    subject(outputs, "clipboard_policy_readback", folder, write, startup)
                    for test, w, h in [("clipboard_series", 1, 1), ("clipboard_once", 17, 9)]:
                        subject(outputs, test, folder, write, startup)
                        subprocess.run([sys.executable, "-B", station.__file__, name, "read", str(w), str(h)],
                                       startupinfo=startup, check=True, timeout=15,
                                       creationflags=subprocess.CREATE_NO_WINDOW)
                        write(dict(type="reader", test=test, width=w, height=h, exact=True))
            except station.Unavailable as exc:
                write(dict(type="deferred", reason="station unavailable", winerror=exc.winerror))
                print("Isolated clipboard unavailable", exc.winerror)
    require(not folder.exists(), "fixture cleanup")
    write(dict(type="end", cleaned=True))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("unit", type=Path)
    parser.add_argument("outputs", type=Path)
    parser.add_argument("evidence", type=Path)
    parser.add_argument("--png-only", action="store_true")
    args = parser.parse_args()
    for path, prefix in ((args.unit, "kirizen"), (args.outputs, "outputs")):
        require(path.resolve(strict=True).is_relative_to((ROOT / "target/release").resolve())
                and re.fullmatch(prefix + r"-[a-f0-9]+\.exe", path.name), "expected release test")
    with args.evidence.open("x", encoding="utf-8", newline="\n") as log:
        run(args.unit.resolve(), args.outputs.resolve(),
            lambda row: print(json.dumps(row, separators=(",", ":")), file=log, flush=True), args.png_only)
