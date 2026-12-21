"""Lead-only native UI review on the idle 96 DPI dual-SDR test desktop.

The only persisted pixels come from PrintWindow on the client of the spawned,
PID-checked application, never from a screen capture. All documents and settings
are synthetic. This test never clicks Apply, Startup, Copy, Save or History.
"""
import argparse
import ctypes as c
from ctypes import wintypes as wt
import json
from pathlib import Path
import struct
import time
import zlib

import numpy as np
from editor45 import (a, r, gate, api, user, P, I, U, check, require, until, pid,
                      fg, EDITOR, position, client, screen, dpi)
import fixture as g

print_window = api(user, "PrintWindow", I, P, P, U)
window_rect = api(user, "GetWindowRect", I, P, P)


def png(path, rgb):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag+data))

    h, w, _ = rgb.shape
    with path.open("xb") as out:
        out.write(b"\x89PNG\r\n\x1a\n")
        out.write(chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)))
        out.write(chunk(b"IDAT", zlib.compress(b"".join(b"\0"+row.tobytes() for row in rgb))))
        out.write(chunk(b"IEND", b""))


def landscape():
    """Original synthetic fixture. Coordinates are also the annotation oracle."""
    w, h = 896, 504
    y, x = np.ogrid[:h, :w]
    rng = np.random.default_rng(42)
    sky = (np.array([245, 205, 159]) +
           np.clip((320-y)/320, 0, 1)[..., None]*np.array([-122, -37, 26]))
    rgb = np.broadcast_to(sky, (h, w, 3)).copy()
    rgb[(x-623)**2+(y-145)**2 < 65**2] = [255, 247, 205]
    for level in [124, 165, 217, 244]:
        for _ in range(8):
            start = rng.integers(0, w)
            row = level + rng.integers(-7, 7)
            area = np.s_[row:row+2, start:start+rng.integers(25, 167)]
            rgb[area] = .66*rgb[area] + .34*np.array([255, 240, 196])

    flank = abs(x-320)
    ridge = 113 + 0.48*flank - 0.00031*flank**2 + 1.4*np.sin(x*.15)
    ridge = np.maximum(125 + np.sin(x*.27), ridge)
    rgb[y >= ridge] = [80, 107, 136]
    rgb[(y >= ridge) & (x > 315 + 4*np.sin(y*.19) + .47*(y-120))] = [132, 145, 161]
    snow = 154 + 7*np.sin(x*.21) + 10*np.cos(x*.071) + 4*np.sin(x*.52)
    rgb[(y >= ridge) & (y < snow)] = [254, 235, 206]
    for j in range(3):
        xs = np.linspace(0, w, 20)
        height = 227 + 34*j - abs(x-440)*.14 + np.interp(x, xs, rng.uniform(-20, 33, len(xs)))
        rgb[y > height] = [[97, 128, 141], [67, 107, 121], [34, 79, 91]][j]
    # Calm lake, with narrow irregular sun glints.
    rgb[314:] = np.linspace([196, 198, 180], [47, 105, 121], h-314)[:, None, :]
    for row in range(316, h, 2):
        offset = 623+rng.integers(-28, 29)
        span = rng.integers(3, 54)
        rgb[row, offset-span:offset+span] = [248, 220, 179]
        start = rng.integers(0, w)
        rgb[row, start:start+rng.integers(10, 160)] *= .90
    for j, flip in enumerate([False, True]):
        slope = (w-x if flip else x)
        bank = 308 + j*44 + slope*(.26+j*.24) + 9*np.sin(x*.018)
        color = [18, 59, 74] if j == 0 else [16, 49, 62]
        rgb[y > bank] = color
        for _ in range(85):
            off = rng.integers(0, 470 if not flip else 280)
            at = w-off-1 if flip else off
            base = int(bank[0, at]+3)
            length = int(rng.uniform(35, 185)*np.exp(-off/189))
            for step in (0, 1, 2, 3):
                peak = base-length+step*length//5
                depth = length*(5+step)//11
                for yy in range(max(0, peak), min(h, peak+depth)):
                    radius = (yy-peak)//4
                    rgb[yy, max(0, at-radius):at+radius+1] = color
    return rgb.astype("uint8")


