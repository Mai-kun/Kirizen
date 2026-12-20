"""Main-agent desktop gate. Only prebuilt executables and synthetic images.
Run from an unattended interactive x64 desktop. Never publish to the clipboard.
"""
import argparse
import ctypes as c
from ctypes import wintypes as wt
from contextlib import contextmanager, ExitStack
from pathlib import Path
import tempfile
import json
import shutil
import time

import app as a
from app import r, require, check, until, api, U, P, I, user, fg, pid, qpc, snapshot

OLD = a.ROOT / "target/control31"
SETTINGS = "KirizenSettings"
LISTENER = "KirizenListener"
visible = api(user, "IsWindowVisible", I, P)
msg = api(user, "SendMessageW", c.c_ssize_t, P, U, P, P)


@contextmanager
def install():
    require(not r.find(SETTINGS, None) and not r.find(LISTENER, None), "existing application")
    with tempfile.TemporaryDirectory(dir=a.ROOT / "target") as tmp:
        package = Path(tmp)
        for name in ("kirizen.exe", "kirizen-listener.exe", "kirizen-settings.exe"):
            shutil.copyfile(a.BIN / name, package / name)
        (package / "kirizen.portable").touch()
        a.APP, a.LISTENER = package / "kirizen.exe", package / "kirizen-listener.exe"
        yield package


def perf(package, write, mode):
    """Alternate worker binaries. Swap independently launched resident pairs by block."""
    current = a.APP
    old = OLD / "kirizen.exe"
    baseline = json.loads((a.ROOT / "docs/research/phase_3_1/release.jsonl").read_text().splitlines()[0])
    for name in (old.name, a.LISTENER.name):
        require(r.digest(OLD / name) == baseline["hashes"][name], "unmatched control")
    displays = r.monitor_details()
    require(displays == baseline["displays"], "unexpected display topology")
    listeners = (OLD / a.LISTENER.name, a.LISTENER)
    with ExitStack() as stack:
        saved = wt.POINT()
        check(r.cursor(c.byref(saved)))
        stack.callback(user.SetCursorPos, saved.x, saved.y)
        if mode == "direct":
            blocks = [(None, [(n, v) for n in range(20) for v in (n % 2, 1 - n % 2)])]
        else:
            blocks = [(v, [(n, v) for n in range(k * 5, k * 5 + 5)])
                      for k in range(2) for v in (k, 1 - k)]
        for version, requests in blocks:
            with ExitStack() as batch:
                owner, job = None, None
                if version is not None:
                    owner, job = batch.enter_context(a.resident(write, listeners[version]))
                for n, v in requests:
                    wait = quiet()
                    a.APP = (old, current)[v]
                    row = dict(kind="trial", mode=mode, version=31+v, seq=n, case="fast",
                               index=45+n, freq=a.FREQ, status="error", deferred_s=wait)
                    try:
                        if n % 5 == 0:
                            row["load"] = a.context()
                        require(r.monitor_details() == displays, "display changed")
                        with tempfile.TemporaryDirectory(dir=package) as out, a.covered(45+n, row) as scene:
                            row["before"] = a.system_times()
                            a.trial(row, scene, owner, job, Path(out))
                            row["status"] = "ok"
                    finally:
                        row["after"] = a.system_times()
                        row["compiler_after"]=compilers()
                        write(row)
    a.APP = current


def wait_window(name, proc):
    def get():
        h = r.find(name, None)
        if h and pid(h) == proc.pid and visible(h):
            return h
    return until(get, "expected owned " + name)


def text(h):
    value = c.create_unicode_buffer(256)
    msg(h, 13, len(value), value)
    return value.value


def bind_capture(key):
    return api(user, "RegisterHotKey", I, P, I, U, U)(None, 719, 3, key)


def release():
    check(api(user, "UnregisterHotKey", I, P, I)(None, 719))


