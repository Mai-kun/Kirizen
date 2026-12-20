"""Lead-only recorder preference checks on the idle dual-SDR 96 DPI fixture.

Use the four prebuilt release binaries and a new JSONL path. Never select an
endpoint, open a device list, start a recording or collect recorder pixels.
"""
import argparse
from contextlib import contextmanager
import ctypes as c
from ctypes import wintypes as wt
import json
from pathlib import Path
import shutil

from controls7 import RECORDER, REGION, owner
from editor45 import (a, r, gate, user, check, require, until, pid, fg, enabled,
                      EDITOR, position, dpi)
from portable8 import last_input
from visual6 import owned
from visual7 import configure


MP4 = (1, 0, 3, 1)
GIF = (2, 2, 1, 3)
# Playback and microphone gains, pointer, countdown, pause and stop shortcuts.
COMMON = (0, 1, 1, 2, 1, 2)
COMMON_IDS = (17, 19, 20, 21, 22, 23)


def expected(fmt, playback="", mic=""):
    # Independent byte oracle for the changed selections, including both banks.
    return (f"version=1\nformat={fmt}\nmp4=1,0,3,1\ngif=2,2,1,3\n"
            f"system={playback}\npreferred_mic={mic}\n"
            "gain=0,1\ncursor=1\ncountdown=2\npause=1\nstop=2\n").encode()


def message(h, code, wp=0, lp=None):
    result = c.c_ssize_t()
    check(a.send_timeout(h, code, wp, lp, 0x22, 2000, c.byref(result)))
    return result.value


def label(h):
    value = c.create_unicode_buffer(256)
    message(h, 13, len(value), value)
    return value.value


class Console:
    def __init__(self, p, h, guard):
        self.p, self.h, self.guard = p, h, guard

    def control(self, n):
        self.guard()
        owned(self.p, self.h)
        child = check(a.dlg_item(self.h, n))
        require(pid(child) == self.p.pid and gate.visible(child), "unexpected control")
        return child

    def select(self, n, index):
        require(n in (*range(11, 16), *COMMON_IDS), "unsafe selection")
        item = self.control(n)
        require(enabled(item) and message(item, 0x14e, index) == index, "selection")
        # CB_SETCURSEL does not notify the parent. Send CBN_SELCHANGE as well.
        message(self.h, 0x111, (1 << 16) | n, item)

    def inspect(self, fmt, video, common=COMMON):
        def index(n):
            return message(self.control(n), 0x147)

        until(lambda: index(11) == fmt and
              all(bool(enabled(self.control(n))) == (fmt == 0) for n in range(16, 20)),
              "format transition")
        require(index(10) == 0 and enabled(self.control(100)) and
                not enabled(self.control(101)) and not enabled(self.control(102)), "busy")
        for n in (16, 18):
            require(index(n) == 0 and not message(self.control(n), 0x157),
                    "audio must be off and closed")
        require(tuple(index(n) for n in range(12, 16)) == video, "video choices")
        require(tuple(index(n) for n in COMMON_IDS) == common, "shared choices")

    def warning(self):
        dialog = a.dialog(self.p, "Kirizen")
        until(lambda: fg() == dialog, "warning foreground")
        self.guard()
        owned(self.p, dialog)
        require(owner(dialog, 4) == self.h and not enabled(self.h), "warning owner")
        require(label(check(a.dlg_item(dialog, 100))) == "Предупреждение" and
                label(check(a.dlg_item(dialog, 65535))) ==
                "Не удалось сохранить параметры записи. Проверьте recorder.ini и заново откройте окно записи.",
                "missing save warning")
        a.dismiss(self.p, dialog)


