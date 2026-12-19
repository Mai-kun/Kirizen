"""Lead-only editor export and single-dialog OCR on the idle 96 DPI fixture.

Requires ImageMagick and the installed Windows English OCR engine. Save the
synthetic OCR client beside a fresh log. Never activate either Copy button.
"""
import argparse
import json
import os
from pathlib import Path

import numpy as np
from editor45 import (a, r, gate, EDITOR, position, check, require, until, fg,
                      qpc, pid, enabled, dpi)
from output6 import magick
from visual6 import png, owned, render
from visual7 import application, configure, focused


def exports(p, h, root, rgb, row):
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


def recognize(p, h, row, path):
    owned(p, h)
    row["before_ocr"] = a.snapshot(p)
    a.command(p, h, 130)
    dialog = a.dialog(p, "Kirizen · Local text recognition")
    until(lambda: fg() == dialog, "OCR foreground")
    require(dpi(dialog) == 96, "unsupported OCR DPI")
    check(position(dialog, None, 315, 180, 700, 490, 0x14))

    def control(n):
        owned(p, dialog)
        child = check(a.dlg_item(dialog, n))
        require(pid(child) == p.pid and gate.visible(child), "unexpected OCR control")
        return child

    edit, all_text, selection = control(15), control(12), control(13)
    require(enabled(control(10)) and enabled(control(11)), "language choices")
    require(not gate.text(edit) and not enabled(all_text) and not enabled(selection),
            "unexpected initial OCR state")
    row["ocr_begin"] = qpc()
    a.command(p, dialog, 10)
    text = until(lambda: gate.text(edit), "recognized text", 20)  # WM_GETTEXT
    row["ocr_visible"] = qpc()
    row["after_ocr"] = a.snapshot(p)
    row["exact"] = text == "Summer garden"
    require(row["exact"], "OCR mismatch")
    until(lambda: focused(p, dialog, edit) and enabled(all_text), "OCR ready")
    require(not enabled(selection), "copy selection initially enabled")

    # Select just the second word. The fixture fits the packed EM_GETSEL result.
    gate.msg(edit, 0xB1, 7, 13)  # EM_SETSEL
    require(gate.msg(edit, 0xB0, 0, None) == ((13 << 16) | 7) and enabled(selection),
            "OCR partial selection")
    rgb = render(p, dialog)
    gate.msg(edit, 0xB1, 7, 7)
    require(not enabled(selection) and enabled(all_text), "OCR collapsed selection")
    row["partial_selection"] = True
    owned(p, dialog)
    a.command(p, dialog, 2)
    until(lambda: fg() == h, "return to editor")
    png(path, rgb)
    row["image"] = dict(name=path.name, size=rgb.shape[:2][::-1], sha256=r.digest(path))


def run(row, path, dark):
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
        config = configure(root, "light", exports=True)
        if dark:
            config.write_text(config.read_text(encoding="utf-8").replace("theme=light", "theme=dark"), encoding="utf-8")
        settings_digest = r.digest(config)
        with application(row, a.APP, ["--open", doc], EDITOR) as (p, h):
            if not dark:
                exports(p, h, root, rgb, row)
            recognize(p, h, row, path)
            a.dismiss(p, h)
            r.record_exit(row, p)
        require(not r.find(EDITOR, None), "editor exit")
        require(digest == r.digest(doc) and settings_digest == r.digest(config),
                "fixture modified")
    row["status"] = "ok"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--dark", action="store_true")
    options = parser.parse_args()
    log = options.log
    row = dict(kind="output", freq=a.FREQ, status="failed")
    with log.open("x", encoding="utf-8") as out:
        try:
            run(row, log.with_name("ocr-dark.png" if options.dark else "ocr-light.png"), options.dark)
        except Exception as exc:
            row["failure"] = type(exc).__name__
            raise
        finally:
            print(json.dumps(row, separators=(",", ":")), file=out)
