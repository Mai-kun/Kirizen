"""Lead-only native tray checks on the idle dual-SDR fixture with free F8/F9 chords.

Use the prebuilt release and a new JSONL path. After focusing the synthetic
cover, post messages only to pinned fixture windows. Never confirm a capture.
"""
import argparse
from contextlib import closing, contextmanager
import ctypes as c
from ctypes import wintypes as wt
import json
from pathlib import Path
import subprocess

import app as a
from app import I, P, U, api, check, fg, pid, r, require, until, user
from portable8 import last_input, shortcuts
import product


POPUP = "#32768"
TRAY = 0x801E
KEY_SELECT, SELECT = 0x10401, 0x10400  # Notification icon v4, icon 1
allow_foreground = api(user, "AllowSetForegroundWindow", I, U)
image_name = api(r.kernel, "QueryFullProcessImageNameW", I, P, U, P, P)
menu_string = api(user, "GetMenuStringW", I, P, U, P, I, U)


@contextmanager
def pinned(klass, exe, listener, job):
    hwnd = until(lambda: r.find(klass, None), "missing " + klass)
    with closing(r.Child(pid(hwnd))) as child:
        member = I()
        check(a.job_member(child._handle, job, c.byref(member)))
        require(member.value and child.pid != listener.pid, "foreign or in-process window")
        name = c.create_unicode_buffer(32768)
        length = U(len(name))
        check(image_name(child._handle, 0, name, c.byref(length)))
        require(Path(name.value).samefile(exe), "unexpected image")
        until(lambda: product.visible(hwnd), "hidden " + klass)
        require(child.poll() is None and pid(hwnd) == child.pid, "lost child")
        yield child, hwnd


def exit_status(child, hwnd):
    until(lambda: r.wait(child._handle, 0) == 0, "surviving child", 5)
    require(pid(hwnd) != child.pid, "surviving window")
    code = U()
    check(a.exit_code(child._handle, c.byref(code)))
    return code.value


def inspect_exit(hwnd, language):
    # MN_GETHMENU returns the handle of the native popup. Read by command ID.
    handle = P()
    check(a.send_timeout(hwnd, 0x1E1, 0, 0, 0x22, 2000, c.byref(handle)))
    label = c.create_unicode_buffer(128)
    check(menu_string(check(handle.value), 3, label, len(label), 0))
    expected = "E&xit" if language == "english" else "Вы&ход"
    require(label.value == expected + "\tCtrl+Alt+F9", "wrong exit label")
    return expected.split("&")[1][0]


def exercise(listener, job, scene, guard, row):
    endpoint = until(lambda: r.find(product.LISTENER, None), "listener endpoint")
    shortcuts(False)

    def post(proc, hwnd, message, wp=0, lp=0):
        guard()
        require(proc.poll() is None and pid(hwnd) == proc.pid, "lost target")
        check(r.send(hwnd, message, wp, lp))

    require(fg() == scene.hwnd and not r.find(POPUP, None), "unsafe activation")
    check(allow_foreground(listener.pid))
    post(listener, endpoint, TRAY, 300 * 65537, KEY_SELECT)
    case = row["kind"]
    with pinned(POPUP, a.LISTENER, listener, job) as (popup, menu):
        row.update(presenter=popup.pid, presenter_created=r.creation(popup))
        mnemonic = inspect_exit(menu, row["language"])
        row["localized_exit"] = True
        guard()
        require(fg() == scene.hwnd or pid(fg()) == popup.pid, "foreign foreground")
        require(popup.poll() is None and pid(menu) == popup.pid and product.visible(menu),
                "popup disappeared")
        if case == "escape":
            post(popup, menu, 0x100, 27)
        elif case == "exit":
            # Deliver the unique translated accelerator to the native menu
            # loop without changing the keyboard layout or pressing Enter
            # on a possibly different item. Check the action via both exits.
            row["activation"] = "WM_CHAR"
            until(lambda: pid(fg()) == popup.pid, "missing menu foreground")
            post(popup, menu, 0x102, ord(mnemonic), 1)
        elif case == "capture":
            post(listener, endpoint, TRAY, 0, SELECT)
        elif case == "stop":
            post(listener, endpoint, 0x8015)  # Settings stop request
        elif case == "parent_loss":
            listener.kill()  # Only this disposable Popen, with the popup still open.
        row["presenter_exit"] = exit_status(popup, menu)

    if case == "capture":
        with pinned(a.WINDOW, a.APP, listener, job) as (worker, overlay):
            until(lambda: fg() == overlay, "capture foreground")
            guard()
            a.verify_scene(scene)
            row.update(overlay_rgb_except_hints=True, worker=worker.pid)
            post(worker, overlay, 0x10)  # WM_CLOSE, no output
            row["worker_exit"] = exit_status(worker, overlay)
            require(row["worker_exit"] == 0, "cancel failed")
    if case in ("escape", "capture"):
        if case == "escape":
            require(row["presenter_exit"] == 0, "Escape did not dismiss")
        shortcuts(False)
        post(listener, endpoint, 0x10)
    if case == "exit":
        require(row["presenter_exit"] == 83, "wrong menu command")
    until(lambda: listener.poll() is not None, "surviving listener", 5)
    row["listener_exit"] = listener.returncode
    require(row["listener_exit"] == (1 if case == "parent_loss" else 0), "listener exit")
    require(pid(endpoint) != listener.pid, "surviving endpoint")
    shortcuts(True)
    guard()
    row["shortcuts_released"] = True


