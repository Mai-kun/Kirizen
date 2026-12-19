"""Lead-only recorder UI probe on the idle 96 DPI dual-SDR fixture.

Run against the prebuilt release with a new evidence directory. Print only
the idle recorder client. Never open an audio list or accept a destination.
"""
import argparse
import ctypes as c
from ctypes import wintypes as wt
import json
from pathlib import Path
import shutil

from editor45 import a, r, gate, api, user, P, U, check, require, until, pid, fg, enabled
from visual6 import owned, dimensions, render, png
from visual7 import application, focused


RECORDER = "KirizenRecorder"
REGION = "KirizenRecordingRegion"
owner = api(user, "GetWindow", P, P, U)


def save_dialog(p, h):
    # The OS chooses a localized title. Do not read names or paths.
    dialog = None
    while (dialog := a.lookup(None, dialog, "#32770", None)):
        if (dialog == fg() and pid(dialog) == p.pid and owner(dialog, 4) == h
                and gate.visible(dialog) and not enabled(h)
                and a.dlg_item(dialog, 1) and a.dlg_item(dialog, 2)):
            return dialog


def region(p, h, drag):
    owned(p, h)
    a.command(p, h, 100)  # Opens the region picker before any output.
    popup = gate.wait_window(REGION, p)
    until(lambda: fg() == popup, "region foreground")
    owned(p, popup)
    require(not gate.visible(h) and dimensions(popup) == r.BOX, "region geometry")
    if drag:
        start, end = (319, 519), (-320, 160)
        require(all(r.at(wt.POINT(*point)) == popup for point in (start, end)),
                "region covered")
        r.mouse(*start, "down")
        try:
            owned(p, popup)
            r.mouse(*end)
        finally:
            r.mouse(*end, "up")
        dialog = until(lambda: save_dialog(p, h), "owned save dialog", 15)
        owned(p, dialog)
        cancel = check(a.dlg_item(dialog, 2))
        require(pid(cancel) == p.pid and enabled(cancel) and gate.visible(cancel),
                "missing Cancel")
        a.command(p, dialog, 2)
    else:
        r.chord(27)
    until(lambda: fg() == h and gate.visible(h) and enabled(h) and not r.find(REGION, None),
          "return to recorder")
    owned(p, h)


def exercise(p, h, row, folder):
    ru = row["language"] == "russian"

    def control(n):
        owned(p, h)
        item = check(a.dlg_item(h, n))
        require(pid(item) == p.pid and gate.visible(item), "unexpected recorder control")
        return item

    def index(n):
        return gate.msg(control(n), 0x147, 0, None)  # CB_GETCURSEL

    def idle():
        require(index(10) == 0 and enabled(control(100)) and not enabled(control(101))
                and not enabled(control(102)), "expected idle region mode")
        for n in (16, 18):
            require(index(n) == 0 and not gate.msg(control(n), 0x157, 0, None),
                    "audio must be off and closed")

    def verify(gif):
        counts = [3, 3, 2, 4] if gif else [2, 3, 4, 2]
        selected = [1, 1, 0, 1] if gif else [0, 2, 1, 0]
        label = ("Палитра" if ru else "Palette") if gif else (
            "Битрейт видео" if ru else "Video bitrate")
        until(lambda: index(11) == int(gif) and gate.text(control(54)) == label
              and all(bool(enabled(control(i))) != gif for i in range(16, 20)),
              "format transition")
        idle()
        require([gate.msg(control(i), 0x146, 0, None) for i in range(12, 16)] == counts
                and [index(i) for i in range(12, 16)] == selected, "format options")

    require(gate.text(control(51)) == ("Формат" if ru else "Format"), "language")
    verify(False)
    until(lambda: focused(p, h, control(10)), "initial source focus")
    r.chord(9)
    until(lambda: focused(p, h, control(11)), "Tab to format")
    for gif in (False, True):
        if gif:
            require(focused(p, h, control(11)), "lost format focus")
            r.chord(0x28)  # Down selects GIF.
        verify(gif)
        rgb = render(p, h)
        idle()
        fmt = "gif" if gif else "mp4"
        path = folder / f"recorder-{row['language']}-{row['theme']}-{fmt}.png"
        png(path, rgb)
        row["images"][path.name] = dict(size=rgb.shape[:2][::-1], sha256=r.digest(path))
    require(focused(p, h, control(11)), "lost format focus")
    r.chord(0x26)  # Up restores MP4.
    verify(False)
    row.update(format_keyboard=True, audio_off=True, gif_audio_disabled=True)
    region(p, h, drag=False)
    verify(False)
    row["region_escape"] = True
    region(p, h, drag=True)
    verify(False)
    row["drag_save_cancel"] = True
    a.dismiss(p, h)
    r.record_exit(row, p)


def run(folder, write):
    a.ensure_idle()
    require(not r.find(RECORDER, None) and not r.find(REGION, None), "existing recorder")
    cursor = wt.POINT()
    check(r.cursor(c.byref(cursor)))
    try:
        with gate.install() as root:
            exe = root / "kirizen-recorder.exe"
            shutil.copyfile(a.BIN / exe.name, exe)
            config = root / "settings.ini"
            for language in ("english", "russian"):
                for theme in ("light", "dark"):
                    config.write_text(
                        f"version=1\nlanguage={language}\ntheme={theme}\naccent=14796c\naction=save\n"
                        "modifiers=3\nkey=119\nresident=false\ntray=false\nhints=true\nnotifications=false\n"
                        "animations=false\nsound=false\nhistory=false\ndirectory=\n", encoding="utf-8")
                    digest = r.digest(config)
                    files = set(root.iterdir())
                    row = dict(kind="recorder", language=language, theme=theme,
                               status="failed", images={})
                    try:
                        with application(row, exe, [], RECORDER) as (p, h):
                            exercise(p, h, row, folder)
                        require(set(root.iterdir()) == files and r.digest(config) == digest,
                                "portable package changed")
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
    with (dst / "controls.jsonl").open("x", encoding="utf-8") as log:
        run(dst, lambda row: print(json.dumps(row, separators=(",", ":")), file=log, flush=True))
