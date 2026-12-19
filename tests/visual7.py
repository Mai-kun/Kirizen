"""Lead-only client captures on the idle 96 DPI dual-SDR fixture.

Use the prebuilt release and a new output directory. Only PrintWindow pixels
from our foreground clients are retained. No Apply, recording or clipboard.
"""
import argparse
from contextlib import contextmanager
import ctypes as c
from ctypes import wintypes as wt
import json
from pathlib import Path
import time

from editor45 import (a, r, gate, api, user, P, I, U, check, require, until, pid,
                      fg, EDITOR, position, dpi)
import visual6 as v


class GuiThreadInfo(c.Structure):
    _fields_ = [("size", U), ("flags", U), ("active", P), ("focus", P),
                ("capture", P), ("menu", P), ("move", P), ("caret", P),
                ("caret_rect", wt.RECT)]


thread_info = api(user, "GetGUIThreadInfo", I, U, P)


def focused(p, h, child):
    v.owned(p, h)
    info = GuiThreadInfo(c.sizeof(GuiThreadInfo))
    check(thread_info(check(r.owner(h, None)), c.byref(info)))
    return info.active == h and info.focus == child


@contextmanager
def application(row, exe, args, klass):
    row["binary"] = r.digest(exe)
    with a.covered(37, row) as scene:
        check(position(scene.hwnd, -2, 0, 0, 0, 0, 0x13))
        require(fg() == scene.hwnd, "lost fixture")
        with r.spawn(exe, args, row) as (p, _):
            h = gate.wait_window(klass, p)
            until(lambda: fg() == h, "foreground")
            require(dpi(h) == 96, "unsupported DPI")
            check(position(h, None, 180, 90, 0, 0, 0x15))
            time.sleep(.25)
            yield p, h
            require(p.wait(timeout=5) == 0, "clean exit")


def configure(root, theme, *, exports=False):
    language = "english" if theme == "light" else "russian"
    action, notices = ("save", "false") if exports else ("copy", "true")
    config = root / "settings.ini"
    config.write_text(
        f"version=1\nlanguage={language}\ntheme={theme}\naccent=14796c\naction={action}\n"
        f"modifiers=3\nkey=119\nresident=false\ntray=false\nhints=true\nnotifications={notices}\n"
        "animations=false\nsound=false\nhistory=false\ndirectory=\n", encoding="utf-8")
    return config


def settings(p, h, row):
    images = {"settings": v.settings(p, h, row)}

    def control(n):
        v.owned(p, h)
        child = check(a.dlg_item(h, n))
        require(pid(child) == p.pid and gate.visible(child), "unexpected control")
        return child

    def crop(rgb, child):
        # Keep the native pixels with a narrow margin around the focus outline.
        area = wt.RECT()
        check(v.window_rect(child, c.byref(area)))
        x, y, w, height = v.dimensions(h)
        left, top = area.left-x-5, area.top-y-5
        right, bottom = area.right-x+5, area.bottom-y+5
        require(0 <= left < right <= w and 0 <= top < bottom <= height, "crop outside client")
        return rgb[top:bottom, left:right]

    if row["dark"]:
        a.command(p, h, 101)
    until(lambda: all(gate.visible(a.dlg_item(h, i)) for i in (120, 121, 122)), "capture controls")
    folder = control(121)
    require(not gate.text(folder), "unexpected destination")
    hints = control(122)
    require(gate.msg(hints, 0xF0, 0, None) == 1, "hints off")  # BM_GETCHECK
    capture = v.render(p, h)
    images["dropdown"] = crop(capture, control(120))
    images["toggle"] = crop(capture, hints)
    v.click(p, h, folder)
    until(lambda: focused(p, h, folder), "folder focus")
    images["field"] = crop(v.render(p, h), folder)
    v.owned(p, h)
    r.chord(9)
    until(lambda: focused(p, h, hints), "Tab to hints")
    images["focus"] = crop(v.render(p, h), hints)
    require((images["focus"] != images["toggle"]).any(), "no visible focus change")
    row["tab_to_hints"] = True

    page = control(106)
    label = "История и файлы" if row["dark"] else "History and files"
    require(gate.text(page) == label, "history navigation label")
    v.click(p, h, page)
    until(lambda: gate.visible(a.dlg_item(h, 162)), "history page")
    require(gate.msg(control(162), 0xF0, 0, None) == 0, "history enabled")
    require(gate.text(control(163)) == "20" and control(164), "history controls")
    images["history"] = v.render(p, h)
    row["history_off"] = True
    return images


def run(folder, write):
    a.ensure_idle()
    require(not r.find(EDITOR, None), "existing editor")
    cursor = wt.POINT()
    check(r.cursor(c.byref(cursor)))
    try:
        with gate.install() as root:
            doc = root / "lake.png"
            image = v.landscape()
            v.png(doc, image)
            for theme in ("light", "dark"):
                config = configure(root, theme)
                digest = r.digest(config)
                for kind, klass, exe, args in [
                    ("editor", EDITOR, a.APP, ["--open", doc]),
                    ("settings", gate.SETTINGS, root / "kirizen-settings.exe", [])]:
                    row = dict(kind=kind, dark=theme == "dark", status="failed", images={})
                    try:
                        with application(row, exe, args, klass) as (p, h):
                            if kind == "editor":
                                rgb = v.editor(p, h, row, image)
                                images = {"editor": rgb, "icons": rgb[:405, :196]}
                            else:
                                images = settings(p, h, row)
                            row["resources"] = a.snapshot(p)
                            a.dismiss(p, h)
                            if kind == "editor":
                                a.command(p, a.dialog(p, "Kirizen"), 6)  # discard fixture
                        require(digest == r.digest(config), "settings changed")
                        for name, pixels in images.items():
                            path = folder / f"{name}-{theme}.png"
                            v.png(path, pixels)
                            row["images"][path.name] = dict(size=pixels.shape[:2][::-1],
                                                           sha256=r.digest(path))
                        row["status"] = "ok"
                    finally:
                        write(row)
    finally:
        user.SetCursorPos(cursor.x, cursor.y)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    dst = parser.parse_args().folder
    dst.mkdir()
    with (dst / "visual.jsonl").open("x", encoding="utf-8") as log:
        run(dst, lambda row: print(json.dumps(row, separators=(",", ":")), file=log, flush=True))
