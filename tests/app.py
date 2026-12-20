"""Phase 3.1 x64 desktop integration. Run only on an unattended synthetic test desktop."""
import argparse
import ctypes as c
from ctypes import wintypes as wt
from contextlib import contextmanager, ExitStack, closing
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "experiments/region"))
import run as r
from run import (FREQ, P, I, U, api, check, chord, fg, find, pid, qpc, require, send,
                 snapshot, system_times, user)
import check_outputs as png
from counters import collect

BIN = ROOT / "target/release"
APP, LISTENER = BIN / "kirizen.exe", BIN / "kirizen-listener.exe"
CONTROL = r.BIN / "region.exe"
WINDOW = "KirizenOverlay"
QUIT = (0x11, 0x12, 0x78)
dlg_item = api(user, "GetDlgItem", P, P, I)
lookup = api(user, "FindWindowExW", P, P, P, c.c_wchar_p, c.c_wchar_p)
send_timeout = api(user, "SendMessageTimeoutW", c.c_ssize_t, P, U, P, P, U, U, P)
job_member = api(r.kernel, "IsProcessInJob", I, P, P, P)
exit_code = api(r.kernel, "GetExitCodeProcess", I, P, P)
wait_input = api(user, "WaitForInputIdle", U, P, U)


def context():
    result = dict(disk_queue=collect(r"\PhysicalDisk(*)\Current Disk Queue Length", "_Total"))
    try:
        gpu = subprocess.check_output(["nvidia-smi", "--query-gpu=utilization.gpu,memory.used",
                                       "--format=csv,noheader,nounits"], timeout=8)
        result["gpu_percent_mib"] = [int(n) for n in gpu.splitlines()[0].split(b",")]
    except (OSError, ValueError, subprocess.SubprocessError):
        result["gpu_percent_mib"] = None
    return result


def preflight():
    # Bounded deferral when another project's compilation overlaps setup.
    # Never query or manipulate BuildMgr's queue.
    for attempt in range(5):
        try:
            return png.preflight()
        except ValueError as exc:
            if str(exc) != "competing compiler" or attempt == 4:
                raise
            print("Compiler detected, deferring desktop work", flush=True)
            time.sleep(15)


def until(get, reason, seconds=6):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        r.pump()
        value = get()
        if value:
            return value
        time.sleep(.002)
    raise TimeoutError(reason)


def ensure_idle():
    state = (U*2)(8, 0)
    def ready():
        check(user.GetLastInputInfo(state))
        return ((r.kernel.GetTickCount()-state[1]) & 0xffffffff) > 4000
    until(ready, "desktop input active", 15)
    r.unheld(*r.modifiers, 1, 2, 4)
    require(not find(WINDOW, None) and not find("KirizenRegion", None), "existing overlay")


def dialog(p, title):
    def get():
        h = None
        while (h := lookup(None, h, "#32770", title)):
            if pid(h) == p.pid and p.poll() is None and api(user, "IsWindowVisible", I, P)(h):
                return h
        return None
    try:
        return until(get, "worker dialog " + title, 15)
    except TimeoutError:
        print("worker exit", p.poll(), flush=True)
        h = None
        while (h := lookup(None, h, "#32770", None)):
            if pid(h) == p.pid:
                print("owned dialog", api(user,"IsWindowVisible",I,P)(h),
                      [n for n in range(1,10) if dlg_item(h,n)], flush=True)
        raise


def command(p, h, button):
    require(p.poll() is None and pid(h) == p.pid, "foreign dialog")
    control = until(lambda:dlg_item(h,button), "dialog button", 2)
    check(send(control, 0xf5, 0, 0))  # BM_CLICK


def dismiss(p, warning):
    require(p.poll() is None and pid(warning) == p.pid, "foreign warning")
    check(send(warning, 0x10, 0, 0))  # WM_CLOSE, independent of MB_OK button ID


def destination(p, path, title="Kirizen — PNG"):
    # Only the named Save dialog in our pinned worker. No simulated typing
    # or clipboard use. Verify the filename edit's contents before IDOK.
    h = dialog(p, title)
    if path is None:
        command(p, h, 2)
        return
    def filename():
        # Explorer-style dialogs may nest the edit below a ComboBoxEx.
        found = []
        @c.WINFUNCTYPE(I, P, P)
        def visit(child, _):
            name = c.create_unicode_buffer(64)
            api(user, "GetClassNameW", I, P, P, I)(child, name, 64)
            if name.value == "Edit" and api(user, "IsWindowVisible", I, P)(child):
                found.append(child)
            return 1
        api(user, "EnumChildWindows", I, P, P, P)(h, visit, None)
        return found[0] if len(found) == 1 else None
    edit = until(filename, "file name edit")
    require(pid(edit) == p.pid and p.poll() is None, "foreign edit")
    name = c.create_unicode_buffer(str(path))
    result = P()
    check(send_timeout(edit, 12, 0, name, 2, 2000, c.byref(result)))
    check(result.value)
    echoed = c.create_unicode_buffer(len(name)+1)
    check(send_timeout(edit, 13, len(echoed), echoed, 2, 2000, c.byref(result)))
    require(echoed.value == str(path), "unexpected destination")
    command(p, h, 1)


