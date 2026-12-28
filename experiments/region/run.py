"""P1-E/F controlled x64 desktop driver. Read README before use."""
import argparse
import ctypes as c
from ctypes import wintypes as wt
from contextlib import contextmanager, closing, ExitStack
import hashlib
from importlib.util import find_spec
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

import numpy as np

HERE = Path(__file__).resolve().parent
BIN = HERE / "target/release"
# A scratch driver can itself be named probe.py. Resolve our helpers first
# and check the origin before importing, including any cached module.
GRAPHICS = HERE.parent / "graphics"
sys.path[:0] = [str(HERE), str(GRAPHICS), str(HERE.parent / "phase1")]
_probe = find_spec("probe")
if not _probe or not _probe.origin or Path(_probe.origin).resolve() != GRAPHICS / "probe.py":
    raise ImportError("expected experiments/graphics/probe.py")
from probe import Channel, require, sample, background
from observer import FREQ, creation, qpc, snapshot, system_times, process_times, modules
from listener import guard_listener, post
from fixture import (api, Scene, read, pump, monitor_details, user, kernel,
                     check, expected_overlay, dwm, invalidate, I, P, U)
from reference import mouse, chord, compare, unheld, held, modifiers

BOX = (-1920, 0, 3840, 1080)
HOT = (0x11, 0x12, 0x77)
fg = api(user, "GetForegroundWindow", P)
owner = api(user, "GetWindowThreadProcessId", U, P, P)
active = api(user, "SetForegroundWindow", I, P)
at = api(user, "WindowFromPoint", P, wt.POINT)
find = api(user, "FindWindowW", P, c.c_wchar_p, P)
send = api(user, "PostMessageW", I, P, U, P, P)
style = api(user, "SetWindowLongW", I, P, I, I)
opened = api(kernel, "OpenProcess", P, U, I, U)
dispose = api(kernel, "CloseHandle", I, P)
wait = api(kernel, "WaitForSingleObject", U, P, U)
cursor = api(user, "GetCursorPos", I, P)
terminate = api(kernel, "TerminateProcess", I, P, U)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def pid(hwnd):
    result = U()
    owner(hwnd, c.byref(result))
    return result.value


class Child:
    """Live worker pinned by a process handle, independently of listener lifetime."""
    def __init__(self, process_id):
        self.pid = process_id
        self._handle = check(opened(0x101411, False, self.pid))

    def poll(self):
        return None if wait(self._handle, 0) == 258 else 0

    def close(self):
        check(dispose(self._handle))


def events(channel, row, *names):
    for name in names:
        event = channel.get()
        row[name] = event
        require(event["event"] == name, "expected " + name)


def difference(actual, expected):
    return int(np.count_nonzero((actual.view(np.uint32) ^ expected.view(np.uint32)) & 0xffffff))


def focus(scene):
    # Allow our own fixture to activate and receive a harmless click. Never
    # click a non-fixture window to acquire foreground privileges.
    style(scene.hwnd, -20, 0x88)
    pump()
    active(scene.hwnd)
    if fg() != scene.hwnd:
        require(at(wt.POINT(700, 500)) == scene.hwnd, "fixture covered")
        mouse(700, 500, "down")
        mouse(700, 500, "up")
    end = time.monotonic() + 1
    while fg() != scene.hwnd and time.monotonic() < end:
        pump()
        time.sleep(.002)
    require(fg() == scene.hwnd, "fixture foreground")
    mouse(700, 500)
    pump()
    dwm.DwmFlush()


@contextmanager
def fixture(index, layer=False):
    unheld(*modifiers, 1, 2, 4)
    with ExitStack() as stack:
        scene = stack.enter_context(closing(Scene(*BOX, index)))
        focus(scene)
        scene.oracle=scene.pixels
        if layer:
            top = stack.enter_context(closing(Scene(-1470, 180, 320, 160, index + 47)))
            check(style(top.hwnd, -20, 0x08080088))
            check(api(user, "SetLayeredWindowAttributes", I, P, U, c.c_ubyte, U)(top.hwnd, 0, 255, 2))
            top._commit()
            scene.oracle=scene.pixels.copy()
            scene.oracle[180:340, 450:770] = top.pixels
        require(not difference(read(*BOX), scene.oracle), "uncovered fixture")
        require(fg() == scene.hwnd, "lost fixture focus")
        yield scene


