"""Lead-only functional check on an unattended synthetic dual-SDR desktop."""
import argparse
from contextlib import ExitStack, closing
import ctypes as c
import json
from pathlib import Path

import product
from modes45 import cursor, expect_view, gesture, keys
from product import a, check, require, r, until


def activate(stack, owner, job, scene, row, klass=a.WINDOW):
    require(owner.poll() is None and r.fg() == scene.hwnd, "lost fixture or listener")
    require(not r.find(klass, None), "existing worker window")
    require(not r.difference(r.read(*r.BOX), scene.pixels), "uncovered activation")
    row["trigger"] = keys(scene.hwnd, *r.HOT)
    window = until(lambda: r.find(klass, None), "worker absent", 15)
    worker = stack.enter_context(closing(r.Child(r.pid(window))))
    member = a.I()
    check(a.job_member(worker._handle, job, c.byref(member)))
    require(member.value and worker.pid != owner.pid, "foreign window")
    row.update(pid=worker.pid, created=r.creation(worker))
    until(lambda: r.fg() == window, "worker not foreground")
    if klass == a.WINDOW:
        expect_view(window, scene.pixels)
    return worker, window


def finished(row, worker):
    r.record_exit(row, worker)
    code = a.U()
    check(a.exit_code(worker._handle, c.byref(code)))
    row["code"] = code.value
    require(code.value == 0 and not r.find(a.WINDOW, None), "worker failed")


def trial(package, write, row):
    case = row["case"]
    action = "edit" if case == "enter" else "save"
    delay = 10 if case == "quit_delay" else 0
    (package / "settings.ini").write_text(
        f"version=1\nlanguage=english\ntheme=light\naccent=14796c\naction={action}\n"
        "modifiers=3\nkey=119\nresident=true\ntray=false\nhints=false\n"
        "notifications=false\nanimations=false\nsound=false\n"
        f"directory={package}\ndelay={delay}\n", encoding="utf-8")
    with a.resident(write, a.LISTENER) as (owner, job), ExitStack() as stack:
        row.update(listener_pid=owner.pid, listener_created=r.creation(owner))
        scene = stack.enter_context(a.covered(37, row))
        if delay:
            worker, countdown = activate(stack, owner, job, scene, row, "KirizenDelay")
            row["quit"] = keys(countdown, *a.QUIT)
            require(owner.wait(timeout=5) == 0, "delayed quit")
            finished(row, worker)
            require(not r.find("KirizenDelay", None) and not list(package.glob("*.png")),
                    "delayed capture survived")
            return

        worker, overlay = activate(stack, owner, job, scene, row)
        row["rect"] = [1750, 250, 2116, 461]
        gesture(overlay, [(-170, 250), (195, 460)])
        expect_view(overlay, scene.pixels, row["rect"])
        # Fail closed even if an Enter regression routes to Copy. No reading,
        # clearing or publishing clipboard data in the test process.
        check(a.api(a.user, "OpenClipboard", a.I, a.P)(None))
        try:
            row["edit"] = keys(overlay, 13) if case == "enter" else keys(overlay, 17, 69)
            editor = product.wait_window("KirizenEditor", worker)
            until(lambda: a.dlg_item(editor, 129) and product.text(editor).startswith("*"),
                  "unsaved editor not ready")
        finally:
            check(a.api(a.user, "CloseClipboard", a.I)())
        require(not r.find(a.WINDOW, None) and not list(package.glob("*.png")),
                "premature publication")
        row["opened"] = r.qpc()
        row["editor"] = r.snapshot(worker)
        # The topmost synthetic fixture covers the editor before activation.
        # Change the source behind it to distinguish real crop ownership.
        scene.change(82)
        r.focus(scene)
        if case == "shortcut":
            follow = row["follow"] = {}
            second, new_overlay = activate(stack, owner, job, scene, follow)
            require(second.pid != worker.pid and worker.poll() is None, "lost document")
            follow["escape"] = keys(new_overlay, 27)
            finished(follow, second)
            r.focus(scene)
        row["quit"] = keys(scene.hwnd, *a.QUIT)
        require(owner.wait(timeout=5) == 0, "listener did not quit")
        require(worker.poll() is None and product.text(editor).startswith("*"),
                "listener discarded editor")
        row["save"] = r.qpc()
        a.command(worker, editor, 129)
        until(lambda: list(package.glob("*.png")) and not product.text(editor).startswith("*"),
              "editor save", 10)
        row["published"] = r.qpc()
        a.dismiss(worker, editor)
        finished(row, worker)
        files = list(package.glob("*.png"))
        require(len(files) == 1, "save count")
        files[0].rename(package / "切り取り-снимок.png")
        a.verify_png(row, package)


def run(write):
    with product.install() as package, ExitStack() as guard:
        displays = r.monitor_details()
        require([(v["x"], v["y"], v["w"], v["h"], v["dpi"], v["color"])
                 for v in displays] == [(0, 0, 1920, 1080, 96, "SDR"),
                                        (-1920, 0, 1920, 1080, 96, "SDR")], "display geometry")
        require(not r.find("KirizenEditor", None) and not r.find("KirizenDelay", None),
                "existing editor or countdown")
        a.ensure_idle()
        guard.callback(a.user.SetCursorPos, *cursor())
        write(dict(kind="host", freq=r.FREQ, displays=displays, functional_only=True,
                   hashes={p.name: r.digest(p) for p in (a.APP, a.LISTENER)}))
        for case in ("shortcut", "enter", "quit_delay"):
            row = dict(kind="workflow", case=case, status="error")
            try:
                trial(package, write, row)
                require(not any(r.find(name, None) for name in
                                ("KirizenEditor", "KirizenDelay", "KirizenListener", a.WINDOW)),
                        "surviving windows")
                row["status"] = "ok"
            except Exception as exc:
                row["reason"] = type(exc).__name__
                raise
            finally:
                write(row)
                print(case, row["status"], flush=True)
        write(dict(kind="end", at=r.qpc()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    with args.log.open("x", encoding="utf-8", newline="\n") as out:
        run(lambda row: print(json.dumps(row, separators=(",", ":")), file=out, flush=True))
