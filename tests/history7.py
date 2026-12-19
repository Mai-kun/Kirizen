"""Lead-only Settings to history round trip on the idle dual-SDR fixture.

Seed synthetic PNGs directly in a fresh portable store. The only persisted
pixels are PrintWindow renders of the owned browser. No capture or clipboard
commands, listener, sign-in changes or personal preferences.
"""
import argparse
from contextlib import closing, ExitStack
import ctypes as c
import json
from pathlib import Path
import subprocess
import time

import numpy as np
from editor45 import dpi, enabled, position
from flow6 import BROWSER, foreground
import modes45
import product
from product import a, check, msg, r, require, text, until, visible
import visual6


def seed(store):
    # Match the v1 on-disk format. Keep each image at the native 96 DPI
    # preview size so the rendered RGB can be compared without resampling.
    store.mkdir()
    token = "7" * 32
    (store / "kirizen-v1.lock").write_text(token, encoding="ascii")
    lake = visual6.landscape()[68:296, 207:645]
    images = (lake, lake[:, ::-1])
    now = time.time_ns()
    for i, image in enumerate(images):
        ns = now - i * 60_000_000_000
        stamp = time.strftime("%Y%m%d-%H%M%S", time.gmtime(ns // 1_000_000_000))
        visual6.png(store / f"kz-{token}-{stamp}-{ns:020d}-00438x00228.png", image)
    return images


def browse(settings, window, job, images, russian):
    visual6.owned(settings, window)
    require(not r.find(BROWSER, None), "existing browser")
    a.command(settings, window, 164)
    h = until(lambda: r.find(BROWSER, None), "browser launch", 18)
    with closing(r.Child(r.pid(h))) as child:
        member = a.I()
        check(a.job_member(child._handle, job, c.byref(member)))
        require(member.value and foreground(child, BROWSER) == h and dpi(h) == 96,
                "unexpected history worker")
        status = check(a.dlg_item(h, 608))
        items = check(a.dlg_item(h, 601))
        until(lambda: text(status).startswith("Просмотр" if russian else "Preview"),
              "history preview")
        require(text(check(a.dlg_item(h, 609))) == ("История снимков" if russian else "Local history")
                and msg(items, 0x18B, 0, 0) == len(images), "browser contents")  # LB_GETCOUNT

        def preview(index):
            if msg(items, 0x188, 0, 0) == index:  # LB_GETCURSEL
                rgb = visual6.render(child, h)
                if np.array_equal(rgb[62:290, 378:816], images[index]):
                    return (rgb,)

        rgb, = until(lambda: preview(0), "newest preview pixels")
        visual6.owned(child, h)
        modes45.keys(h, 0x28)  # Down selects the older entry.
        until(lambda: preview(1), "keyboard preview pixels")
        visual6.owned(child, h)
        modes45.keys(h, 27)
        require(r.wait(child._handle, 5000) == 0, "history worker still running")
        code = a.U()
        check(a.exit_code(child._handle, c.byref(code)))
        require(code.value == 0, "history worker exit")
    return rgb


def exercise(package, job, settings, row):
    h = foreground(settings, product.SETTINGS)
    russian = row["language"] == "russian"
    store = package / "Kirizen-History-v1"
    config = package / "settings.ini"

    def control(n):
        return check(a.dlg_item(h, n))

    def checked(n):
        return msg(control(n), 0xF0, 0, 0)  # BM_GETCHECK

    require(dpi(h) == 96 and visible(control(106)) and enabled(control(106))
            and text(control(106)) == ("История и файлы" if russian else "History and files"),
            "history navigation")
    a.command(settings, h, 106)
    until(lambda: all(visible(control(i)) and enabled(control(i)) for i in (162, 163, 164)),
          "history controls")
    require(text(control(164)) == ("Открыть историю" if russian else "Open history")
            and checked(162) == 0 and text(control(163)) == "20" and not store.exists(),
            "history defaults")
    row["default_off"] = True
    startup = checked(113)
    check(msg(control(163), 12, 0, c.create_unicode_buffer("2")))  # WM_SETTEXT

    def apply(value):
        visual6.owned(settings, h)
        a.command(settings, h, 162)
        until(lambda: checked(162) == value, "history switch")
        require(not r.find(product.LISTENER, None) and not checked(111) and not checked(112)
                and checked(113) == startup and package == a.APP.parent
                and (package / "kirizen.portable").is_file(), "unsafe settings")
        a.command(settings, h, 1)
        until(lambda: a.dlg_item(h, 150) and text(a.dlg_item(h, 150)) ==
              ("Сохранено" if russian else "Saved"), "apply history")
        lines = config.read_text(encoding="utf-8").splitlines()
        require({f"history={str(value).lower()}", "history_limit=2", "resident=false",
                 "tray=false"}.issubset(lines) and checked(162) == value
                and text(control(163)) == "2", "history persistence")

    apply(True)
    row["enabled"] = True
    images = seed(store)
    before = {p.name: r.digest(p) for p in store.iterdir()}
    rgb = browse(settings, h, job, images, russian)
    row["preview_pixels"] = True
    foreground(settings, product.SETTINGS)
    apply(False)
    row["disabled"] = True
    browse(settings, h, job, images, russian)
    require(before == {p.name: r.digest(p) for p in store.iterdir()}, "history changed")
    row["retained_readable"] = True
    a.dismiss(settings, h)
    require(settings.wait(timeout=5) == 0, "settings exit")
    return rgb


def run(folder, log):
    a.ensure_idle()
    require([(d["x"], d["y"], d["w"], d["h"], d["dpi"], d["rotation"], d["color"])
             for d in r.monitor_details()] == [(0, 0, 1920, 1080, 96, 0, "SDR"),
                                               (-1920, 0, 1920, 1080, 96, 0, "SDR")],
            "display configuration")
    with ExitStack() as stack:
        stack.callback(a.user.SetCursorPos, *modes45.cursor())
        for language, theme in (("english", "light"), ("russian", "dark")):
            row = dict(kind="history", language=language, theme=theme, status="failed")
            try:
                with product.install() as package, a.covered(37, row) as scene:
                    check(position(scene.hwnd, -2, 0, 0, 0, 0, 0x13))
                    require(r.fg() == scene.hwnd and not r.find(BROWSER, None), "unsafe desktop")
                    modes45.settings(package, 0)
                    config = package / "settings.ini"
                    data = config.read_text(encoding="utf-8")
                    config.write_text(data.replace("language=english", f"language={language}")
                                      .replace("theme=system", f"theme={theme}"), encoding="utf-8")
                    exe = package / "kirizen-settings.exe"
                    row.update(settings=r.digest(exe), worker=r.digest(a.APP))
                    with subprocess.Popen([exe], stdout=subprocess.DEVNULL) as settings:
                        job = None
                        try:
                            job = r.guard_listener(settings)
                            rgb = exercise(package, job, settings, row)
                        finally:
                            if settings.poll() is None:
                                row["forced"] = True
                                settings.kill()
                            if job:
                                r.dispose(job)
                image = folder / f"history-{theme}.png"
                visual6.png(image, rgb)
                row.update(status="ok", sha256=r.digest(image))
            finally:
                print(json.dumps(row), file=log, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    dst = parser.parse_args().folder
    dst.mkdir()
    with (dst / "history.jsonl").open("x", encoding="utf-8") as log:
        run(dst, log)