def settings(package, write):
    path = package / "settings.ini"
    path.write_text("version=0\nlanguage=english\ntheme=light\naccent=14796c\n")
    exe = package / "kirizen-settings.exe"
    with r.spawn(exe, [], row := dict(kind="settings")) as (p, _):
        h = wait_window(SETTINGS, p)
        def control(n):
            require(pid(h) == p.pid and p.poll() is None, "lost settings")
            return check(a.dlg_item(h, n))

        def navigate(section, field):
            a.command(p, h, section)
            until(lambda: visible(control(field)), "navigation")

        def select(n, index):
            require(msg(control(n), 0x14e, index, 0) == index, "combobox")
            check(r.send(h, 0x111, (1 << 16) | n, control(n)))

        def edit(n, value):
            check(msg(control(n), 12, 0, c.create_unicode_buffer(value)))
            require(text(control(n)) == value, "edit value")

        def apply():
            a.command(p, h, 1)
            until(lambda: a.dlg_item(h, 150) and text(a.dlg_item(h, 150)) in
                  ("Saved", "Сохранено"), "settings not applied")
            time.sleep(.15)

        require(text(control(100)) == "General", "English")
        until(lambda: fg() == h, "foreground")
        r.chord(17, 9)
        until(lambda: visible(control(120)), "Ctrl+Tab")
        row.update(english=True, keyboard=True, initial=snapshot(p))
        select(120, 4)
        select(124, 1)
        edit(121, str(package))
        navigate(103, 140)
        select(140, 2)
        edit(141, "#923DF0")
        navigate(100, 110)
        select(110, 2)
        apply()
        require("Настройки" in text(h) and text(control(100)) == "Общие", "Russian")
        contents = path.read_text()
        require(all(k in contents.splitlines() for k in ("version=1", "language=russian", "theme=dark",
                    "accent=923df0", "action=edit","delay=3", "directory="+str(package))), "saved values")
        row.update(russian=True, migrated=True, persisted=True, modules=r.modules(p))
        # Confirm both look and layout inside our synthetic settings window.
        pos = wt.POINT()
        check(api(user, "ClientToScreen", I, P, P)(h, c.byref(pos)))
        def color(x, y):
            require(r.at(wt.POINT(pos.x+x, pos.y+y)) == h, "occluded settings")
            return r.read(pos.x+x, pos.y+y, 1, 1)[0, 0, :3].tolist()[::-1]
        until(lambda: color(14, 108) == [146,61,240], "accent")
        row["dark_rgb"] = color(724, 12)
        require(max(row["dark_rgb"]) < 65, "dark surface")
        navigate(103, 140)
        select(140, 1)
        until(lambda: min(color(724, 12)) > 200, "light preview")
        row["light_rgb"] = color(724, 12)
        select(140, 0)
        check(r.send(h, 0x31a, 0, 0))  # WM_THEMECHANGED, no OS preference changes
        for n in (104,105,100):
            a.command(p, h, n)
            time.sleep(.2)
        require(visible(control(110)), "general")
        # No interaction with the startup checkbox, no registry writes.
        a.command(p, h, 111)
        until(lambda: msg(control(111), 0xf0, 0, 0) == 1, "resident")
        apply()
        listen = until(lambda:r.find(LISTENER, None), "listener start")
        with a.closing(r.Child(pid(listen))) as child:
            # New listener must own the binding. The fixture never signals an unrelated listener.
            require(child.poll() is None and not bind_capture(119), "no binding")
            time.sleep(1)
            row["minimal"] = snapshot(child)
            row["minimal_modules"] = r.modules(child)
            check(bind_capture(118))
            try:
                navigate(102, 131)
                select(131, 6)
                a.command(p, h, 1)
                a.dismiss(p, a.dialog(p, "Kirizen"))
                require("key=119\n" in path.read_text() and not bind_capture(119), "binding lost")
                row["rollback"] = True
            finally:
                release()
            apply()
            check(bind_capture(119))
            release()
            require(not bind_capture(118), "rebind")
            row["rebind"] = True
            navigate(100, 110)
            a.command(p, h, 112)
            until(lambda:msg(control(112), 0xf0, 0, 0) == 1, "tray")
            apply()
            restart = api(user, "RegisterWindowMessageW", U, c.c_wchar_p)("TaskbarCreated")
            require(pid(listen) == child.pid and restart, "listener identity")
            check(r.send(listen, restart, 0, 0))
            time.sleep(1)
            row["tray"] = snapshot(child)
            row["tray_modules"] = r.modules(child)
            # Test the actual registered icon. The listener now releases its
            # temporary DLL reference at the end of the synchronous call.
            class Icon(c.Structure):
                _fields_ = [("cb", U), ("hwnd", P), ("uid", U), ("guid", c.c_byte*16)]
            icon = Icon(c.sizeof(Icon), listen, 1)
            get_rect = api(c.WinDLL("shell32",use_last_error=True),
                           "Shell_NotifyIconGetRect", I, P, P)
            def registered():
                rect = wt.RECT()
                return get_rect(c.byref(icon), c.byref(rect)) >= 0
            until(registered, "tray icon missing after restart callback")
            row["registered"] = True
            # Open and dismiss the tray menu via an injected version-4 keyboard callback.
            row["menu_cycles"] = []
            row["menu_open"] = []
            for _ in range(3):
                check(r.send(listen, 0x801e, 300*65537, 0x10401))
                menu = until(lambda:r.find("#32768", None), "tray menu")
                require(pid(menu) != child.pid, "expected on-demand menu")
                with a.closing(r.Child(pid(menu))) as presenter:
                    name = c.create_unicode_buffer(32768)
                    length = U(len(name))
                    check(api(r.kernel, "QueryFullProcessImageNameW", I, P, U, P, P)(
                        presenter._handle, 0, name, c.byref(length)))
                    require(Path(name.value).samefile(a.LISTENER) and
                            presenter.poll() is None and pid(menu) == presenter.pid, "foreign menu")
                    listener = snapshot(child)
                    popup = snapshot(presenter)
                    settings = snapshot(p)
                    row["menu_open"].append(listener)
                    row.setdefault("presentation", []).append(dict(
                        popup=popup, settings=settings,
                        totals={key: listener[key]+popup[key]+settings[key]
                                for key in ("private_ws","private_commit","ws","threads","handles")}))
                    check(r.send(listen, 0x1f, 0, 0))
                    until(lambda:not r.find("#32768", None), "dismiss tray menu")
                    until(lambda:presenter.poll() is not None, "menu process exit")
                time.sleep(.2)
                row["menu_cycles"].append(snapshot(child))
            row["menu_modules"] = r.modules(child)
            check(r.active(h))
            a.command(p, h, 112)
            until(lambda:msg(control(112), 0xf0, 0, 0) == 0, "tray disabled")
            apply()
            until(lambda: not registered(), "tray icon survived disable")
            row["removed"] = True
            row["disabled"] = snapshot(child)
            time.sleep(6)
            row["after_menu_disable"] = snapshot(child)
            row["disabled_modules"] = r.modules(child)
            a.command(p, h, 111)
            until(lambda:msg(control(111), 0xf0, 0, 0) == 0, "resident disabled")
            apply()
            until(lambda: child.poll() is not None, "listener shutdown")
            require(not r.find(LISTENER, None), "surviving listener")
            row["stopped"] = True
        time.sleep(.2)
        row["settled"] = snapshot(p)
        time.sleep(2)
        row["end"] = snapshot(p)
        require(fg() == h, "settings focus")
        r.chord(27)
        require(p.wait(timeout=4) == 0, "settings exit")
    write(row)
    with r.spawn(exe, [], restart := dict(kind="reopen")) as (p, _):
        h = wait_window(SETTINGS, p)
        require("Настройки" in text(h) and not r.find(LISTENER, None), "restarted state")
        a.dismiss(p, h)
        require(p.wait(timeout=4) == 0, "reopen exit")
    write(restart)