def owned(p, h):
    require(p.poll() is None and pid(h) == p.pid and fg() == h, "foreground changed")


def dimensions(h):
    rect, point = wt.RECT(), wt.POINT()
    check(client(h, c.byref(rect)))
    check(screen(h, c.byref(point)))
    return point.x, point.y, rect.right, rect.bottom


def render(p, h, minimum=(600, 400)):
    """Use a zero-filled memory DC and request just the owned client pixels."""
    owned(p, h)
    _, _, w, height = dimensions(h)
    require(minimum[0] <= w <= 1600 and minimum[1] <= height <= 980, "unexpected size")
    bits = P()
    dc = check(g.create_dc(None))
    bitmap = old = None
    try:
        bitmap = check(g.create_dib(dc, g.info(w, height), 0, c.byref(bits), None, 0))
        old = check(g.select_object(dc, bitmap))
        count = w*height*4
        c.memset(check(bits.value), 0, count)
        check(print_window(h, dc, 3))  # PW_CLIENTONLY | PW_RENDERFULLCONTENT
        check(g.flush())
        owned(p, h)
        view = (c.c_uint8*count).from_address(bits.value)
        rgb = np.ctypeslib.as_array(view).reshape(height, w, 4)[:, :, 2::-1].copy()
        require(np.ptp(rgb) > 80, "blank print")
        return rgb
    finally:
        if old:
            g.select_object(dc, old)
        if bitmap:
            g.delete_object(bitmap)
        g.delete_dc(dc)


def click(p, h, child):
    owned(p, h)
    area = wt.RECT()
    check(window_rect(child, c.byref(area)))
    x, y = (area.left+area.right)//2, (area.top+area.bottom)//2
    require(pid(child) == p.pid and r.at(wt.POINT(x, y)) == child, "unsafe click")
    r.mouse(x, y, "down")
    r.mouse(x, y, "up")


def settings(p, h, row):
    require(gate.text(a.dlg_item(h, 100)) == ("Общие" if row["dark"] else "General"), "language")
    r.chord(17, 9)
    combo = check(a.dlg_item(h, 120))
    until(lambda: gate.visible(combo), "capture page")
    dropped = lambda: gate.msg(combo, 0x157, 0, None)
    current = lambda: gate.msg(combo, 0x147, 0, None)
    require(current() == 0, "default action")
    click(p, h, combo)
    until(dropped, "pointer dropdown")
    owned(p, h)
    r.chord(27)
    until(lambda: not dropped(), "dropdown Escape")
    owned(p, h)
    require(current() == 0, "dismissal changed selection")
    r.chord(0x73)  # F4 opens the focused native list
    until(dropped, "keyboard dropdown")
    owned(p, h)
    r.chord(0x23)  # End, OCR is last
    r.chord(13)
    until(lambda: not dropped() and current() == 5, "keyboard selection")
    row.update(pointer_open=True, keyboard=True, escape=True)
    owned(p, h)
    if row["dark"]:
        click(p, h, a.dlg_item(h, 103))
        until(lambda: gate.visible(a.dlg_item(h, 140)), "appearance page")
    else:
        # Never publish a private destination path.
        require(not gate.text(a.dlg_item(h, 121)), "unexpected destination")
    time.sleep(.25)
    return render(p, h)


