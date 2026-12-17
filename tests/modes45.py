"""Functional-only, unattended dual-SDR fixture. Run prebuilt workers as lead.

All keys are SendInput unless explicitly identified as window messages.
Temporary automatic PNG saves only, no clipboard or persistent settings.
"""
import argparse
from contextlib import ExitStack, closing
import ctypes as c
from ctypes import wintypes as wt
import json
from pathlib import Path

import product
from product import a, check, require, r, until


def settings(package, delay):
    (package / "settings.ini").write_text(
        "version=1\nlanguage=english\ntheme=system\naccent=14796c\naction=save\n"
        "modifiers=3\nkey=119\nresident=false\ntray=false\nhints=false\n"
        "notifications=false\nanimations=false\nsound=false\n"
        f"directory={package}\ndelay={delay}\n", encoding="utf-8")


def expect_view(h, oracle, area=None, lasso=False):
    # Before selection and with hints disabled, verify every visible pixel.
    # During selection only the two compact dimensions panels may differ.
    expected = oracle.copy()
    expected[:, :, :3] >>= 1
    if area:
        x, y, b, d = area
        expected[y:d, x:b] = oracle[y:d, x:b]
        if lasso:
            expected[y+10:d, x+10:b] = 255
        else:
            expected[[y, d-1], x:b] = 255
            expected[y:d, [x, b-1]] = 255

    def matches():
        require(r.fg() == h, "overlay lost foreground")
        r.dwm.DwmFlush()
        shown = r.read(*r.BOX)
        if area:
            for center in (960, 2880):
                for top in (6, 1051):
                    sl = (slice(top, top+23), slice(center-84, center+84))
                    shown[sl] = expected[sl]
        return r.difference(shown, expected) == 0

    until(matches, "incorrect displayed pixels", 3)


def verify_file(package, row, expected):
    files = list(package.glob("*.png"))
    require(len(files) == 1, "unexpected file count")
    file = files[0]
    h, w, _ = expected.shape
    meta = dict(width=w, height=h, x0=0, y0=0, pattern="fixture",
                bytes=file.stat().st_size)
    if row["case"] in ("lasso","panel"):
        import subprocess
        import numpy as np
        rgba=subprocess.check_output(["magick",str(file),"-depth","8","RGBA:-"])
        actual=np.frombuffer(rgba,dtype=np.uint8).reshape(h,w,4)
        target=expected.copy()
        target[:,:,3]=255
        target[10:,10:]=0
        require(np.array_equal(actual,target[:,:,[2,1,0,3]]),"RGBA differs")
        file.unlink()
        row.update(decoded=True,pixels=w*h,size=meta["bytes"],alpha=True)
        return
    a.png.check_chunks(file, meta)
    # Reuse the independent GDI+ pixel reader with the known composited
    # fixture in place of its built-in single-monitor gradient.
    before = a.png.expected
    try:
        a.png.expected = lambda _, x, y: tuple(expected[y, x, i] for i in range(3))
        with a.png.decoder() as decode:
            decode(file, meta)
    finally:
        a.png.expected = before
    file.unlink()
    row.update(decoded=True, pixels=w*h, size=meta["bytes"])


def gesture(h, points):
    x, y = points[0]
    require(r.fg() == h and r.at(wt.POINT(x, y)) == h, "unsafe pointer target")
    r.mouse(x, y, "down")
    try:
        # Await each vertex to prevent Windows coalescing polygon corners.
        r.marker({}, x, y)
        for x, y in points[1:]:
            require(r.fg() == h, "lost pointer target")
            r.mouse(x, y)
            r.marker({}, x, y)
    finally:
        r.mouse(x, y, "up")
    until(lambda: not r.held(1) & 0x8000, "button release")


def keys(h, *codes):
    require(r.fg() == h, "lost foreground")
    return r.chord(*codes)


def interact(h, case, oracle, row):
    """Return expected output crop or None for cancellations."""
    expect_view(h, oracle)
    row["initial_rgb"] = True
    if case == "display":
        check(r.send(h, 0x007e, 0, 0))  # injected WM_DISPLAYCHANGE
        return None
    lasso = case in ("lasso", "panel")
    if lasso:
        keys(h, ord("F"))
        dx = 930 if case == "panel" else 0
        gesture(h, [(x + dx, y) for x, y in
                    [(10, 10), (40, 10), (40, 20), (20, 20), (20, 40), (10, 40)]])
        area = [1930 + dx, 10, 1960 + dx, 40]
    elif case in ("all", "delay"):
        keys(h, ord("A"))
        area = [0, 0, 3840, 1080]
    elif case in ("left", "right", "window"):
        x = -1200 if case != "right" else 600
        r.mouse(x, 270)
        until(lambda: cursor() == (x, 270), "pointer move")
        if case == "window":
            keys(h, ord("W"))
            area = [450, 180, 770, 340]
        else:
            keys(h, ord("M"))
            area = [0, 0, 1920, 1080] if x < 0 else [1920, 0, 3840, 1080]
    elif case == "repeat":
        keys(h, ord("R"))
        area = [1750, 250, 2117, 460]
    elif case == "no_previous":
        keys(h, ord("A"))
        expect_view(h, oracle, [0, 0, 3840, 1080])
        keys(h, ord("R"))
        expect_view(h, oracle)
        keys(h, 27)
        return None
    else:
        require(case == "resize", "unknown mode")
        r.mouse(-200, 320)
        until(lambda: cursor() == (-200, 320), "pointer move")
        keys(h, ord("Z"))
        sample = oracle[320, 1720, :3]
        until(lambda: r.np.array_equal(r.read(-116, 404, 1, 1)[0, 0, :3], sample),
              "undimmed lens sample")
        keys(h, ord("Z"))
        expect_view(h, oracle)
        row["lens_restored"] = True
        keys(h, ord("A"))
        expect_view(h, oracle, [0, 0, 3840, 1080])
        gesture(h, [(195, 460), (-170, 250)])
        expect_view(h, oracle, [1750, 250, 2116, 461])
        keys(h, 0x10, 0x27)
        keys(h, 0x10, 0x26)
        area = [1750, 250, 2117, 460]

    row["rect"] = area
    expect_view(h, oracle, area, lasso)
    row["preview_rgb"] = True
    x, y, b, d = area
    expected = oracle[y:d, x:b].copy()
    if lasso:
        expected[10:, 10:] = 255
        if case == "panel":
            until(lambda: r.difference(r.read(940, 10, 30, 30), expected) == 0,
                  "old hint overlapped preview")
            row["overlap_checked"] = True
    row["save"] = keys(h, 17, 83)
    return expected


