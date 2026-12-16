"""External observer. Never write desktop pixels or unrelated process names."""
import ctypes as c
import hashlib
import json
import os
from pathlib import Path
import queue
import subprocess
import sys
import threading
import time
from contextlib import contextmanager

from counters import gpu

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT.parent / "phase1"))
from observer import FREQ, creation, modules, process_times, qpc, snapshot, system_times
from listener import guard_listener

user = c.WinDLL("user32", use_last_error=True)
user.SetProcessDpiAwarenessContext.argtypes = [c.c_void_p]
user.PostMessageW.argtypes = [c.c_void_p, c.c_uint, c.c_size_t, c.c_ssize_t]
user.GetWindowThreadProcessId.argtypes = [c.c_void_p, c.POINTER(c.c_uint)]
if not user.SetProcessDpiAwarenessContext(-4):
    raise c.WinError(c.get_last_error())

from fixture import pump


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sample(p):
    data = snapshot(p)
    data.update(gpu=gpu(p.pid), modules=modules(p), done=qpc())
    return data


def managed_parent(manager):
    kernel = c.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.restype = c.c_void_p
    process = c.c_void_p(kernel.OpenProcess(0x1000, False, os.getppid()))
    if not process:
        return False
    try:
        name = c.create_unicode_buffer(1024)
        length = c.c_uint(len(name))
        return bool(kernel.QueryFullProcessImageNameW(process, 0, name, c.byref(length))
                    and Path(name.value) == Path(manager))
    finally:
        kernel.CloseHandle(process)


def background():
    # Keep only global counters, never BuildMgr owner or application identities.
    result = {}
    manager = str(Path(os.environ["LOCALAPPDATA"]) / "BuildMgr" / "buildmgr.exe")
    if Path(manager).exists():
        result["managed"] = managed_parent(manager)
        if not result["managed"]:
            raw = subprocess.check_output([manager, "queue"], timeout=10)
            require(b"owner=" not in raw and b"queue=0" in raw, "competing build slot owner")
    try:
        val = subprocess.check_output(["nvidia-smi", "--query-gpu=utilization.gpu,memory.used",
                                       "--format=csv,noheader,nounits"], timeout=10)
        result["gpu_percent_mib"] = [int(x) for x in val.splitlines()[0].split(b",")]
    except (subprocess.SubprocessError, OSError, ValueError):
        result["gpu_percent_mib"] = None
    from counters import collect
    result["disk_queue"] = collect(r"\PhysicalDisk(*)\Current Disk Queue Length", "_Total")
    return result


class Channel:
    def __init__(self, process):
        self.p = process
        self.replies = queue.Queue()
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def read(self):
        for line in self.p.stdout:
            self.replies.put((line, qpc()))
        self.replies.put((b"", qpc()))

    def get(self, timeout=6):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            pump()
            try:
                line, observed = self.replies.get(timeout=0.01)
            except queue.Empty:
                continue
            require(line, "unexpected EOF")
            return dict(json.loads(line), observed=observed)
        raise TimeoutError

    def send(self, hwnd, message, key=0, xy=0):
        pid = c.c_uint()
        user.GetWindowThreadProcessId(hwnd, c.byref(pid))
        require(pid.value == self.p.pid and self.p.poll() is None, "foreign HWND")
        start = qpc()
        if not user.PostMessageW(hwnd, message, key, xy):
            raise c.WinError(c.get_last_error())
        end = qpc()
        return dict(self.get(), trigger=start, posted=end, message=message, key=key, xy=xy)


@contextmanager
def subject(row, args):
    path = ROOT / "target/release" / (row["kind"] + ".exe")
    env = os.environ.copy()
    env.pop("KIRIZEN_SAMPLE", None)
    if row["diagnostic"]:
        env["KIRIZEN_SAMPLE"] = "1"
    command = [str(path), *map(str, args)]
    row.update(freq=FREQ, sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
               before=system_times(), request=qpc())
    p = subprocess.Popen(command, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         stderr=subprocess.DEVNULL)
    job = None
    row.update(launched=qpc(), pid=p.pid)
    try:
        row["created"] = creation(p)
        job = guard_listener(p)
        channel = Channel(p)
        yield channel
        require(p.wait(timeout=5) == 0, "abnormal exit")
    finally:
        if p.poll() is None:
            row["forced"] = True
            p.kill()
            p.wait(timeout=5)
        row.update(exit=qpc(), exit_code=p.returncode, after=system_times())
        if job:
            c.windll.kernel32.CloseHandle(job)
        p.stdout.close()
        p.stdin.close()
        start, stop, kernel, user_time = process_times(p)
        row.update(exit_filetime=stop, kernel_100ns=kernel, user_100ns=user_time)
        require(start == row["created"] and stop >= start, "process identity")