def editor(p, h, row, image):
    x, y, width, height = dimensions(h)
    cw, ch = width-208, height-144
    require(cw >= 896 and ch >= 504, "canvas too small")
    left, top = 196+(cw-896)//2, 112+(ch-504)//2

    def sample():
        return render(p, h)[top:top+504, left:left+896]

    def command(n):
        owned(p, h)
        require(n not in (128, 129), "output forbidden")
        a.command(p, h, n)

    def draw(n, start, end):
        command(n)
        time.sleep(.09)
        owned(p, h)
        locations = [(x+left+i, y+top+j) for i, j in (start, end)]
        require(all(r.at(wt.POINT(*point)) == h for point in locations), "canvas occluded")
        r.mouse(*locations[0], "down")
        try:
            r.mouse(*locations[1])
        finally:
            r.mouse(*locations[1], "up")
        time.sleep(.12)

    command(125)
    until(lambda: np.array_equal(sample(), image), "100% source oracle")
    for n in (111, 112):
        draw(n, (210, 86), (449, 258))
        until(lambda: np.any(sample() != image), "filter absent")
        command(120)
        until(lambda: np.array_equal(sample(), image), "undo mismatch")
    row["filters_undo"] = True
    command(100)
    command(170)
    until(lambda: gate.text(a.dlg_item(h, 140)).lower() == "#eb4747", "swatch")
    draw(113, (211, 57), (211, 57))
    until(lambda: np.any(sample()[40:76, 195:228] != image[40:76, 195:228]), "marker")
    draw(104, (233, 63), (305, 110))
    draw(113, (740, 128), (740, 128))
    draw(116, (564, 231), (682, 231))
    until(lambda: np.any(sample()[228:235, 598:648] != image[228:235, 598:648]), "double arrow")
    command(104)
    time.sleep(.25)
    rgb = render(p, h)
    require(np.array_equal(rgb[top+300:top+504, left:left+896], image[300:]), "landscape")
    row.update(steps=True, double_arrow=True)
    return rgb


def run(folder, write):
    a.ensure_idle()
    require(not r.find(EDITOR, None), "existing editor")
    cursor = wt.POINT()
    check(r.cursor(c.byref(cursor)))
    image = landscape()
    try:
        with gate.install() as root:
            doc = root/"lake.png"
            png(doc, image)
            for dark, language, theme in [(False, "english", "light"), (True, "russian", "dark")]:
                config = root/"settings.ini"
                config.write_text(
                    f"version=1\nlanguage={language}\ntheme={theme}\naccent=14796c\naction=copy\n"
                    "modifiers=3\nkey=119\nresident=false\ntray=false\nhints=true\nnotifications=true\n"
                    "animations=false\nsound=false\ndirectory=\n", encoding="utf-8")
                digest = r.digest(config)
                for kind, klass, exe, args in [
                    ("editor", EDITOR, a.APP, ["--open", doc]),
                    ("settings", gate.SETTINGS, root/"kirizen-settings.exe", [])]:
                    row = dict(kind=kind, dark=dark, binary=r.digest(exe), status="failed")
                    try:
                        with a.covered(37, row) as scene:
                            check(position(scene.hwnd, -2, 0, 0, 0, 0, 0x13))
                            require(fg() == scene.hwnd, "lost fixture")
                            with r.spawn(exe, args, row) as (p, _):
                                h = gate.wait_window(klass, p)
                                until(lambda: fg() == h, "foreground")
                                require(dpi(h) == 96, "unsupported DPI")
                                check(position(h, None, 180, 90, 0, 0, 0x15))
                                time.sleep(.25)
                                rgb = editor(p, h, row, image) if kind == "editor" else settings(p, h, row)
                                row["client"] = list(rgb.shape[:2][::-1])
                                row["resources"] = a.snapshot(p)
                                a.dismiss(p, h)
                                if kind == "editor":
                                    a.command(p, a.dialog(p, "Kirizen"), 6)  # discard fixture
                                require(p.wait(timeout=5) == 0, "clean exit")
                            require(digest == r.digest(config), "settings changed")
                            file = folder/f"{kind}-{theme}.png"
                            png(file, rgb)
                            row.update(status="ok", sha256=r.digest(file))
                    finally:
                        write(row)
    finally:
        user.SetCursorPos(cursor.x, cursor.y)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    dst = parser.parse_args().folder
    dst.mkdir()
    with (dst/"visual.jsonl").open("x", encoding="utf-8") as log:
        run(dst, lambda row: print(json.dumps(row, separators=(",", ":")), file=log, flush=True))
