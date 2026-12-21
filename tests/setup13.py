"""Lead-only first-run checks on the unattended 96 DPI dual-SDR fixture.

Use the prebuilt Windows release. Only the owned Settings client is printed.
No capture, clipboard API, update request, listener or startup action.
"""
import argparse
from contextlib import contextmanager
import ctypes as c
from ctypes import wintypes as wt
import json
import os
from pathlib import Path
from unittest.mock import patch

from editor45 import I, P, a, api, check, enabled, gate, pid, r, require, until, user, verify
from visual6 import owned, png, render, window_rect
from visual7 import application, focused


OK, GENERAL, PRIVACY, ABOUT, FILES = 1, 100, 104, 105, 106
LANGUAGE, RESIDENT, TRAY, STARTUP = 110, 111, 112, 113
ACTION, MODIFIER, KEY, THEME, MOTION, SOUND = 120, 130, 131, 140, 142, 143
STATUS, HISTORY, SETUP, SKIP, BACK, TOUR, RESTORE = 150, 162, 170, 172, 173, 174, 175
CLIP_HISTORY, CLIP_CLOUD, UPDATES = 176, 177, 178
WELCOME_STEP, PRIVACY_STEP = 200, 205
control_id = api(user, "GetDlgCtrlID", I, P)


def saved(path, **expected):
    pairs = [line.split("=", 1) for line in path.read_text(encoding="utf-8").splitlines()]
    values = dict(pairs)
    require(len(values) == len(pairs), "duplicate setting")
    defaults = dict(version="1", onboarded="true", resident="false", tray="false",
                    updates="0", print_screen="false", history="false", clipboard_history="false",
                    clipboard_cloud="false", modifiers="3", key="119", directory="")
    for key, value in (defaults | expected).items():
        require(values.get(key) == value, f"saved {key}")


class Settings:
    def __init__(self, process, window, row, folder):
        self.p, self.h, self.row, self.folder = process, window, row, folder

    def visible(self, item):
        owned(self.p, self.h)
        child = a.dlg_item(self.h, item)
        if child and gate.visible(child):
            require(pid(child) == self.p.pid, "foreign control")
            return child

    def control(self, item):
        return until(lambda: self.visible(item), f"visible control {item}")

    def focus(self, item):
        def ready():
            child = self.visible(item)
            return child and focused(self.p, self.h, child)
        until(ready, f"focus {item}")

    def press(self, *keys):
        owned(self.p, self.h)
        r.chord(*keys)

    def click(self, item):
        require(item in (OK, PRIVACY, ABOUT, FILES, SETUP, SKIP, BACK, TOUR, RESTORE,
                         CLIP_HISTORY, CLIP_CLOUD, MOTION, PRIVACY_STEP),
                "unexpected button")
        require(enabled(self.control(item)), "disabled button")
        changed = item in (CLIP_HISTORY, CLIP_CLOUD, MOTION)
        before = self.checked(item) if changed else None
        a.command(self.p, self.h, item)
        if changed:
            until(lambda: self.checked(item) != before, f'toggle {item}')

    def checked(self, item):
        value = gate.msg(self.control(item), 0xF0, 0, None)  # BM_GETCHECK
        require(value in (0, 1), "indeterminate checkbox")
        return bool(value)

    def selected(self, item):
        return gate.msg(self.control(item), 0x147, 0, None)  # CB_GETCURSEL

    def select(self, item, index):
        require(item in (THEME, ACTION, KEY, UPDATES), "unexpected selection")
        child = self.control(item)
        require(gate.msg(child, 0x14E, index, 0) == index, "CB_SETCURSEL")
        check(r.send(self.h, 0x111, (1 << 16) | item, child))  # CBN_SELCHANGE
        require(self.selected(item) == index, "selection lost")

    def modes_off(self):
        require(all(not self.checked(i) for i in (RESIDENT, TRAY, STARTUP)), "launch options")
        require(not r.find(gate.LISTENER, None), "listener active")

    def language(self, ru):
        self.focus(LANGUAGE)
        original = self.control(LANGUAGE)
        require(self.selected(LANGUAGE) == 0, "language default")
        self.press(0x23 if ru else 0x28)  # End or Down
        # A System default can already have the requested translation. Wait for
        # the new controls before activating any button on the rebuilt page.
        until(lambda: self.control(LANGUAGE) != original, "language rebuild")
        self.focus(LANGUAGE)
        require(self.selected(LANGUAGE) == (2 if ru else 1), "language selection")
        require(gate.text(self.control(OK)) == ("Далее" if ru else "Continue"), "translation")

    def general(self):
        self.control(SETUP)
        require(not self.visible(WELCOME_STEP), "unexpected wizard")
        self.modes_off()

    def privacy(self, history=False, cloud=False):
        require((self.checked(CLIP_HISTORY), self.checked(CLIP_CLOUD)) == (history, cloud),
                "clipboard preferences coupled or lost")

    def manual(self):
        require(self.selected(UPDATES) == 0, "automatic updates enabled")

    def screenshot(self, name):
        rgb = render(self.p, self.h)
        path = self.folder / f"{name}.png"
        png(path, rgb)
        verify(path, rgb[:, :, ::-1])  # GDI+ decodes every BGR pixel independently.
        self.row["images"][path.name] = dict(size=rgb.shape[:2][::-1], sha256=r.digest(path))

    def review(self, ru):
        until(lambda: gate.text(self.control(OK)) == ("Готово" if ru else "Finish"), "finish label")
        self.focus(OK)
        # Summary values use anonymous static labels in top-to-bottom reading order.
        values = []
        child = None
        while (child := a.lookup(self.h, child, "Static", None)):
            require(pid(child) == self.p.pid, "foreign summary")
            if gate.visible(child) and control_id(child) == 0:
                rect = wt.RECT()
                check(window_rect(child, c.byref(rect)))
                values.append((rect.top, gate.text(child)))
        on, off = ("Вкл.", "Выкл.") if ru else ("On", "Off")
        expected = ["Русский" if ru else "English", ("Тёмная" if ru else "Light") + "   #14796C",
                    off, off, off, off, off, "Ctrl+Alt+F8", off, "Правка" if ru else "Edit",
                    off, off if ru else on, on if ru else off,
                    "Только вручную" if ru else "Manual checks only"]
        require([value for _, value in sorted(values)] == expected, "incorrect review")