def hints(package, write):
    path = package / "settings.ini"
    path.write_text("version=1\nlanguage=russian\ntheme=dark\naccent=923df0\naction=save\n"
                    "modifiers=3\nkey=119\nresident=false\ntray=false\nhints=true\n"
                    "notifications=true\nanimations=false\nsound=false\ndirectory=" + str(package) + "\n")
    with a.covered(37, {}) as scene, r.spawn(a.APP, [], row := dict(kind="hints")) as (p, _):
        h = wait_window(a.WINDOW, p)
        until(lambda:fg() == h, "foreground overlay")
        def strip():
            return [r.read(x,29,600,23)[:,:,:3] for x in (-1260,660)]
        until(lambda:r.read(660,6,1,1)[0,0,:3].tolist()==[240,61,146], "accent on overlay")
        before = strip()
        require(all(v.min() != v.max() for v in before), "missing text")
        x, y = -170, 250
        require(r.at(wt.POINT(x,y)) == h and fg() == h, "drag target")
        r.mouse(x, y, "down")
        try:
            r.marker(row, x, y)
            for right in range(-150, 196, 15):
                r.mouse(right, 460)
                r.marker(row, right, 460)
                require(all(r.np.array_equal(i,j) for i,j in zip(strip(),before)), "unstable shortcuts")
        finally:
            r.mouse(195,460,"up")
        row.update(rect=[1750,250,2116,461], checks=24)
        a.verify_scene(scene,row["rect"])
        # Explicit save only. Never dispatch Enter or Copy in the owner's session.
        require(fg()==h, "lost save focus")
        r.chord(17,83)
        notice = wait_window("KirizenNotice", p)
        require(fg()!=notice, "notification took focus")
        row["notice"] = qpc()
        require(p.wait(timeout=4)==0, "notice cleanup")
        outputs = list(package.glob("Kirizen-*.png"))
        require(len(outputs)==1, "automatic PNG")
        outputs[0].rename(package / "切り取り-снимок.png")
        a.verify_png(row,package)
    write(row)