def first(row, worker, scene, early=False):
    # One scan line, both outputs with independent marker coordinates.
    # No ready message from the worker. Early trials inject as soon as the
    # actual foreground belongs to the worker, even before a matched read.
    deadline = time.monotonic() + 4
    expected = scene.pixels[700, [571, 2630], :3] >> 1
    misses = 0
    while time.monotonic() < deadline:
        pump()
        hwnd = fg()
        if hwnd and pid(hwnd) == worker.pid and hwnd == find("KirizenRegion", None):
            row.setdefault("foreground", qpc())
            if early and "down_start" not in row:
                drag_start(row, hwnd)
            start = qpc()
            rgb = read(BOX[0], 700, 3840, 1)[0, [571, 2630], :3]
            end = qpc()
            if np.array_equal(rgb, expected):
                row.update(vis_start=start, visible=end, misses=misses)
                return hwnd
            row["miss_start"] = start
            misses += 1
        elif worker.poll() is not None:
            raise RuntimeError("exited before foreground")
        else:
            time.sleep(.001)
    raise TimeoutError("no initial match")


def drag_start(row, hwnd):
    x, y = row["points"][:2]
    require(fg() == hwnd and at(wt.POINT(x, y)) == hwnd, "unsafe pointer target")
    row["down_start"], row["down_end"] = mouse(x, y, "down")


def marker(row, x, y):
    deadline = time.monotonic() + 1
    while time.monotonic() < deadline:
        pump()
        begin = qpc()
        value = read(x, y, 1, 1)
        end = qpc()
        if (value[0, 0, :3] == 255).all():
            row.update(response_start=begin, response=end)
            return
        row["response_miss"] = begin
    raise TimeoutError("missing white edge")


def interact(row, scene, p, listener, channel):
    case = row["case"]
    x, y, u, v = row["points"]
    check_all = case in ("reverse", "single", "layer", "paint", "freeze", "plain", "left", "right")
    try:
        if case == "deferred":
            # Diagnostic only. Do not score external response for this control.
            time.sleep(.250)
            row["poll_start"] = qpc()
        hwnd = first(row, p, scene, case == "early")
        if case == "held":
            require(held(1) & 0x8000 and at(wt.POINT(u, v)) == hwnd, "held routing")
            row["move"] = mouse(u, v)
            require(fg() == hwnd and at(wt.POINT(u, v)) == hwnd, "held target")
            row["release"] = mouse(u, v, "up")
            time.sleep(.05)
            # Check our underlying fixture's queue before pumping it again.
            peek = api(user, "PeekMessageW", I, P, P, U, U, U)
            row["fixture_up"] = bool(peek(c.byref(wt.MSG()), scene.hwnd, 0x202, 0x202, 0))
            require(not row["fixture_up"] and fg() == hwnd, "unexpected release routing")
            unheld(1)
            row["finish"] = chord(27)
            return
        if check_all:
            expected = expected_overlay(3840, 1080, row["index"], [0]*4)
            if case in ("layer", "plain"):
                expected[180:340,450:770,:3] = scene.oracle[180:340,450:770,:3] >> 1
            row["initial_bad"] = difference(read(*BOX), expected)
            require(row["initial_bad"] == 0, "initial RGB")
        if case == "freeze":
            scene.change(row["index"]+1)
        if case == "paint":
            check(invalidate(hwnd, None, False))
            time.sleep(.2)
            require(difference(read(*BOX), expected) == 0, "exposure")
        if case == "focus":
            check(active(scene.hwnd))
            return
        if case in ("close", "display"):
            check(send(hwnd, 0x10 if case=="close" else 0x7e, None, None))
            return
        if case == "crash":
            check(terminate(p._handle, 43))
            return
        if case == "busy":
            row["again"] = chord(*HOT)
            events(channel, row, "busy")
            require(row["busy"]["pid"] == p.pid, "duplicate worker")
        if case == "duplicate":
            with subprocess.Popen([BIN/"region.exe","--probe"],stdout=subprocess.PIPE) as second:
                row["duplicate"] = json.loads(second.communicate(timeout=5)[0])
                require(second.returncode==2 and row["duplicate"].get("error")=="busy","mutex")
        if "down_start" not in row:
            drag_start(row, hwnd)
        marker(row, x, y)
        if case == "lost":
            check(send(hwnd, 0x1f, None, None))  # synthetic WM_CANCELMODE
            return
        row["move"] = mouse(u, v)
    finally:
        if "down_start" in row:
            row["up"] = mouse(u, v, "up")
    rect = [1920+min(x,u), min(y,v), 1921+max(x,u), max(y,v)+1]
    row["expected"] = rect
    if check_all:
        dwm.DwmFlush()
        expected = expected_overlay(3840,1080,row["index"],rect)
        if case in ("layer","plain"):
            # This drag encloses the entire layered fixture.
            expected[180:340,450:770] = scene.oracle[180:340,450:770]
        row["selected_bad"] = difference(read(*BOX),expected)
        require(row["selected_bad"]==0,"selected RGB")
    if row["diagnostic"]:
        row["worker"] = sample(p)
        if listener:
            row["listener"] = sample(listener)
            if row.get("trace_handles"):
                from qualification.lifecycle import handles
                row["active_handles"] = handles(listener)
    require(fg()==hwnd,"lost overlay focus")
    if case=="paint":
        time.sleep(.5)
    row["finish"] = chord(13 if row["confirm"] else 27)