@contextmanager
def session(root, folder, log, case):
    row = dict(case=case, status="failed", images={})
    try:
        require((root / "kirizen.portable").is_file(), "portable marker")
        require(not r.find(gate.SETTINGS, None) and not r.find(gate.LISTENER, None), "busy")
        # Make even a regression in portable path selection use disposable storage.
        fallback = root / "local"
        fallback.mkdir(exist_ok=True)
        with patch.dict(os.environ, LOCALAPPDATA=str(fallback)):
            with application(row, root / "kirizen-settings.exe", [], gate.SETTINGS) as (p, h):
                yield Settings(p, h, row, folder)
        require(not any(fallback.iterdir()), "unexpected non-portable write")
        require(not (root / "Kirizen-History-v1").exists(), "unexpected history storage")
        require(not r.find(gate.LISTENER, None) and not r.find(gate.SETTINGS, None), "still active")
        row["status"] = "ok"
    finally:
        print(json.dumps(row, separators=(",", ":")), file=log, flush=True)


def cancel_and_skip(root, folder, log):
    path = root / "settings.ini"
    with session(root, folder, log, "escape") as ui:
        ui.focus(LANGUAGE)
        ui.press(17, 9)  # Ctrl+Tab
        ui.focus(THEME)
        ui.select(THEME, 2)
        ui.press(27)
        require(ui.p.wait(timeout=5) == 0 and not path.exists(), "Escape committed draft")
    with session(root, folder, log, "skip") as ui:
        ui.language(True)
        ui.click(PRIVACY_STEP)
        ui.focus(CLIP_HISTORY)
        ui.privacy()
        ui.manual()
        ui.click(CLIP_CLOUD)
        ui.privacy(cloud=True)
        ui.click(SKIP)
        ui.general()
        saved(path, language="system", theme="system", action="copy")
        ui.press(27)


