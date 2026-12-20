"""Lead-only, unattended x64 Windows editor study. Use only a 96 DPI SDR desktop.

Run on the prebuilt release. Keep all synthetic PNGs in the disposable package.
No Copy command, clipboard API, startup change or image bytes in the evidence.
"""
import argparse
import ctypes as c
from ctypes import wintypes as wt
import json
import math
from pathlib import Path
import struct
import zlib

import numpy as np
import product as gate
import app as a
from app import r, require, check, until, api, U, P, I, user, fg, pid, qpc, snapshot

EDITOR = "KirizenEditor"
client = api(user, "GetClientRect", I, P, P)
screen = api(user, "ClientToScreen", I, P, P)
dpi = api(user, "GetDpiForWindow", U, P)
position = api(user, "SetWindowPos", I, P, P, I, I, I, I, U)
enabled = api(user, "IsWindowEnabled", I, P)
W, H = 480, 272
INK = [71, 71, 235]  # 24-bit BGR sample for #EB4747


def source(path):
    """Unfiltered, opaque, synthetic RGB8 test input with unique coordinates."""
    y, x = np.indices((H, W))
    bgr = np.stack((x % 256, y % 256, 39 + x // 256 + y // 256 * 3), axis=2).astype("uint8")
    rgb = bgr[:, :, ::-1]
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag+data))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" +
                     chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0)) +
                     chunk(b"IDAT", zlib.compress(b"".join(b"\0"+line.tobytes() for line in rgb))) +
                     chunk(b"IEND", b""))
    return bgr


def verify(path, expected):
    """Decode independently through GDI+. Use the same channel oracle as 2.2
    with this specific test's post-edit expected samples instead of a pattern."""
    height, width, _ = expected.shape
    meta = dict(width=width, height=height, x0=0, y0=0, pattern="edited", bytes=path.stat().st_size)
    a.png.check_chunks(path, meta)
    prior = a.png.expected
    try:
        a.png.expected = lambda pattern, x, y: expected[y].T
        with a.png.decoder() as decode:
            decode(path, meta)
    finally:
        a.png.expected = prior


