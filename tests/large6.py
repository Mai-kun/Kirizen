"""Lead-only, unattended 96 DPI Windows regression on a synthetic 3840x1080 PNG.

Measure injected down to first observed preview and button release to a
visible midpoint on 45 distinct four-pixel strokes. Screen sampling includes
scheduling and observer cost. It cannot establish physical scanout or the
exact commit time. No clipboard command or saved desktop pixels.
"""
import argparse
import ctypes as c
from ctypes import wintypes as wt
import json
import math
import subprocess
from pathlib import Path

import numpy as np
from editor45 import (a, r, gate, EDITOR, INK, position, check, require, until,
                      qpc, user, fg, dpi)
from visual6 import dimensions, owned, png


def exercise(p, root, row):
    h = gate.wait_window(EDITOR, p)
    until(lambda: fg() == h, "editor foreground")
    require(dpi(h) == 96, "unsupported DPI")
    x, y, w, height = dimensions(h)
    require(w > 760 and height > 560, "canvas too small")
    cx = x + 196 + (w - 208)//2
    cy = y + 112 + (height - 144)//2
    paper = [213, 230, 239]  # BGR, center 512x512 part of the test PNG

    def safe(px, py):
        owned(p, h)
        require(r.at(wt.POINT(px, py)) == h, "canvas occluded")

    def pixel(dx, dy, expected, reason):
        def matches():
            safe(cx+dx, cy+dy)
            return r.read(cx+dx, cy+dy, 1, 1)[0, 0, :3].tolist() == expected
        until(matches, reason, 4)

    pixel(0, 0, paper, "initial fit")
    row["visible"] = qpc()
    a.command(p, h, 125)  # Actual size. Check an interior point outside the fitted block.
    pixel(-180, 0, paper, "actual size")
    row["initial"] = a.snapshot(p)
    row["strokes"] = []
    for i in range(45):
        dy = (i-22)*8
        pixel(-180, dy, paper, "stroke start")
        safe(cx+180, cy+dy)
        event = dict(index=i)
        row["strokes"].append(event)
        event["down"] = r.mouse(cx-180, cy+dy, "down")
        try:
            pixel(-180, dy, INK, "pen preview")
            event["preview"] = qpc()
            safe(cx+180, cy+dy)
            event["move"] = r.mouse(cx+180, cy+dy)
        finally:
            event["up"] = r.mouse(cx+180, cy+dy, "up")
        pixel(0, dy, INK, "stroke midpoint")
        event["midpoint"] = qpc()
        if i in (0, 14, 29, 44):
            event["resources"] = a.snapshot(p)

    # Verify a real history change, independently of any visible drag preview.
    owned(p, h)
    r.chord(17, 90)
    pixel(0, 176, paper, "undo last stroke")
    row["undo"] = a.snapshot(p)
    r.chord(17, 89)
    pixel(0, 176, INK, "redo last stroke")
    row["redo"] = a.snapshot(p)
    require(gate.text(h).startswith("*"), "missing dirty indicator")

    # Cancel the separate redaction confirmation. An ordinary save must
    # now be blocked even with an automatic destination configured.
    # 163 is a visibility group, not a native control ID. The active-tool
    # label mirrors the localized title of the selected button.
    label = check(a.dlg_item(h, 190))
    expected = gate.text(check(a.dlg_item(h, 115)))
    require("redact" in expected.lower(), "unexpected tool")
    a.command(p, h, 115)
    until(lambda: gate.text(label) == expected, "redaction tool active")
    safe(cx-100, cy-90)
    safe(cx+100, cy+90)
    r.mouse(cx-100, cy-90, "down")
    try:
        r.mouse(cx+100, cy+90)
    finally:
        r.mouse(cx+100, cy+90, "up")
    confirm = a.dialog(p, "Kirizen")
    a.command(p, confirm, 7)  # No
    until(lambda: fg() == h and not gate.visible(confirm), "decline redaction")
    row["declined"] = True
    owned(p, h)
    r.chord(17, 83)
    guard = a.dialog(p, "Kirizen")
    until(lambda: fg() == guard, "guard foreground")
    row["guard_buttons"] = [i for i in [1, 2, 6, 7] if a.dlg_item(guard, i)]
    require(a.lookup(guard, None, "Button", None), "missing acknowledgment")
    item = None
    while (item := a.lookup(guard, item, "Static", None)):
        if "redact" in gate.text(item).lower():
            break
    require(item, "unexpected save dialog")
    require(not any(i in row["guard_buttons"] for i in [6, 7]), "confirmation repeated")
    a.dismiss(p, guard)
    until(lambda: fg() == h, "return to editor")
    require(gate.text(h).startswith("*"), "masked export marked document saved")
    require(list(root.glob("*.png")) == [root/"large.png"], "unexpected output")
    row["save_blocked"] = True
    # Now verify an explicit release through the native save dialog.
    safe(cx-100, cy-90)
    safe(cx+100, cy+90)
    r.mouse(cx-100, cy-90, "down")
    try:
        r.mouse(cx+100, cy+90)
    finally:
        r.mouse(cx+100, cy+90, "up")
    confirm = a.dialog(p, "Kirizen")
    require(a.dlg_item(confirm,6) and a.dlg_item(confirm,7), "confirmation")
    a.command(p, confirm, 6)
    masked = root/"release.png"
    a.destination(p,masked)
    until(lambda: fg() == h and masked.is_file(), "released PNG")
    result = subprocess.check_output(["magick", masked, "-depth", "8", "rgb:-"], timeout=12)
    pixels = np.frombuffer(result,dtype=np.uint8).reshape((1080,3840,3))
    black = ~pixels.any(axis=2)
    mid_x = (w-208)//2 + (3840-(w-208))//2
    mid_y = (height-144)//2 + (1080-(height-144))//2
    require(black.sum() == 201*181 and
            black[mid_y-90:mid_y+91,mid_x-100:mid_x+101].all(), "black mask geometry")
    row["masked_pixels"] = int(black.sum())
    masked.unlink()
    pixel(0,0,INK,"original retained")
    require(gate.text(h).startswith("*"), "redaction lost dirty state")
    row["final"] = a.snapshot(p)
    a.dismiss(p, h)
    a.command(p, a.dialog(p, "Kirizen"), 6)  # discard synthetic work
    r.record_exit(row, p)
    require(p.wait(timeout=3) == 0, "dirty close")