def finish(root, folder, log, ru):
    path = root / "settings.ini"
    before = None if ru else path.read_bytes()
    lang = "ru" if ru else "en"
    with session(root, folder, log, "first-finish" if ru else "reopen-finish") as ui:
        if not ru:
            ui.general()
            ui.click(SETUP)
        ui.language(ru)
        ui.click(TOUR)
        until(lambda: gate.text(ui.control(TOUR)) == ("Скрыть обзор" if ru else "Hide quick tour"),
              "tour not shown")
        ui.focus(TOUR)
        ui.screenshot(f"welcome-{lang}")
        ui.press(17, 9)
        ui.focus(THEME)
        require(ui.selected(THEME) == 0 and ui.checked(MOTION) and not ui.checked(SOUND),
                "appearance defaults")
        ui.select(THEME, 2 if ru else 1)
        ui.click(MOTION)
        ui.screenshot(f"appearance-{lang}")
        ui.click(OK)
        ui.focus(RESIDENT)
        ui.modes_off()
        ui.screenshot(f"launch-{lang}")
        ui.click(OK)
        ui.focus(MODIFIER)
        ui.select(KEY, 6)
        ui.click(RESTORE)
        until(lambda: ui.selected(KEY) == 7, "shortcut reset")
        require(ui.selected(MODIFIER) == 0, "default modifiers")
        ui.screenshot(f"hotkeys-{lang}")
        ui.click(OK)
        ui.focus(ACTION)
        require(ui.selected(ACTION) == 0 and not ui.checked(HISTORY), "capture defaults")
        ui.select(ACTION, 4)
        ui.screenshot(f"capture-{lang}")
        ui.click(OK)
        ui.focus(CLIP_HISTORY)
        ui.manual()
        ui.privacy()
        ui.click(CLIP_CLOUD if ru else CLIP_HISTORY)
        ui.privacy(not ru, ru)
        ui.screenshot(f"privacy-{lang}")
        ui.click(OK)
        ui.review(ru)
        ui.click(BACK)
        ui.focus(CLIP_HISTORY)
        ui.privacy(not ru, ru)
        ui.manual()
        ui.click(OK)
        ui.review(ru)
        ui.screenshot(f"review-{lang}")
        require((path.read_bytes() if path.exists() else None) == before, "premature save")
        require(not r.find(gate.LISTENER, None), "listener before Finish")
        ui.press(32)  # Space on Finish
        ui.general()
        until(lambda: b"onboarded=true" in path.read_bytes(), "save")
        saved(path, language="russian" if ru else "english", theme="dark" if ru else "light",
              action="edit", animations="false", sound="false",
              clipboard_history="false" if ru else "true", clipboard_cloud="true" if ru else "false")
        ui.press(27)
    with session(root, folder, log, f"restart-{lang}") as ui:
        ui.general()
        require(gate.text(ui.control(GENERAL)) == ("Общие" if ru else "General"), "restart language")
        ui.click(PRIVACY)
        ui.privacy(not ru, ru)
        ui.click(ABOUT)
        ui.manual()
        ui.click(FILES)
        require(not ui.checked(HISTORY), "image history enabled by clipboard policy")
        ui.press(27)


def migrate(root, folder, log, version):
    path = root / "settings.ini"
    old = f"version={version}\nlanguage=english\ntheme=light\naccent=345678\n"
    if version:
        old += ("action=ask\nmodifiers=3\nkey=119\nresident=false\ntray=false\nhints=true\n"
                "notifications=false\nanimations=false\nsound=false\ndirectory=\nhistory=true\n")
    path.write_bytes(old.encode())
    with session(root, folder, log, f"migrate-v{version}") as ui:
        ui.general()
        ui.click(PRIVACY)
        ui.privacy()
        ui.click(ABOUT)
        ui.manual()
        ui.click(FILES)
        require(ui.checked(HISTORY) == bool(version), "legacy history")
        require(path.read_bytes() == old.encode(), "premature migration")
        ui.click(OK)
        until(lambda: b"onboarded=true" in path.read_bytes(), "migration")
        saved(path, language="english", theme="light", accent="345678",
              action="ask" if version else "copy", history="true" if version else "false")
        ui.press(27)


def update_consent(root, folder, log):
    path = root / "settings.ini"
    path.write_bytes(b"version=0\nlanguage=english\ntheme=light\naccent=14796c\n")
    with session(root, folder, log, "update-consent") as ui:
        ui.general()
        ui.click(ABOUT)
        ui.manual()
        ui.select(UPDATES, 2)
        ui.screenshot("updates-en")
        original = path.read_bytes()
        for choice in (7, 6):  # Decline, then explicitly enable in this disposable profile.
            prior = ui.control(UPDATES)
            ui.click(OK)
            dialog = a.dialog(ui.p, "Kirizen")
            a.command(ui.p, dialog, choice)
            until(lambda: enabled(ui.h) and a.fg() == ui.h, "consent prompt closed")
            if choice == 7:
                require(path.read_bytes() == original, "decline changed preferences")
            else:
                until(lambda: ui.control(UPDATES) != prior, "rebuild")
                until(lambda: b"updates=2" in path.read_bytes(), "policy not persisted")
        # No relaunch with auto-check enabled or contact with GitHub.
        for policy in (1, 0):
            ui.click(ABOUT)
            ui.select(UPDATES, policy)
            prior = ui.control(UPDATES)
            ui.click(OK)
            until(lambda: ui.control(UPDATES) != prior, "policy rebuild")
            until(lambda: f"updates={policy}".encode() in path.read_bytes(), "policy change")
        ui.press(27)


def run(folder, consent):
    a.ensure_idle()
    cursor = wt.POINT()
    check(r.cursor(c.byref(cursor)))
    folder.mkdir()
    try:
        with (folder / "setup.jsonl").open("x", encoding="utf-8") as log:
            with gate.install() as root:
                cancel_and_skip(root, folder, log)
                finish(root, folder, log, False)
            with gate.install() as root:
                finish(root, folder, log, True)
            if consent:
                with gate.install() as root:
                    update_consent(root, folder, log)
            for version in (0, 1):
                with gate.install() as root:
                    migrate(root, folder, log, version)
    finally:
        user.SetCursorPos(cursor.x, cursor.y)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--consent", action="store_true")
    args = parser.parse_args()
    run(args.folder.resolve(), args.consent)