@contextmanager
def spawn(path, args, row):
    row["request"] = qpc()
    p = subprocess.Popen([path,*args],stdout=subprocess.PIPE,stdin=subprocess.DEVNULL,
                         stderr=subprocess.DEVNULL)
    row["launched"] = qpc()
    job = None
    try:
        row.update(pid=p.pid,created=creation(p))
        job=guard_listener(p)
        yield p, Channel(p)
    finally:
        if p.poll() is None:
            row["forced"]=True
            p.kill()
        row["code"]=p.wait(timeout=5)
        row["exit"]=qpc()
        if job:
            dispose(job)
        p.stdout.close()


def record_exit(row,p):
    require(wait(int(p._handle),5000)==0,"subject alive")
    row["exit"]=qpc()
    created,stop,k,u=process_times(p)
    row.update(exit_filetime=stop,kernel_100ns=k,user_100ns=u)
    require(created==row["created"] and stop>=created,"worker identity")


def trial(row,scene,server,path):
    listener,ch=server or (None,None)
    with ExitStack() as stack:
        if server:
            row["request"],row["launched"]=chord(*HOT)
            events(ch,row,"launch")
            p=stack.enter_context(closing(Child(row["launch"]["pid"])))
            row.update(pid=p.pid,created=creation(p))
        else:
            p,ch=stack.enter_context(shell_worker(row) if row["variant"]=="shell"
                                     else spawn(path,row["args"],row))
        try:
            interact(row,scene,p,listener,ch)
        except Exception as error:
            row["interaction_failure"] = dict(qpc=qpc(), error=type(error).__name__,
                                               own_window=pid(find("KirizenRegion",None)) == p.pid,
                                               foreground=pid(fg()) == p.pid, alive=p.poll() is None)
            raise
        finally:
            hwnd=find("KirizenRegion",None)
            if sys.exc_info()[0] and hwnd and pid(hwnd)==p.pid:
                send(hwnd,0x10,None,None)
            if row["case"]!="crash" and row["args"]:
                events(ch,row,"result")
            if server:
                events(ch,row,"done")
                row["code"]=row["done"]["code"]
                require(row["done"]["pid"]==p.pid,"completion PID")
            record_exit(row,p)
        if row["case"]=="crash":
            require(row["code"]==43,"controlled exit")
            return
        require(row.get("code",p.poll())==0,"exit status")
        if row["args"]:
            r=row["result"]
            require(r["pid"]==p.pid and r.get("bad")==0,"source mismatch")
            if row["confirm"]:
                require(r.get("rect")==row["expected"] and r.get("crop_bad")==0,"incorrect crop")
            else:
                require("cancel" in r and "crop" not in r,"cancel failed")
            if row["case"] == "held":
                require(not {"down", "up", "updated", "confirm"} & r.keys() and
                        r["presents"] == 1 + r["paints"], "orphan button changed selection")
        require(not find("KirizenRegion",None),"surviving overlay")