def exercise(root, scene, stamp, write):
    exe = root / "kirizen-recorder.exe"
    prefs = root / "recorder.ini"
    lock = root / "recorder.lock"
    settings = configure(root, "light", exports=True)
    files = set(root.iterdir())
    write(dict(kind="recorder", sha256=r.digest(exe)))

    def guard():
        require(last_input() == stamp and not scene.failed, "desktop activity")

    @contextmanager
    def session(case, after, *, russian=False, conflict=False):
        row = dict(kind=case, language="russian" if russian else "english", status="failed")
        try:
            guard()
            until(lambda: fg() == scene.hwnd, "lost fixture")
            configure(root, "dark" if russian else "light", exports=True)
            original = settings.read_bytes()
            require((root / "kirizen.portable").is_file() and not r.find(RECORDER, None),
                    "unsafe activation")
            with r.spawn(exe, [], {}) as (p, _):
                h = gate.wait_window(RECORDER, p)
                until(lambda: fg() == h, "foreground")
                ui = Console(p, h, guard)
                require(dpi(h) == 96 and label(ui.control(51)) ==
                        ("Формат" if russian else "Format"), "language or DPI")
                yield ui
                guard()
                owned(p, h)
                a.dismiss(p, h)
                if conflict:
                    ui.warning()
                require(p.wait(timeout=5) == 0 and not r.find(RECORDER, None), "exit")
            guard()
            require(settings.read_bytes() == original, "screenshot settings changed")
            require(set(root.iterdir()) == (files if after is None else files | {prefs, lock}),
                    "unexpected portable files")
            if after is not None:
                require(prefs.read_bytes() == after and lock.read_bytes() == b"",
                        "unexpected saved preferences")
            row.update(status="ok", audio_off=True, settings_unchanged=True, clean_exit=True)
        finally:
            write(row)

    with session("untouched_defaults", None) as ui:
        ui.inspect(0, (0, 2, 1, 0), (3, 3, 0, 1, 3, 4))

    with session("edit_both_formats", expected(1)) as ui:
        for n, value in zip((*range(12, 16), *COMMON_IDS), MP4 + COMMON, strict=True):
            ui.select(n, value)
        ui.inspect(0, MP4)
        ui.select(11, 1)
        ui.inspect(1, (1, 1, 0, 1))
        for n, value in enumerate(GIF, 12):
            ui.select(n, value)
        ui.inspect(1, GIF)

    with session("relaunch_gif_then_mp4", expected(0), russian=True) as ui:
        ui.inspect(1, GIF)
        ui.select(11, 0)
        ui.inspect(0, MP4)

    with session("relaunch_mp4", expected(0)) as ui:
        ui.inspect(0, MP4)

    for case, playback, mic, status in (
        ("stale_playback", "fixture-output", "",
         "Saved playback device unavailable. System audio is off."),
        ("stale_mic", "", "fixture-input",
         "Preferred microphone unavailable. Microphone is off."),
        ("stale_both", "fixture-output", "fixture-input",
         "Saved audio devices unavailable. Both inputs are off."),
    ):
        prefs.write_bytes(expected(0, playback, mic))
        with session(case, expected(0)) as ui:
            ui.inspect(0, MP4)
            require(label(ui.control(103)) == status, "missing device warning")

    damaged = expected(1).replace(b"stop=2", b"stop=1")
    prefs.write_bytes(damaged)
    with session("invalid_shortcuts_preserved", damaged) as ui:
        ui.inspect(0, (0, 2, 1, 0), (3, 3, 0, 1, 3, 4))
        require(label(ui.control(103)) ==
                "Cannot read recorder.ini. Using defaults without saving changes.",
                "missing read warning")
        ui.select(21, 0)
        ui.inspect(0, (0, 2, 1, 0), (3, 3, 0, 0, 3, 4))

    prefs.write_bytes(expected(0))
    with session("concurrent_edit_preserved", expected(1), russian=True, conflict=True) as ui:
        ui.inspect(0, MP4)
        ui.select(21, 0)
        ui.inspect(0, MP4, (0, 1, 1, 0, 1, 2))
        prefs.write_bytes(expected(1))


def run(write):
    a.ensure_idle()
    require(not any(r.find(k, None) for k in (EDITOR, RECORDER, REGION)), "existing window")
    cursor = wt.POINT()
    check(r.cursor(c.byref(cursor)))
    stamp = None
    try:
        with gate.install() as root:
            shutil.copyfile(a.BIN / "kirizen-recorder.exe", root / "kirizen-recorder.exe")
            with a.covered(37, {}) as scene:
                stamp = last_input()
                check(position(scene.hwnd, -2, 0, 0, 0, 0, 0x13))
                exercise(root, scene, stamp, write)
        require(not root.exists(), "portable directory survived cleanup")
    finally:
        if stamp is not None and last_input() == stamp:
            check(user.SetCursorPos(cursor.x, cursor.y))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("log", type=Path)
    with cli.parse_args().log.open("x", encoding="utf8", newline="\n") as log:
        def record(row):
            print(json.dumps(row, separators=(",", ":")), file=log, flush=True)

        try:
            run(record)
            record(dict(kind="end", status="ok", temporary_directory_removed=True))
        except Exception as exc:
            record(dict(kind="end", status="failed", error=type(exc).__name__))
            raise