def routing(package, write):
    # Fail closed. A second process cannot open or empty the clipboard
    # while we hold it. No GetClipboardData, EmptyClipboard or SetClipboardData.
    lock = api(user, "OpenClipboard", I, P)
    unlock = api(user, "CloseClipboard", I)
    path = package / "settings.ini"
    for action, keys in [("ask",(13,)), ("copy",(13,)), ("save",(17,67)), ("both",(13,))]:
        path.write_text(f"version=1\nlanguage=english\ntheme=light\naccent=14796c\naction={action}\n"
                        "modifiers=3\nkey=119\nresident=false\ntray=false\nhints=true\n"
                        "notifications=false\nanimations=false\nsound=false\ndirectory="+str(package)+"\n")
        row = dict(kind="routing", action=action, keys=keys)
        with a.covered(37, row) as scene:
            check(lock(None))
            try:
                with r.spawn(a.APP, [], row) as (p, _):
                    h = wait_window(a.WINDOW, p)
                    until(lambda:fg() == h, "foreground overlay")
                    r.dwm.DwmFlush()
                    row.update(points=[-170,250,195,460],rect=[1750,250,2116,461])
                    r.drag_start(row, h)
                    try:
                        r.marker(row, -170, 250)
                        r.mouse(195,460)
                    finally:
                        r.mouse(195,460,"up")
                    a.verify_scene(scene,row["rect"])
                    require(fg()==h,"lost foreground")
                    r.chord(*keys)
                    if action == "ask":
                        menu = until(lambda:r.find("#32768",None), "action menu")
                        require(pid(menu)==p.pid, "foreign menu")
                        check(r.send(menu,0x100,27,0))
                    else:
                        warn = a.dialog(p, "Kirizen")
                        if action=="both":
                            a.dismiss(p,warn)
                        else:
                            a.command(p,warn,7)  # No fallback save
                    require(p.wait(timeout=4)==int(action!="ask"),"unexpected routing")
                    files=list(package.glob("*.png"))
                    require(len(files)==int(action=="both"),"unexpected file outcome")
                    if files:
                        files[0].rename(package / "切り取り-снимок.png")
                        a.verify_png(row,package)
            finally:
                check(unlock())
        write(row)


def compilers():
    # Toolhelp names only, never log a task list. No process access or queue polling.
    class Entry(c.Structure):
        _fields_ = [("size", U), ("uses", U), ("pid", U), ("heap", P),
                    ("module", U), ("threads", U), ("parent", U), ("priority", I),
                    ("flags", U), ("name", c.c_wchar * 260)]
    handle = api(r.kernel, "CreateToolhelp32Snapshot", P, U, U)(2, 0)
    require(handle and handle != P(-1).value, "snapshot failed")
    try:
        entry = Entry(size=c.sizeof(Entry))
        check(api(r.kernel, "Process32FirstW", I, P, P)(handle,c.byref(entry)))
        more = api(r.kernel, "Process32NextW", I, P, P)
        while True:
            if entry.name.lower() in ("rustc.exe","cargo.exe","cl.exe","link.exe",
                                      "msbuild.exe","ninja.exe","clang-cl.exe"):
                return True
            if not more(handle, c.byref(entry)):
                require(c.get_last_error() == 18, "process enumeration")
                return False
    finally:
        check(r.dispose(handle))