def save(row, p, root):
    case = row["case"]
    path = root / "切り取り-снимок.png"
    row["dialog"] = qpc()
    h = dialog(p, "Kirizen — PNG")
    row["opened"] = qpc()
    if case == "cancel_save":
        command(p, h, 2)
        return
    if case == "collision":
        old = root / "occupied.png"
        old.write_bytes(b"existing")
        destination(p, old)
        warning = dialog(p, "Kirizen")
        require(old.read_bytes() == b"existing", "overwrite")
        row["preserved"] = True
        dismiss(p, warning)
        old.unlink()
    destination(p, path)
    row["submitted"] = qpc()
    until(lambda: path.is_file(), "PNG missing", 10)
    row["published"] = qpc()


def verify_png(row, root):
    path = root / "切り取り-снимок.png"
    l, t, right, bottom = row["rect"]
    meta = dict(width=right-l, height=bottom-t, x0=l, y0=t, pattern="indexed",
                bytes=path.stat().st_size)
    png.check_chunks(path, meta)
    with png.decoder() as verify:
        verify(path, meta)
    row.update(decoded=True, size=meta["bytes"])
    path.unlink()


def verify_scene(scene, rect=None):
    # The localized hint is checked separately. Compare the rest exactly.
    expected = scene.pixels.copy()
    expected[:, :, :3] >>= 1
    if rect:
        l, t, right, b = rect
        expected[t:b, l:right] = scene.pixels[t:b, l:right]
        expected[[t, b-1], l:right] = 255
        expected[t:b, [l, right-1]] = 255
    def matches():
        r.dwm.DwmFlush()
        shown = r.read(*r.BOX)
        # Up to three 23-pixel hint rows at 96 DPI, starting at y=6.
        # Check both strips exist and verify *all* pixels outside them.
        for x in (660, 2580):
            area = (slice(6,75), slice(x,x+600))
            if not r.difference(shown[area], expected[area]):
                return False
            shown[area] = expected[area]
        return not r.difference(shown, expected)
    until(matches, "incorrect displayed pixels", 2)


def interact(row, scene, p, h, listener, root):
    case = row["case"]
    if case == "held":
        require(r.held(1) & 0x8000, "button no longer held")
        row["release"] = r.mouse(700, 500, "up")
        time.sleep(.08)
        verify_scene(scene)
    elif case == "focus":
        check(r.active(scene.hwnd))
        return
    elif case == "display":
        check(send(h, 0x7e, 0, 0))
        return
    elif case == "busy":
        row["extra"] = chord(*r.HOT)
        with subprocess.Popen([APP]) as second:
            row["duplicate"] = second.wait(timeout=5)
        require(row["duplicate"] == 2 and fg() == h, "duplicate worker")
    elif case == "quit":
        row["quit"] = chord(*QUIT)
        return
    elif case == "terminate":
        # trial() checked membership in this launch's private job. Inject
        # exit only into its own worker, with no pending output operation.
        require(listener and p.pid != listener.pid and fg() == h and pid(h) == p.pid
                and p.poll() is None, "unsafe failure injection")
        row["injected"] = qpc()
        check(r.terminate(p._handle, 43))
        return
    elif case == "paint":
        verify_scene(scene)
        check(r.invalidate(h, None, False))
        time.sleep(.15)
        verify_scene(scene)
        row["paint"] = True
    if case in ("held", "busy", "paint", "empty"):
        if case == "empty":
            require(fg() == h, "empty focus")
            chord(0x11, 0x53)
            time.sleep(.06)
            require(fg() == h, "empty confirmation")
        row["finish"] = chord(27)
        return
    x, y, u, v = row["points"]
    r.drag_start(row, h)
    try:
        r.marker(row, x, y)
        if case == "lost":
            check(send(h, 0x1f, 0, 0))  # synthetic WM_CANCELMODE
            until(lambda:p.poll() is not None, "lost capture did not cancel")
            require(r.at(wt.POINT(u,v)) == scene.hwnd, "lost release target")
            return
        r.mouse(u, v)
    finally:
        r.mouse(u, v, "up")
        until(lambda:not r.held(1) & 0x8000, "button release")
    rect = [1920+min(x,u), min(y,v), 1921+max(x,u), max(y,v)+1]
    if case == "reverse":
        require(fg() == h, "nudge focus")
        chord(0x27)
        rect[0] += 1
        rect[2] += 1
    row["rect"] = rect
    row["worker"] = snapshot(p)
    if listener:
        row["listener"] = snapshot(listener)
    if row["seq"] < 3:
        row["modules"] = r.modules(p)
    require(fg() == h, "lost overlay focus")
    if case in ("save", "reverse", "single", "collision", "cancel_save"):
        verify_scene(scene, rect)
        row["rgb"] = True
        if case == "reverse":
            scene.change(96)  # change behind frozen overlay
        require(fg() == h, "output focus")
        row["finish"] = chord(0x11, 0x53)
        save(row, p, root)
    else:
        row["finish"] = chord(27)


