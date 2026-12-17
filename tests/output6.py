"""Lead-only native editor file dialogs and OCR. No clipboard actions."""
import argparse
import ctypes as c
import json
import os
from pathlib import Path
import subprocess

import numpy as np
from editor45 import a, r, gate, EDITOR, position, check, require, until, fg, qpc
from visual6 import png, owned


def magick(*args):
    return subprocess.check_output(["magick", *args], timeout=15, stderr=subprocess.PIPE)


def exercise(p, root, rgb, row):
    h = gate.wait_window(EDITOR, p)
    until(lambda: fg() == h, "foreground")
    for button, fmt, suffix in [(131, "JPEG", "jpg"), (132, "WebP", "webp")]:
        owned(p, h)
        path = root / ("Снимок." + suffix)
        a.command(p, h, button)
        a.destination(p, path, "Kirizen — " + fmt)
        until(lambda: path.is_file() and fg() == h, "export completion")
        dims = magick("identify", "-format", "%m %wx%h", path)
        require(dims == f"{fmt.upper()} 640x200".encode(), "unexpected format or size")
        decoded = magick(path, "-depth", "8", "rgb:-")
        errors = abs(np.frombuffer(decoded, np.uint8).reshape(rgb.shape).astype(int) - rgb)
        mae = errors.mean(axis=(0, 1))
        row[fmt] = dict(bytes=path.stat().st_size, max=int(errors.max()), mae=mae.tolist())
        require(mae.max() <= 4 if suffix == "jpg" else not errors.any(), "pixel mismatch")

    owned(p, h)
    row["before_ocr"] = a.snapshot(p)
    a.command(p, h, 130)
    title = "Kirizen · Local text recognition"
    chooser = a.dialog(p, title)
    require(not a.dlg_item(chooser, 15) and a.dlg_item(chooser, 11), "language choices")
    row["ocr_begin"] = qpc()
    a.command(p, chooser, 10)
    until(lambda: not gate.visible(chooser), "OCR selection")
    result = a.dialog(p, title)
    lines = check(a.dlg_item(result, 15))
    require(a.dlg_item(result, 12) and gate.msg(lines, 0x18B, 0, None) == 1, "OCR line")
    row["ocr_visible"] = qpc()
    row["after_ocr"] = a.snapshot(p)
    # This synthetic list is static. LB_GETTEXT requires space including the NUL.
    n = gate.msg(lines, 0x18A, 0, None)
    require(0 < n <= 1024, "line length")
    text = c.create_unicode_buffer(n+1)
    require(gate.msg(lines, 0x189, 0, text) == n, "line retrieval")
    row["exact"] = text.value == "Summer garden"
    a.command(p, result, 2)
    until(lambda: fg() == h, "return to editor")
    a.dismiss(p, h)
    r.record_exit(row, p)
    require(p.wait(timeout=4) == 0 and not r.find(EDITOR, None), "editor exit")
    require(row["exact"], "OCR mismatch")


def run(row):
    font = Path(os.environ["SystemRoot"]) / "Fonts" / "segoeui.ttf"
    data = magick("-size", "640x200", "xc:white", "-font", font, "-pointsize", "48",
                  "-gravity", "center", "-fill", "black", "-annotate", "+0+0",
                  "Summer garden", "-depth", "8", "rgb:-")
    rgb = np.frombuffer(data, np.uint8).reshape(200, 640, 3).copy()
    rgb[:16] = [32, 80, 196]
    rgb[-16:] = [192, 60, 16]
    a.ensure_idle()
    require(not r.find(EDITOR, None), "existing editor")
    with gate.install() as root:
        doc = root / "text.png"
        png(doc, rgb)
        digest = r.digest(doc)
        (root / "settings.ini").write_text(
            "version=1\nlanguage=english\ntheme=light\naccent=14796c\naction=save\n"
            "modifiers=3\nkey=119\nresident=false\ntray=false\nhints=true\nnotifications=false\n"
            "animations=false\nsound=false\ndirectory=\n", encoding="utf-8")
        row["binary"] = r.digest(a.APP)
        with a.covered(37, row) as scene:
            check(position(scene.hwnd, -2, 0, 0, 0, 0, 0x13))
            require(fg() == scene.hwnd, "lost fixture")
            with r.spawn(a.APP, ["--open", doc], row) as (p, _):
                exercise(p, root, rgb, row)
        require(digest == r.digest(doc), "input modified")
    row["status"] = "ok"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    row = dict(kind="output", freq=a.FREQ, status="failed")
    with parser.parse_args().log.open("x", encoding="utf-8") as out:
        try:
            run(row)
        except Exception as exc:
            row["failure"] = type(exc).__name__
            raise
        finally:
            print(json.dumps(row, separators=(",", ":")), file=out)