def resource_series(package, write):
    path = package / "settings.ini"
    for tray in (False, True):
        path.write_text("version=1\nlanguage=english\ntheme=system\naccent=14796c\naction=copy\n"
                        "modifiers=3\nkey=119\nresident=true\ntray=" + str(tray).lower() +
                        "\nhints=true\nnotifications=false\nanimations=true\nsound=false\ndirectory=\n")
        quiet()
        with a.resident(write, a.LISTENER) as (proc, job):
            for phase in ("before", "after"):
                if phase == "after":
                    for case in ("fast","save","fast","fast","save"):
                        quiet()
                        row = dict(kind="cycle", tray=tray, mode="A", seq=0, case=case, index=37, freq=a.FREQ)
                        with tempfile.TemporaryDirectory(dir=package) as out, a.covered(37, row) as scene:
                            a.trial(row, scene, proc, job, Path(out))
                        row["compiler_after"]=compilers()
                        write(row)
                time.sleep(30)
                for n in range(10):
                    quiet()
                    write(dict(kind="rest", tray=tray, phase=phase, n=n, **snapshot(proc)))
                    time.sleep(1)
            write(dict(kind="post",tray=tray,modules=r.modules(proc)))


def repeat(package, write):
    path = package / "settings.ini"
    path.write_text("version=1\nlanguage=english\ntheme=system\naccent=14796c\naction=save\n"
                    "modifiers=3\nkey=119\nresident=true\ntray=true\nhints=false\n"
                    "notifications=true\nanimations=false\nsound=false\ndirectory="+str(package)+"\n")
    with a.resident(write,a.LISTENER) as (proc,job):
        endpoint=until(lambda:r.find(LISTENER,None),"missing endpoint")
        require(pid(endpoint)==proc.pid,"foreign listener")
        with a.covered(37,{}) as scene:
            # Inject the exact tray callback into the private listener window only.
            require(fg()==scene.hwnd, "lost fixture")
            check(r.send(endpoint,0x801e,0,0x10400))
            for n in range(2):
                hwnd=until(lambda:r.find(a.WINDOW,None),"missing overlay")
                with a.closing(r.Child(pid(hwnd))) as worker:
                    member=I()
                    check(a.job_member(worker._handle, job, c.byref(member)))
                    require(member.value, "unrelated worker")
                    row=dict(kind="repeat",seq=n,pid=worker.pid,created=r.creation(worker),
                             points=[-170,250,195,460],rect=[1750,250,2116,461])
                    until(lambda:fg()==hwnd,"worker foreground")
                    expected=scene.pixels[29:48,660:1260,:3]>>1
                    until(lambda:r.np.array_equal(r.read(-1260,29,600,19)[:,:,:3],expected),"hints still visible")
                    if n==0:
                        r.drag_start(row,hwnd)
                        try:
                            r.marker(row,-170,250)
                            r.mouse(195,460)
                        finally:
                            r.mouse(195,460,"up")
                        require(fg()==hwnd, "lost overlay")
                        r.chord(17,83)
                        notice=wait_window("KirizenNotice",worker)
                        require(fg()!=notice, "notice took focus")
                        check(r.active(scene.hwnd))
                        row["followup"]=r.chord(*r.HOT)
                    else:
                        require(fg()==hwnd,"lost overlay")
                        r.chord(27)
                    r.record_exit(row,worker)
                    code=U()
                    check(a.exit_code(int(worker._handle),c.byref(code)))
                    require(code.value==0,"repeat exit")
                    write(row)
            files=list(package.glob("*.png"))
            require(len(files)==1,"save count")
            files[0].rename(package/"切り取り-снимок.png")
            a.verify_png(row,package)
            write(dict(kind="exact_repeat",decoded=row["decoded"]))
        with r.spawn(package/"kirizen-settings.exe",[],record:=dict(kind="stale")) as (ui,_):
            h=wait_window(SETTINGS,ui)
            until(lambda:fg()==h,"settings focus")
            require(msg(a.dlg_item(h,111),0xf0,0,0)==1,"wrong initial status")
            r.chord(*a.QUIT)
            require(proc.wait(timeout=4)==0, "F9 exit")
            a.command(ui,h,1)
            until(lambda:a.dlg_item(h,150) and text(a.dlg_item(h,150))=="Saved","apply")
            require(not r.find(LISTENER,None) and "resident=false" in path.read_text(),"stale restart")
            a.dismiss(ui,h)
            require(ui.wait(timeout=3)==0,"UI exit")
        write(record)