def exercise(p, row, package, src):
    def editor():
        h = r.find(EDITOR, None)
        if h and pid(h) == p.pid and fg() == h and gate.visible(h):
            return h
    h = until(editor, "editor foreground", 18)
    row["foreground"] = qpc()
    require(dpi(h) == 96, "unsupported DPI")
    rct, pt = wt.RECT(), wt.POINT()
    check(client(h, c.byref(rct)))
    check(screen(h, c.byref(pt)))
    cw, ch = rct.right - 208, rct.bottom - 144
    require(cw > W and ch > H, "small editor canvas")
    ox = pt.x + 196 + (cw-W)//2
    oy = pt.y + 112 + (ch-H)//2

    def sample(x, y, w=1, height=1):
        sx, sy = ox+x, oy+y
        require(editor() == h and p.poll() is None and r.at(wt.POINT(sx, sy)) == h,
                "editor occluded")
        return r.read(sx, sy, w, height)[:, :, :3]

    def pixel(x, y, value, reason):
        until(lambda: np.array_equal(sample(x, y)[0, 0], value), reason)

    def control(n):
        child = check(a.dlg_item(h, n))
        require(pid(child) == p.pid, "foreign child")
        return child

    def command(n):
        require(n != 128 and editor() == h and gate.visible(control(n))
                and enabled(control(n)), "unsafe button")
        a.command(p, h, n)

    def value(n, label):
        item = control(n)
        until(lambda: gate.visible(item), "missing text field")
        buf = c.create_unicode_buffer(label)
        result = P()
        check(a.send_timeout(item, 12, 0, buf, 2, 2000, c.byref(result)))
        require(result.value and gate.text(item) == label, "field mismatch")

    def drag(x, y, end_x, end_y, measure=False):
        start = (ox+x, oy+y)
        end = (ox+end_x, oy+end_y)
        require(editor() == h and r.at(wt.POINT(*start)) == r.at(wt.POINT(*end)) == h,
                "unsafe drag")
        down = r.mouse(*start, "down")
        try:
            if measure:
                row["down"] = down
                pixel(x, y, INK, "pen preview")
                row["response"] = qpc()
            r.mouse(*end)
        finally:
            r.mouse(*end, "up")

    def matches(image):
        return np.array_equal(sample(0, 0, W, H), image)

    # Fit scales the synthetic image by >1. The central 4x4 source block
    # shares the same high-order red channel and adjacent green/blue values.
    def first():
        if r.at(wt.POINT(ox+W//2, oy+H//2)) != h:
            return False
        index = sample(W//2, H//2)[0, 0].astype(int)
        return np.all(np.abs(index-src[H//2, W//2]) <= 1)

    until(first, "initial canvas")
    row["visible"] = qpc()
    lang = row["language"]
    require(("Редактор" if lang == "russian" else "Editor") in gate.text(h), "language")
    command(125)
    until(lambda: matches(src), "actual-size indexed PNG")
    row["initial"] = snapshot(p)
    row["modules"] = r.modules(p)
    drag(60, 35, 185, 35, True)
    until(lambda: gate.text(h).startswith("*") and enabled(control(120)), "dirty after pen")
    pixel(120, 35, INK, "committed pen")
    r.chord(17, 90)
    until(lambda: matches(src) and enabled(control(121)), "undo pixels")
    row["undo"] = snapshot(p)
    r.chord(17, 89)
    pixel(120, 35, INK, "redo pixels")
    row["redo"] = snapshot(p)
    check(r.send(h, 0x10, 0, 0))
    dialog = a.dialog(p, "Kirizen")
    a.command(p, dialog, 7)  # No, keep editing.
    until(editor, "discard refusal")
    pixel(120, 35, INK, "dirty image lost")
    require(not list(package.glob("Kirizen-*.png")), "implicit output")
    row["declined_discard"] = True

    if row["seq"] < 2:
        command(101)
        until(lambda: gate.visible(control(151)), "highlighter")
        drag(20, 75, 170, 75)
        blended = (src[75, 80].astype(int)*153 + np.array([54, 224, 255])*102 + 127)//255
        pixel(80, 75, blended, "blended highlighter")
        command(102)
        until(lambda: not gate.visible(control(151)), "eraser")
        drag(75, 75, 90, 75)
        pixel(80, 75, src[75, 80], "eraser restore")
        for i, y in enumerate((112, 145, 180, 218)):
            command(103+i)
            drag(35, y, 150, y+(0 if i < 2 else 29))
            pixel(90, y, INK, "shape " + str(i))
        command(107)
        value(148, "Привет")
        drag(214, 76, 214, 76)
        until(lambda: np.count_nonzero(sample(214, 76, 160, 45) != src[76:121, 214:374]) > 50,
              "text placement")
        row["annotations"] = snapshot(p)
        # Zoom and pan move the view, never the committed image pixels.
        original = sample(0, 0, W, H)
        command(127)
        until(lambda: not matches(original), "zoom")
        command(109)
        before = sample(145, 110, 75, 75)
        drag(145, 110, 185, 125)
        until(lambda: np.array_equal(sample(185, 125, 75, 75), before), "pan")
        command(125)
        until(lambda: matches(original), "pan changed image")
        # Reverse crop, then clockwise rotate. The independent resize oracle
        # selects odd source coordinates for this exact 2:1 reduction.
        command(108)
        drag(464, 264, 5, 5)
        def dimensions(w, height):
            return (gate.text(control(149)), gate.text(control(150))) == (str(w), str(height))
        until(lambda: dimensions(460, 260), "crop dimensions")
        command(122)
        until(lambda: dimensions(260, 460), "rotation dimensions")
        command(110)
        value(149, "130")
        value(150, "230")
        command(123)
        expected = np.rot90(original[5:265, 5:465], -1)[1::2, 1::2]
        command(125)
        x, y = (cw-130)//2 - (cw-W)//2, (ch-230)//2 - (ch-H)//2
        until(lambda: np.array_equal(sample(x, y, 130, 230), expected), "transform mismatch")
        row["transformed"] = snapshot(p)
    else:
        # A disappearing dialog can still be in the composited image even
        # after foreground returns. Use an independent 4-pixel brush oracle.
        expected = src.copy()
        expected[34:38,60:187] = INK
        expected[35:37,59:188] = INK
        initial_mismatch = np.count_nonzero(sample(0,0,W,H)!=expected)
        row["post_dialog_channel_differences"]=int(initial_mismatch)
        until(lambda: matches(expected),"post-dialog brush image")
    if row["seq"]==4:
        # Save during keyboard preview must include the pending operation and
        # exclude both the keyboard crosshair and visible focus rectangle.
        value(141,"1")
        require(editor()==h,"lost keyboard target")
        r.chord(0x75)  # F6
        r.chord(13)
        r.chord(39)
        expected[H//2,W//2:W//2+2]=INK
        row["keyboard_preview"]=True
    row["before_save"] = snapshot(p)
    require(editor() == h, "foreground before save")
    row["save"] = r.chord(17, 83)
    file = until(lambda: next(package.glob("Kirizen-*.png"), None), "save publication")
    row["published"] = qpc()
    until(lambda: not gate.text(h).startswith("*"), "dirty after save")
    row["saved"] = snapshot(p)
    check(r.send(h, 0x10, 0, 0))
    r.record_exit(row, p)
    require(p.wait(timeout=3) == 0, "editor exit")
    verify(file, expected)
    row.update(decoded=True, bytes=file.stat().st_size)
    file.unlink()


def run(write, functional=False):
    a.ensure_idle()
    require(not r.find(EDITOR, None), "existing editor")
    with gate.install() as package:
        path = package / "снимок.png"
        image = source(path)
        digest = r.digest(path)
        write(dict(kind="host", freq=r.FREQ, sha256=r.digest(a.APP),
                   displays=r.monitor_details(), context=a.context()))
        cursor = wt.POINT()
        check(r.cursor(c.byref(cursor)))
        try:
            for seq in range(5):
                language, theme = ("russian", "dark") if seq % 2 else ("english", "light")
                (package / "settings.ini").write_text(
                    f"version=1\nlanguage={language}\ntheme={theme}\naccent=14796c\naction=save\n"
                    "modifiers=3\nkey=119\nresident=false\ntray=false\nhints=true\n"
                    "notifications=false\nanimations=false\nsound=false\ndirectory="+str(package)+"\n",
                    encoding="utf-8")
                row = dict(kind="editor", seq=seq, language=language, theme=theme, status="failed")
                try:
                    if functional:
                        row.update(functional_only=True, compiler_before=gate.compilers())
                    else:
                        row["deferred_s"] = gate.quiet()
                    with a.covered(37, row) as scene:
                        # The normal editor is not topmost. Demote only our synthetic backing.
                        check(position(scene.hwnd, -2, 0, 0, 0, 0, 0x13))
                        require(fg() == scene.hwnd, "lost fixture")
                        row["before"] = a.system_times()
                        with r.spawn(a.APP, ["--open", path], row) as (p, _):
                            exercise(p, row, package, image)
                        row["after"] = a.system_times()
                        row["compiler_after"] = gate.compilers()
                    require(digest == r.digest(path), "modified original")
                    require(not r.find(EDITOR, None), "editor survived")
                    row["status"] = "ok"
                except Exception as exc:
                    row["failure"] = type(exc).__name__
                    raise
                finally:
                    write(row)
        finally:
            user.SetCursorPos(cursor.x, cursor.y)


def replay(path):
    header, *rows = [json.loads(line) for line in path.read_text().splitlines()]
    def stats(values):
        v = sorted(values)
        return dict(n=len(v), min=v[0], p50=v[math.ceil(.5*len(v))-1],
                    p95=v[math.ceil(.95*len(v))-1], max=v[-1])
    require(len(rows) == 5 and header["kind"] == "host", "incomplete")
    for i, row in enumerate(rows):
        require(row["seq"] == i and row["decoded"] and row["status"] == "ok" and
                row["code"] == 0 and not row.get("forced") and row["declined_discard"], "outcome")
        require(row["request"] < row["launched"] <= row["foreground"] <= row["visible"]
                < row["down"][0] < row["response"] < row["save"][0] < row["published"]
                <= row["exit"], "event order")
        for s in ("initial", "undo", "redo", "before_save", "saved"):
            require((row[s]["pid"], row[s]["created"]) == (row["pid"], row["created"]), "subject")
    if any(row.get("functional_only") for row in rows):
        require(all(row.get("functional_only") for row in rows), "mixed purposes")
        return dict(functional_only=True, attempts=len(rows), failed=0,
                    decoded=sum(bool(row["decoded"]) for row in rows))
    def timing(start, end):
        def tick(value):
            return value[0] if isinstance(value, list) else value
        return stats(round((r[end]-tick(r[start]))*1000/header["freq"], 4) for r in rows)
    return dict(attempts=len(rows), failed=0, compiler_after=sum(r["compiler_after"] for r in rows),
                open_ms=timing("request", "visible"), launch_ms=timing("request", "launched"),
                preview_ms=timing("down", "response"), export_ms=timing("save", "published"),
                busy_percent=stats(a.png.load_percent(r["before"], r["after"]) for r in rows),
                private_ws={s:stats(r[s]["private_ws"] for r in rows)
                            for s in ("initial", "undo", "redo", "before_save", "saved")},
                peak_ws=stats(r["saved"]["peak_ws"] for r in rows))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--replay", action="store_true")
    parser.add_argument("--control45", action="store_true")
    parser.add_argument("--functional",action="store_true",help="verify native outputs without scoring latency")
    args = parser.parse_args()
    if args.control45:
        a.BIN = a.ROOT/"target/control45"
    if not args.replay:
        with args.log.open("x", encoding="utf-8", newline="\n") as out:
            run(lambda row: print(json.dumps(row, separators=(",", ":")), file=out, flush=True), functional=args.functional)
    print(json.dumps(replay(args.log), indent=2))