def trial(row, scene, listener, job, root):
    case = row["case"]
    control = row["mode"] == "control"
    klass = "KirizenRegion" if control else WINDOW
    row["points"] = {"single": [-1,199,-1,199], "reverse": [210,581,-177,250]}.get(
        case, [-170,250,195,460])
    require(fg() == scene.hwnd and not find(klass, None), "unsafe activation")
    if case == "held":
        require(r.at(wt.POINT(700,500)) == scene.hwnd, "unsafe held test")
        row["predown"] = r.mouse(700, 500, "down")
    with ExitStack() as stack:
        try:
            if listener:
                require(listener.poll() is None, "listener exited")
                row["request"], row["launched"] = chord(*r.HOT)
                h = until(lambda: find(klass, None), "no worker window")
                p = stack.enter_context(closing(r.Child(pid(h))))
                member = I()
                check(job_member(p._handle, job, c.byref(member)))
                require(member.value, "foreign worker")
            else:
                cmd = [CONTROL, "--probe"] if control else [APP]
                row["request"] = qpc()
                p = subprocess.Popen(cmd, stdout=subprocess.PIPE)
                row["launched"] = qpc()
                stack.callback(p.stdout.close)
                stack.callback(r.dispose, r.guard_listener(p))
            row.update(pid=p.pid, created=r.creation(p))
            # Same two dim markers and single white edge as the Phase 1.4
            # control. Only the class differs. No internal ready handshake.
            original = r.find
            try:
                r.find = lambda _, title: original(klass, title)
                h = r.first(row, p, scene)
            finally:
                r.find = original
            interact(row, scene, p, h, listener, root)
            r.record_exit(row, p)
            code = U()
            check(exit_code(int(p._handle), c.byref(code)))
            row["code"] = code.value
            expected = 43 if case == "terminate" else 0
            require(code.value == expected and not find(klass, None), "incomplete exit")
            if not listener:
                p.wait(timeout=1)
                data = p.stdout.read()
                if control:
                    row["result"] = json.loads(data)
                    require(row["result"]["bad"] == 0, "control source")
                elif data:
                    row["timing"] = {k:int(v) for k,v in (s.split() for s in data.decode().splitlines())}
            if "published" in row:
                verify_png(row, root)
            require(not list(root.iterdir()), "unexpected file")
        finally:
            if "predown" in row and "release" not in row:
                r.mouse(700, 500, "up")


@contextmanager
def resident(write, exe=LISTENER, *, stream=subprocess.DEVNULL):
    info = dict(kind="resident", request=qpc())
    proc = subprocess.Popen([exe], stdout=stream)
    job = r.guard_listener(proc)
    try:
        info.update(pid=proc.pid, created=r.creation(proc))
        check(wait_input(int(proc._handle), 6000) == 0)
        time.sleep(.15)
        h = lookup(None, None, "#32770", "Kirizen")
        if h and pid(h) == proc.pid:
            dismiss(proc, h)
            proc.wait(timeout=3)
            raise RuntimeError("hotkey conflict")
        info["ready"] = qpc()
        write(dict(kind="registration", initial=snapshot(proc), modules=r.modules(proc)))
        yield proc, job
    finally:
        try:
            if proc.poll() is None and "ready" in info:
                info["shutdown"] = chord(*QUIT)
            r.record_exit(info, proc)
            info["code"] = proc.wait(timeout=1)
            require(info["code"] == 0, "listener status")
        finally:
            r.dispose(job)
            write(info)


def idle(proc, write, phase):
    start = qpc()
    print("settling", phase, flush=True)
    time.sleep(30)
    epoch = qpc()
    for seq in range(301):
        time.sleep(max(0, seq + (epoch - qpc()) / FREQ))
        data = snapshot(proc)
        if seq == 0:
            epoch = data["sample_start"] + FREQ//200
        write(dict(kind="idle", phase=phase, seq=seq, start=start, **data))
        if seq % 60 == 0:
            print(phase, seq, flush=True)