def quiet():
    # Keep compiler detection outside every scored request. Avoid BuildMgr queries.
    start=time.monotonic()
    while compilers():
        require(time.monotonic()-start < 180, "no compilation-free window")
        time.sleep(2)
    return round(time.monotonic()-start,3)


def run(suite, write):
    timing = suite in ("direct","resident","resources")
    if timing:
        # The host may be building unrelated projects. Record a bounded
        # CPU spot check and admit only compiler-free trial starts.
        def preflight():
            before = r.system_times()
            time.sleep(2)
            busy = a.png.load_percent(before,r.system_times())
            delay = quiet()
            return [dict(busy_percent=busy,compiler=False,deferred_s=delay)]
        a.preflight = preflight
    if not timing:
        # Keep functional checks separate from all scored benchmarks.
        a.preflight = lambda: [{"functional_only":True,"compiler":compilers()}]

    if suite in ("smoke","recovery","lifecycle"):
        with install() as package:
            # The old observer has a default argument bound to the original path.
            original = a.resident
            def isolated(w, exe=None):
                if exe is not None:
                    # Missing-worker check uses another disposable directory.
                    require(exe.parent.parent == a.ROOT / "target", "unexpected test directory")
                    (exe.parent / "kirizen.portable").touch(exist_ok=False)
                return original(w, exe or a.LISTENER)
            a.resident = isolated
            try:
                a.series("resident" if suite=="lifecycle" else suite, write)
            finally:
                a.resident = original
        return
    with install() as package:
        displays = r.monitor_details()
        require([(d["x"],d["y"],d["w"],d["h"],d["color"]) for d in displays] ==
                [(0,0,1920,1080,"SDR"),(-1920,0,1920,1080,"SDR")], "display configuration")
        start = dict(kind="host", suite=suite, freq=a.FREQ, displays=displays,
                     builds={str(v):{f.name:[r.digest(f), f.stat().st_size] for f in loc.glob("*.exe")}
                             for v,loc in ((31, OLD),(32, package))},
                     preflight=a.preflight(), context=a.context())
        a.ensure_idle()
        write(dict(**start,before=a.system_times()))
        saved = wt.POINT()
        check(r.cursor(c.byref(saved)))
        try:
            if suite in ("direct","resident"):
                perf(package, write, suite)
            elif suite == "resources":
                resource_series(package,write)
            elif suite == "repeat":
                repeat(package, write)
            elif suite == "routing":
                routing(package, write)
            elif suite == "settings":
                with a.covered(37, {}) as scene:
                    place = api(user, "SetWindowPos", I, P, P, I, I, I, I, U)
                    check(place(scene.hwnd, -2, 0, 0, 0, 0, 0x13))
                    require(fg() == scene.hwnd, "lost fixture")
                    settings(package, write)
            elif suite == "hints":
                hints(package, write)
        finally:
            user.SetCursorPos(saved.x,saved.y)
        write(dict(kind="end",after=a.system_times(),context=a.context(),compiler=compilers()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suite", choices=["repeat","resources","routing","settings","hints","smoke","lifecycle","recovery","direct","resident"])
    parser.add_argument("log",type=Path)
    args = parser.parse_args()
    with args.log.open("x", encoding="utf-8", newline="\n") as out:
        def record(row):
            print(json.dumps(row,separators=(",",":")),file=out,flush=True)
        run(args.suite, record)