def cursor():
    p = wt.POINT()
    check(r.cursor(c.byref(p)))
    return p.x, p.y


def trial(package, listener, row):
    case = row["case"]
    delayed = case in ("delay", "delay_cancel")
    settings(package, 3 if delayed else 0)
    with ExitStack() as stack:
        scene = stack.enter_context(a.covered(37, row))
        oracle = scene.pixels.copy()
        if case == "window":
            # A second topmost popup occludes part of the target. W must
            # retain the visible occluder inside the suggested rectangle.
            for x, y, w, h, idx in [(-1470, 180, 320, 160, 53), (-1420, 210, 40, 40, 78)]:
                top = stack.enter_context(closing(r.Scene(x, y, w, h, idx)))
                oracle[y:y+h, x+1920:x+1920+w] = top.pixels
            until(lambda: not r.difference(r.read(*r.BOX), oracle), "uncovered window")
        require(r.fg() == scene.hwnd and not r.find(a.WINDOW, None), "unsafe activation")
        if listener:
            owner, job = listener
            require(owner.poll() is None, "lost listener")
            row["request"], row["launched"] = r.chord(*r.HOT)
            h = until(lambda: r.find(a.WINDOW, None), "worker missing", 15)
            worker = stack.enter_context(closing(r.Child(r.pid(h))))
            member = a.I()
            check(a.job_member(worker._handle, job, c.byref(member)))
            require(member.value, "foreign worker")
            row.update(pid=worker.pid, created=r.creation(worker))
        else:
            worker, _ = stack.enter_context(r.spawn(a.APP, [], row))
        expected = None
        if delayed:
            countdown = until(lambda: r.find("KirizenDelay", None), "countdown missing", 15)
            require(r.pid(countdown) == worker.pid, "foreign countdown")
            until(lambda: r.fg() == countdown, "countdown foreground")
            row["countdown"] = r.qpc()
            if case == "delay_cancel":
                row["cancel"] = keys(countdown, 27)
            else:
                scene.change(82)
                oracle = scene.pixels
        if case != "delay_cancel":
            h = until(lambda: r.find(a.WINDOW, None), "overlay missing", 15)
            require(r.pid(h) == worker.pid and worker.poll() is None, "foreign overlay")
            until(lambda: r.fg() == h, "overlay foreground")
            row["foreground"] = r.qpc()
            if delayed:
                require(row["foreground"] - row["request"] >= 3*r.FREQ, "early freeze")
            expected = interact(h, case, oracle, row)
        r.record_exit(row, worker)
        status = a.U()
        check(a.exit_code(int(worker._handle), c.byref(status)))
        row["code"] = status.value
        require(not status.value and not r.find(a.WINDOW, None)
                and not r.find("KirizenDelay", None), "worker cleanup")
        if expected is not None:
            verify_file(package, row, expected)
        require(not list(package.glob("*.png")), "unexpected export")


def run(write, panel_only=False):
    with product.install() as package, ExitStack() as stack:
        displays = r.monitor_details()
        require([(v["x"], v["y"], v["w"], v["h"], v["dpi"], v["rotation"], v["color"])
                 for v in displays] == [(0, 0, 1920, 1080, 96, 0, "SDR"),
                                        (-1920, 0, 1920, 1080, 96, 0, "SDR")], "display configuration")
        write(dict(kind="host", freq=r.FREQ, displays=displays, functional_only=True,
                   hashes={p.name: r.digest(p) for p in (a.APP, a.LISTENER)}))
        a.ensure_idle()
        stack.callback(a.user.SetCursorPos, *cursor())
        settings(package, 0)
        shared = ["left", "right", "all", "window", "lasso", "resize"]
        schedules = [("A", shared + ["repeat"]), ("B", ["no_previous"] + shared
                                                           + ["display", "delay_cancel", "delay"])]
        for mode, cases in ([("B", ["panel"])] if panel_only else schedules):
            with ExitStack() as lifetime:
                listener = lifetime.enter_context(a.resident(write, a.LISTENER)) if mode == "A" else None
                for case in cases:
                    row = dict(kind="mode", mode=mode, case=case, status="error")
                    try:
                        require(r.monitor_details() == displays, "topology change")
                        trial(package, listener, row)
                        row["status"] = "ok"
                    except Exception as exc:
                        row["reason"] = type(exc).__name__
                        if type(exc) in (ValueError, TimeoutError):
                            row["detail"] = str(exc)[:65]
                        raise
                    finally:
                        write(row)
                        print(mode, case, row["status"], flush=True)
        write(dict(kind="end", at=r.qpc()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--panel", action="store_true")
    args = parser.parse_args()
    with args.log.open("x", encoding="utf-8", newline="\n") as out:
        run(lambda row: print(json.dumps(row, separators=(",", ":")), file=out, flush=True), args.panel)