@contextmanager
def covered(index, row):
    # A compositor transition may still expose the previous window. Never
    # launch until the complete scene passes the original RGB oracle.
    with ExitStack() as stack:
        for attempt in range(3):
            try:
                scene = stack.enter_context(r.fixture(index))
                break
            except ValueError as exc:
                if str(exc) != "uncovered fixture" or attempt == 2:
                    raise
                row["uncovered"] = attempt + 1
                time.sleep(.25)
        yield scene


def series(suite, write):
    displays = r.monitor_details()
    require([(d["x"], d["y"], d["w"], d["h"], d["rotation"], d["color"]) for d in displays]
            == [(0,0,1920,1080,0,"SDR"),(-1920,0,1920,1080,0,"SDR")], "fixture geometry")
    hashes = {p.name:r.digest(p) for p in (APP, LISTENER, CONTROL)}
    write(dict(kind="host", suite=suite, freq=FREQ, displays=displays, hashes=hashes,
               preflight=preflight(), context=context(), before=system_times()))
    ensure_idle()
    if suite == "smoke":
        cases = [("B", name) for name in ("reverse","single","collision","cancel_save",
                 "paint","focus","display","lost","held","empty","save")]
    elif suite == "paired":
        cases = [(mode, "fast") for i in range(20) for mode in
                 (("B", "control") if i%2 else ("control", "B"))]
    elif suite == "resident":
        cases = [("A", name) for name in ("busy","reverse","single","quit")]
    elif suite == "recovery":
        cases = [("A","terminate"), ("A","fast")]
    elif suite == "idle":
        cases = [("A", "save" if i%10 == 9 else "fast") for i in range(100)]
    else:
        cases = [("B","fast")]*20
    with ExitStack() as stack:
        listener, job = None, None
        if suite in ("idle", "resident", "recovery"):
            listener, job = stack.enter_context(resident(write))
            if suite == "idle":
                idle(listener, write, "before")
                write(dict(kind="pre_cycles", preflight=preflight(), context=context(),
                           before=system_times()))
                ensure_idle()
            elif suite == "resident":
                with r.spawn(LISTENER, [], info := {}) as (second, _):
                    dismiss(second, dialog(second, "Kirizen"))
                    require(second.wait(timeout=4) == 1, "collision")
                write(dict(kind="collision", **info))
        saved = wt.POINT()
        check(r.cursor(c.byref(saved)))
        restore = dict(needed=True)
        stack.callback(lambda: restore["needed"] and user.SetCursorPos(saved.x, saved.y))
        for seq, (mode, case) in enumerate(cases):
            require(r.monitor_details() == displays, "display changed")
            index = 37 if case != "fast" else 45 + (seq//2 if suite == "paired" else seq)
            row = dict(kind="trial", mode=mode, seq=seq, case=case, index=index,
                       status="error", freq=FREQ)
            if seq%10 == 0:
                row["context"] = context()
            try:
                with tempfile.TemporaryDirectory(dir=ROOT/"target") as tmp, covered(index, row) as scene:
                    row["before"] = system_times()
                    trial(row, scene, listener, job, Path(tmp))
                    row["status"] = "ok"
            except Exception as exc:
                row["reason"] = type(exc).__name__
                if type(exc) in (ValueError, TimeoutError):
                    row["detail"] = str(exc)[:65]
                raise
            finally:
                row["after"] = system_times()
                write(row)
                print(seq, mode, case, row["status"], flush=True)
        if suite == "resident":
            require(listener.wait(timeout=5) == 0, "active shutdown")
        if suite == "idle":
            write(dict(kind="post_cycles", after=system_times(), context=context(),
                       modules=r.modules(listener)))
            user.SetCursorPos(saved.x, saved.y)
            restore["needed"] = False
            idle(listener, write, "after")
    if suite == "resident":
        with tempfile.TemporaryDirectory(dir=ROOT/"target") as tmp:
            exe = Path(tmp)/LISTENER.name
            shutil.copyfile(LISTENER, exe)
            with resident(write, exe) as (proc, _), r.fixture(37):
                a, b = chord(*r.HOT)
                dismiss(proc, dialog(proc, "Kirizen"))
                time.sleep(.1)
                write(dict(kind="missing", request=a, launched=b, pid=proc.pid))
    write(dict(kind="end", after=system_times(), context=context()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("suite", choices=["smoke","paired","resident","idle","direct","recovery"])
    parser.add_argument("log", type=Path)
    parser.add_argument("--timed", action="store_true")
    args = parser.parse_args()
    if args.timed:
        require(args.suite in ("smoke", "paired"), "use default binaries for the resident protocol")
        APP = ROOT / "target/diagnostic/kirizen.exe"
    with args.log.open("x", encoding="utf-8", newline="\n") as out:
        series(args.suite, lambda row:print(json.dumps(row,separators=(",",":")),file=out,flush=True))