def thread_origins(process):
    """Bounded diagnostic on count changes only. Keep module names, no addresses."""
    k = c.WinDLL("kernel32",use_last_error=True)
    capture = api(k,"CreateToolhelp32Snapshot",P,U,U)
    begin = api(k,"Thread32First",I,P,P)
    advance = api(k,"Thread32Next",I,P,P)
    get = api(k,"OpenThread",P,U,I,U)
    mapped = api(k,"K32GetMappedFileNameW",U,P,P,P,U)
    query = api(c.WinDLL("ntdll"),"NtQueryInformationThread",I,P,U,P,U,P)
    h=capture(4,0)
    if h==P(-1).value:
        return None
    origins=[]
    try:
        info=(U*7)(28)
        more=begin(h,info)
        while more:
            if info[3]==process.pid:
                t=get(0x40,False,info[2])
                if t:
                    try:
                        buf=c.create_unicode_buffer(512)
                        address=P()
                        ok=(query(t,9,c.byref(address),8,None)==0 and
                            mapped(int(process._handle),address,buf,512))
                        origins.append([info[2],Path(buf.value).name if ok else None])
                    finally:
                        dispose(t)
            info[0]=28
            more=advance(h,info)
    finally:
        dispose(h)
    return origins


def idle(server,write,phase):
    p,ch=server
    start=qpc()
    print("settling",phase,flush=True)
    time.sleep(30)
    last=None
    for i in range(301):
        if i:
            time.sleep(max(0,(epoch+i*FREQ-qpc())/FREQ))
        row=snapshot(p)
        if not i:
            epoch=row["sample_start"]+FREQ//200
        if row["threads"]!=last:
            row["origins"]=thread_origins(p)
        last=row["threads"]
        require(ch.replies.empty(),"unexpected activation")
        write(dict(kind="idle",phase=phase,seq=i,start=start,**row))
        if i%60==0:
            print(phase,i,row["private_ws"],last,flush=True)


@contextmanager
def resident(write,exe=BIN/"region-listener.exe"):
    info=dict(kind="resident",freq=FREQ,sha=digest(exe))
    try:
        with spawn(exe,["--probe"],info) as server:
            p,ch=server
            events(ch,info,"registered")
            require(info["registered"]["pid"]==p.pid,"registration")
            info["initial"]=sample(p)
            write(dict(info,kind="registration"))
            try:
                yield server
            finally:
                if p.poll() is None:
                    info["last"]=snapshot(p)
                    post(info["registered"]["tid"],0x12)
                    events(ch,info,"quit")
                    p.wait(timeout=6)
                    record_exit(info,p)
    finally:
        write(info)


def lifecycle(server,write):
    row=dict(kind="collision",freq=FREQ)
    with spawn(BIN/"region-listener.exe",["--probe"],row) as (p,ch):
        events(ch,row,"error")
        require(row["error"]["code"]==1409 and p.wait(timeout=5)!=0,"collision")
    write(row)


def no_worker(write):
    with tempfile.TemporaryDirectory(dir=BIN) as tmp:
        exe=Path(tmp)/"region-listener.exe"
        shutil.copyfile(BIN/exe.name,exe)
        with resident(write,exe) as (_,ch),fixture(27):
            row=dict(kind="missing",request=chord(*HOT))
            events(ch,row,"error")
            write(row)
            require(row["error"]["step"]=="launch","missing")


