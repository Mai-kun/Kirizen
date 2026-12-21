"""Lead-only listener reload checks on the unattended 96 DPI dual-SDR fixture.

Use the prebuilt release, free Ctrl+Alt+F7/F8/F9 and a fresh JSONL path.
Post WM_HOTKEY to our listener thread only. No desktop key injection or output.
"""
import argparse
import ctypes as c
from ctypes import wintypes as wt
import json
import os
from pathlib import Path
import subprocess

import app as a
from app import I, P, U, api, check, fg, pid, r, require, until, user
from portable8 import EDITOR, RECORDER, REGION, last_input, shortcuts
import product
from tray81 import allow_foreground, exit_status, pinned


F7, F8, PRINT = 118, 119, 44
RELOAD, STOP = 0x8014, 0x8015
keys = c.WinDLL("user32", use_last_error=True)
register = api(keys, "RegisterHotKey", I, P, I, U, U)
unregister = api(keys, "UnregisterHotKey", I, P, I)


def available(key, denied=None):
    c.set_last_error(0)
    if register(None, 713, 0x4000 | (0 if key == PRINT else 3), key):
        check(unregister(None, 713))
        return True
    error=c.get_last_error()
    if denied is not None:
        denied(dict(kind="probe_refused", key=key, winerror=error))
        return False
    require(error == 1409, f"unexpected hotkey registration error {error}")
    return False


def profile(path, key, snapshot):
    data = ("version=1\nlanguage=english\ntheme=light\naccent=14796c\naction=save\n"
            f"modifiers=3\nkey={key}\nresident=true\ntray=false\nhints=true\n"
            "notifications=false\nanimations=false\nsound=false\ndirectory=\nhistory=false\n")
    if snapshot is not None:  # Start with a legacy v1 profile.
        data += f"print_screen={str(snapshot).lower()}\n"
    path.write_bytes(data.encode())
    return data.encode()


def exercise(listener, job, path, scene, displays, guard, write):
    endpoint = until(lambda: r.find(product.LISTENER, None), "listener endpoint")

    def target():
        guard()
        owner = U()
        thread = check(r.owner(endpoint, c.byref(owner)))
        require(listener.poll() is None and owner.value == listener.pid
                and not product.visible(endpoint), "lost listener")
        return thread

    def request(command):
        target()
        reply = c.c_size_t()
        check(a.send_timeout(endpoint, command, 0, 0, 0x23, 3000, c.byref(reply)))
        return reply.value

    def reload(key, snapshot):
        expected = profile(path, key, snapshot)
        reply = request(RELOAD)
        require(path.read_bytes() == expected, "listener changed preferences")
        write(dict(kind="reload", key=key, print_screen=snapshot, reply=reply))
        return reply

    def capture(identifier, key):
        until(lambda: fg() == scene.hwnd, "lost fixture")
        require(r.monitor_details() == displays, "display changed")
        until(lambda: not r.difference(r.read(*r.BOX), scene.pixels), "uncovered fixture")
        require(fg() == scene.hwnd and not r.find(a.WINDOW, None), "unsafe activation")
        check(allow_foreground(listener.pid))
        r.post(target(), 0x0312, identifier, (key << 16) | (0 if key == PRINT else 3))
        with pinned(a.WINDOW, a.APP, listener, job) as (worker, overlay):
            until(lambda: fg() == overlay, "overlay foreground")
            guard()
            a.verify_scene(scene)
            guard()
            require(worker.poll() is None and pid(overlay) == worker.pid, "lost overlay")
            check(r.send(overlay, 0x10, 0, 0))  # WM_CLOSE, no selection
            require(exit_status(worker, overlay) == 0, "cancel failed")
            write(dict(kind="posted_hotkey", key=key, overlay_rgb_except_hints=True,
                       worker=worker.pid, cancelled=True))

    target()
    shortcuts(False)
    # Keep the original route live if the proposed ordinary chord is occupied.
    check(product.bind_capture(F7))
    try:
        require(reload(F7, True) == 2, "expected ordinary shortcut conflict")
    finally:
        product.release()
    shortcuts(False)
    require(available(F7), "candidate leaked after conflict")
    require(reload(F8, False) == 1, "restore after conflict")
    capture(1, F8)

    # The OS can reserve Print Screen. Exercise rollback of the already acquired
    # replacement in that case, or both routes if registration succeeded.
    result = reload(F7, True)
    require(result in (1, 2), "unexpected Print Screen response")
    if result == 2:
        shortcuts(False)
        require(available(F7), "candidate leaked on Print Screen denial")
        require(reload(F8, False) == 1, "restore after denial")
        capture(1, F8)
        require(reload(F7, False) == 1, "ordinary replacement after denial")
    else:
        require(not available(PRINT,write), "Print Screen not held")
        capture(4, PRINT)
    require(available(F8) and not available(F7), "ordinary replacement")
    capture(2, F7)
    require(reload(F8, False) == 1, "restore default binding")
    shortcuts(False)
    require(available(F7), "replacement not released")
    if result == 1:
        require(available(PRINT), "Print Screen not released")
    capture(1, F8)
    require(request(STOP) == 1 and listener.wait(timeout=5) == 0, "listener stop")
    require(not r.find(product.LISTENER, None), "surviving endpoint")
    shortcuts(True)
    write(dict(kind="stop", print_screen="released" if result == 1 else "denied",
               ordinary_released=True))


def run(write):
    a.ensure_idle()
    for klass in (product.LISTENER, product.SETTINGS, EDITOR, RECORDER, REGION, "KirizenDelay"):
        require(not r.find(klass, None), "existing application")
    shortcuts(True)
    write(dict(kind="print_probe", available=available(PRINT,write)))
    require(available(F7), "Ctrl+Alt+F7 busy")
    displays = r.monitor_details()
    require([(d["x"], d["y"], d["w"], d["h"], d["dpi"], d["rotation"], d["color"])
             for d in displays] == [(0, 0, 1920, 1080, 96, 0, "SDR"),
                                    (-1920, 0, 1920, 1080, 96, 0, "SDR")], "display configuration")
    cursor = wt.POINT()
    check(r.cursor(c.byref(cursor)))
    stamp = None
    try:
        with product.install() as root, a.covered(37, {}) as scene:
            stamp = last_input()

            def guard():
                require(last_input() == stamp and not scene.failed, "desktop activity")

            path = root / "settings.ini"
            profile(path, F8, None)
            local = root / "local"
            local.mkdir()
            files = set(root.iterdir())
            write(dict(kind="host", hashes={p.name: r.digest(p) for p in (a.APP, a.LISTENER)}))
            guard()
            require(fg() == scene.hwnd and not r.find(product.LISTENER, None), "busy")
            listener = subprocess.Popen([a.LISTENER], cwd=root,
                                        env=dict(os.environ, LOCALAPPDATA=str(local)))
            try:
                job = r.guard_listener(listener)
                try:
                    exercise(listener, job, path, scene, displays, guard, write)
                finally:
                    check(r.dispose(job))
            finally:
                if listener.poll() is None:
                    listener.kill()
                listener.wait(timeout=5)
            guard()
            require(set(root.iterdir()) == files and not any(local.iterdir()), "unexpected output")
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

        run(record)
        record(dict(kind="end", status="ok", temporary_directory_removed=True))