def run(row):
    a.ensure_idle()
    require(not r.find(EDITOR, None), "existing editor")
    with gate.install() as root:
        doc = root/"large.png"
        image = np.full((1080, 3840, 3), 54, dtype=np.uint8)
        image[284:796, 1664:2176] = [239, 230, 213]
        png(doc, image)
        del image
        digest = r.digest(doc)
        (root/"settings.ini").write_text(
            "version=1\nlanguage=english\ntheme=dark\naccent=14796c\naction=save\n"
            "modifiers=3\nkey=119\nresident=false\ntray=false\nhints=true\n"
            f"notifications=false\nanimations=false\nsound=false\ndirectory={root}\n",
            encoding="utf-8")
        row.update(binary=r.digest(a.APP), deferred_s=gate.quiet())
        cursor = wt.POINT()
        check(r.cursor(c.byref(cursor)))
        try:
            with a.covered(37, row) as scene:
                check(position(scene.hwnd, -2, 0, 0, 0, 0, 0x13))
                require(fg() == scene.hwnd, "lost fixture")
                row["before"] = a.system_times()
                with r.spawn(a.APP, ["--open", doc], row) as (p, _):
                    exercise(p, root, row)
                row["after"] = a.system_times()
                row["compiler_after"] = gate.compilers()
            require(r.digest(doc) == digest and len(list(root.glob("*.png"))) == 1,
                    "unexpected file changes")
            require(not r.find(EDITOR, None), "editor survived")
        finally:
            user.SetCursorPos(cursor.x, cursor.y)

    def stats(start, end):
        values = sorted((s[end]-s[start][0])*1000/a.FREQ for s in row["strokes"])
        return dict(n=len(values), p50=values[len(values)//2],
                    p95=values[math.ceil(.95*len(values))-1], maximum=values[-1])

    row.update(status="ok", down_preview_ms=stats("down", "preview"),
               up_midpoint_ms=stats("up", "midpoint"),
               busy_pct=a.png.load_percent(row["before"], row["after"]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    result = dict(kind="large", freq=a.FREQ, status="failed")
    with args.log.open("x", encoding="utf-8") as out:
        try:
            run(result)
        except Exception as exc:
            result.update(failure=type(exc).__name__)
            raise
        finally:
            print(json.dumps(result, separators=(",", ":")), file=out)