@contextmanager
def shell_worker(row):
    """Ordinary shell activation with the process handle retained."""
    class Shell(c.Structure):
        _fields_ = [("cb",U),("mask",U),("hwnd",P),("verb",c.c_wchar_p),
                    ("file",c.c_wchar_p),("args",P),("directory",P),("show",I),
                    ("instance",P),("list",P),("cls",P),("key",P),
                    ("hotkey",U),("icon",P),("process",P)]
    shell=api(c.WinDLL("shell32"),"ShellExecuteExW",I,P)
    item=Shell(c.sizeof(Shell),0x40 | 0x100 | 0x400,None,"open",str(BIN/"region.exe"),None,None,1)
    row["request"]=qpc()
    check(shell(c.byref(item)))
    row["launched"]=qpc()
    check(item.process)
    try:
        worker=Child.__new__(Child)
        worker._handle=item.process
        worker.pid=check(api(kernel,"GetProcessId",U,P)(item.process))
        row.update(pid=worker.pid,created=creation(worker))
        yield worker,None
    finally:
        if wait(item.process,5000):
            row["forced"]=True
            check(terminate(item.process,44))
            check(wait(item.process,3000)==0)
        code=U()
        check(api(kernel,"GetExitCodeProcess",I,P,P)(item.process,c.byref(code)))
        row["code"]=code.value
        dispose(item.process)


def quit_active(write):
    """Exercise the actual shutdown chord while the live overlay owns focus."""
    info=dict(kind="active_quit",freq=FREQ)
    try:
        with spawn(BIN/"region-listener.exe",["--probe"],info) as (listener,ch):
            events(ch,info,"registered")
            with fixture(132) as scene:
                info["launch_trigger"]=chord(*HOT)
                events(ch,info,"launch")
                with closing(Child(info["launch"]["pid"])) as p:
                    info["worker_created"]=creation(p)
                    first(info,p,scene)
                    info["shutdown"]=chord(0x11,0x12,0x78)
                    events(ch,info,"result","done","quit")
                    require(wait(p._handle,3000)==0 and info["done"]["code"]==0 and
                            info["result"]["pid"]==p.pid==info["done"]["pid"] and
                            "cancel" in info["result"] and info["result"].get("bad")==0,"active quit")
            require(listener.wait(timeout=4)==0,"quit status")
            record_exit(info,listener)
    finally:
        write(info)


def schedule(suite,n):
    if suite == "checks":
        for case in ("held", "reverse", "single", "focus", "duplicate", "manual"):
            yield "B", case, "direct"
    if suite == "overhead":
        for i in range(n):
            for case in (("fast", "deferred") if i % 2 == 0 else ("deferred", "fast")):
                yield "B", case, "direct"
    if suite=="shell":
        yield "B","manual","shell"
    if suite=="base":
        yield "B","reverse","baseline"
        yield "B","left","baseline"
        yield "B","layer","baseline"
        yield "B","plain","baseline"
    if suite=="screen":
        for i in range(n):
            options=["baseline","copy","direct"]
            for name in options[i%3:]+options[:i%3]:
                yield "B","fast",name
    if suite=="storage":
        for i in range(n):
            for name in (["ssd","direct"] if i%2==0 else ["direct","ssd"]):
                yield "B","fast",name
    if suite=="check":
        for case in ("right","left","single","reverse","layer","plain","freeze","paint",
                     "early","close","display","lost","focus","duplicate","manual"):
            yield "B",case,"direct"
    if suite=="resident":
        for case in ("reverse","busy","crash","single","early","close"):
            yield "A",case,"direct"
    if suite=="modes":
        for i in range(n):
            for mode in ("AB" if i%2 else "BA"):
                yield mode,"early" if i%3==0 else "fast","direct"
    if suite=="qualify":
        for i in range(100):
            yield "A","early" if i%4==0 else "fast","direct"
    if suite=="pilot":
        for i in range(n):
            for mode in ("SA" if i%2 else "AS"):
                yield mode,"reference","direct"


def headroom():
    # One short bounded wait per study. Keep busy observations.
    history = []
    for _ in range(3):
        context = background()
        start = system_times()
        time.sleep(2)
        end = system_times()
        delta = {k: end[k] - start[k] for k in start}
        busy = 100 * (1 - delta["system_idle"] / (delta["system_kernel"] + delta["system_user"]))
        history.append(dict(context=context, before=start, after=end, busy_percent=busy))
        if (busy < 40 and context["gpu_percent_mib"] and context["gpu_percent_mib"][0] < 60
                and context["disk_queue"] is not None and context["disk_queue"] <= 1):
            break
    return history