def run(write):
    a.ensure_idle()
    displays = r.monitor_details()
    require([(d["x"], d["y"], d["w"], d["h"], d["dpi"], d["rotation"], d["color"])
             for d in displays] == [(0, 0, 1920, 1080, 96, 0, "SDR"),
                                    (-1920, 0, 1920, 1080, 96, 0, "SDR")], "display configuration")
    shortcuts(True)
    cursor = wt.POINT()
    check(r.cursor(c.byref(cursor)))
    stamp = None

    def unattended():
        point = wt.POINT()
        check(r.cursor(c.byref(point)))
        # r.fixture places the pointer here before yielding the cover.
        return last_input() == stamp and (point.x, point.y) == (700, 500)

    try:
        with product.install() as root, a.covered(37, {}) as scene:
            stamp = last_input()
            write(dict(kind="host", displays=displays, injected="notification callback",
                       hashes={p.name: r.digest(p) for p in (a.APP, a.LISTENER)}))

            def guard():
                require(unattended() and not scene.failed, "desktop activity")

            for case, language in (("escape", "english"), ("exit", "russian"),
                                   ("capture", "english"), ("stop", "russian"),
                                   ("parent_loss", "english")):
                row = dict(kind=case, language=language, status="failed")
                try:
                    guard()
                    until(lambda: fg() == scene.hwnd, "lost fixture")
                    require(r.monitor_details() == displays, "display changed")
                    until(lambda: not r.difference(r.read(*r.BOX), scene.pixels), "uncovered fixture")
                    settings = root / "settings.ini"
                    settings.write_text(
                        f"version=1\nlanguage={language}\ntheme=light\naccent=14796c\naction=save\n"
                        "modifiers=3\nkey=119\nresident=true\ntray=true\nhints=true\nhistory=false\n"
                        "notifications=false\nanimations=false\nsound=false\ndirectory=\n", encoding="utf8")
                    files = set(root.iterdir())
                    original = settings.read_bytes()
                    guard()
                    require(not r.find(product.LISTENER, None), "existing listener")
                    listener = subprocess.Popen([a.LISTENER])
                    try:
                        row.update(listener=listener.pid, created=r.creation(listener))
                        job = r.guard_listener(listener)
                        try:
                            # Keep the outer safety job open until the popup and listener
                            # have independently exited, even for abrupt parent loss.
                            exercise(listener, job, scene, guard, row)
                        finally:
                            check(r.dispose(job))
                    finally:
                        if listener.poll() is None:
                            listener.kill()
                        listener.wait(timeout=5)
                    require(set(root.iterdir()) == files and settings.read_bytes() == original,
                            "portable directory changed")
                    row["status"] = "ok"
                finally:
                    write(row)
    finally:
        if stamp is not None and unattended():
            check(user.SetCursorPos(cursor.x, cursor.y))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("log", type=Path)
    with cli.parse_args().log.open("x", encoding="utf8", newline="\n") as log:
        def record(row):
            print(json.dumps(row, separators=(",", ":")), file=log, flush=True)

        run(record)
        record(dict(kind="end", status="ok"))