def handle_sample(server, write, completed):
    from qualification.lifecycle import handles
    time.sleep(.15)
    write(dict(kind="handles", completed=completed, memory=snapshot(server[0]),
               objects=handles(server[0])))


def series(a,write):
    require(1<=a.count<=100,"count")
    qualification = getattr(a, "qualification", False)
    diagnostics = qualification and a.suite == "modes"
    preflight = headroom() if qualification else []
    # Avoid covering either screen while a user is actively typing or clicking.
    # This gate runs before the first stimulus, outside all timed intervals.
    state=(U*2)(8,0)
    deadline=time.monotonic()+15
    while True:
        check(user.GetLastInputInfo(state))
        if ((kernel.GetTickCount()-state[1]) & 0xffffffff) >= 4000:
            unheld(*modifiers, 1, 2, 4)
            break
        require(time.monotonic()<deadline,"desktop input active")
        time.sleep(.25)
    topology=monitor_details()
    require([(d["x"],d["y"],d["w"],d["h"],d["rotation"],d["color"]) for d in topology]
            ==[(0,0,1920,1080,0,"SDR"),(-1920,0,1920,1080,0,"SDR")],"requires dual SDR fixture")
    digest_worker=digest(BIN/"region.exe")
    write(dict(kind="host",freq=FREQ,displays=topology,sha=digest_worker,
               suite=a.suite,preflight=preflight,context=background(),before=system_times(),
               calibration=[(qpc(),qpc()) for _ in range(30)]))
    if a.suite=="resident":
        no_worker(write)
    with ExitStack() as stack:
        server=None
        if a.suite in ("resident","modes","qualify","pilot"):
            server=stack.enter_context(resident(write))
            if diagnostics:
                handle_sample(server, write, 0)
            if a.suite=="resident":
                lifecycle(server,write)
            if a.suite=="qualify":
                idle(server,write,"before")
        if a.suite=="storage":
            folder=Path(stack.enter_context(tempfile.TemporaryDirectory()))
            require(folder.drive.upper()=="C:","SSD location")
            ssd=folder/"region.exe"
            shutil.copyfile(BIN/ssd.name,ssd)
            require(digest(ssd)==digest_worker,"copy")
        context=None
        failures=0
        for seq,(mode,case,variant) in enumerate(schedule(a.suite,a.count)):
            if seq<a.start or a.only and case not in a.only:
                continue
            if seq%12==0 or context is None:
                context=background()
            require(monitor_details()==topology,"display changed")
            index=30+((seq//2 if a.suite in ("pilot","storage","modes","overhead") else seq)*11)%162
            args=[] if case=="manual" else ["--probe"]
            if variant in ("baseline","copy"):
                args+=["--"+variant]
            if case in ("layer","plain"):
                args+=["--layer"]
            if case=="plain":
                args+=["--plain"]
            points={"single":[-1,199,-1,199],"reverse":[210,581,-177,250],
                    "left":[-1570,489,-1100,322],"right":[230,300,511,490],
                    "layer":[-1540,150,-1110,480],"plain":[-1540,150,-1110,480]}
            confirm=case in ("single","reverse","layer","plain","paint","freeze","manual") or (
                case in ("fast","early") and (seq//2 if a.suite=="modes" else seq)%2==0)
            row=dict(kind="trial",seq=seq,pair=seq//2,case=case,variant=variant,mode=mode,
                     freq=FREQ,index=index,args=args,status="error",confirm=confirm,
                     diagnostic=case in ("left","right","layer","reverse","single","paint","busy") or
                     a.suite=="qualify" and seq%10==0,context=context,
                     points=points.get(case,[-170,250,195,460]))
            if a.suite == "overhead":
                row["confirm"] = True
            if diagnostics and mode == "A" and seq//2 in (0, 5, 23):
                row.update(diagnostic=True, trace_handles=True)
            try:
                with fixture(index,case in ("layer","plain")) as scene:
                    row["before"]=system_times()
                    if case=="reference":
                        try:
                            compare(row,index,mode=="S",fixed=qualification)
                        finally:
                            if mode=="A" and "request" in row:
                                events(server[1],row,"launch","result","done")
                                r=row["result"]
                                row.update(pid=r["pid"],created=r["created"])
                                require(row["launch"]["pid"]==r["pid"]==row["done"]["pid"] and
                                        row["done"]["code"]==0 and r.get("bad")==0 and "cancel" in r,
                                        "reference worker")
                    else:
                        if case == "held":
                            require(fg() == scene.hwnd and at(wt.POINT(700,500)) == scene.hwnd,
                                    "unsafe held test")
                            row["predown"] = mouse(700,500,"down")
                        try:
                            trial(row,scene,server if mode=="A" else None,
                                  ssd if variant=="ssd" else BIN/"region.exe")
                        finally:
                            if "predown" in row and "release" not in row:
                                row["fallback_up"] = mouse(700,500,"up")
                    row["status"]="ok"
            except (TimeoutError, subprocess.TimeoutExpired) as e:
                row.update(status="timeout",reason=str(e)[:80] if type(e)==TimeoutError else "process")
            except (RuntimeError, ValueError, OSError) as e:
                row.update(status="error",reason=type(e).__name__ if isinstance(e,OSError) else str(e)[:80])
            finally:
                row["after"]=system_times()
                write(row)
                print(seq,mode,case,variant,row["status"],row.get("reason",""),
                      row.get("result",{}).get("error",""),flush=True)
            if diagnostics and mode == "A" and seq//2 in (0,1,2,5,11,17,23):
                handle_sample(server, write, seq//2+1)
            if row["status"]!="ok":
                # Count a missed reference probe. Only continue the diagnostic
                # pairs when the observer also proved safe dismissal.
                if (case=="reference" and mode=="S" and row.get("dismissed")
                        and row.get("reason")=="reference selection"):
                    continue
                failures+=1
                if failures>=3 or qualification or row.get("reason") in ("uncovered fixture","fixture covered",
                     "lost fixture focus","test input already held","dismissal not confirmed") or find("KirizenRegion",None):
                    raise RuntimeError("inspect failed batch")
        if a.suite=="qualify":
            idle(server,write,"after")
    if a.suite=="shell":
        quit_active(write)
    write(dict(kind="end",after=system_times(),context=background()))


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("suite",choices=["final14","checks","overhead","comparisons","shell","base","screen","check","resident","storage","modes","pilot","qualify"])
    parser.add_argument("out",type=Path)
    parser.add_argument("--count",type=int,default=30)
    parser.add_argument("--only",nargs="+")
    parser.add_argument("--start",type=int,default=0)
    parser.add_argument("--qualification",action="store_true",help="Phase 1.4 controls for a single suite")
    a=parser.parse_args()
    saved=wt.POINT()
    check(cursor(c.byref(saved)))
    # One finite comparison batch, one desktop owner, fresh identities and
    # per-condition outputs. No nested builds or other runners.
    plan=[(a.suite,a.count,a.out)]
    if a.suite == "final14":
        a.qualification = True
        plan = [(s, n, a.out/(s+".jsonl")) for s, n in
                [("modes",24), ("overhead",6), ("checks",1), ("pilot",10)]]
        require(not a.only and not a.start and all(not f.exists() for _,_,f in plan),"fresh batch")
    if a.suite=="comparisons":
        plan=[(suite,n,a.out/(suite+".jsonl")) for suite,n in
              [("screen",30),("storage",5),("modes",30),("shell",1),("pilot",10)]]
        require(not a.only and not a.start and all(not f.exists() for _,_,f in plan),"fresh batch")
    try:
        for suite,n,dest in plan:
            with dest.open("x",encoding="utf-8",newline="\n") as out:
                print(suite,flush=True)
                opts=argparse.Namespace(**(vars(a)|dict(suite=suite,count=n,out=dest)))
                series(opts,lambda row:print(json.dumps(row,separators=(",",":")),file=out,flush=True))
    finally:
        if not any(held(k) & 0x8000 for k in (1, 2, 4)):
            user.SetCursorPos(saved.x,saved.y)
