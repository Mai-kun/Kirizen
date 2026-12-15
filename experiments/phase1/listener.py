"""P1-B. Run on an interactive x64 desktop with F23/F24 and modifiers free."""

import argparse
import ctypes as c
import hashlib
import json
from pathlib import Path
import queue
import subprocess
import threading
import time

from observer import FREQ, creation, modules, qpc, snapshot
from pages import private_pages


F23, F24 = 0x86, 0x87
BIND, CANCEL = 0x8001, 0x8002
HOTKEY, QUIT = 0x312, 0x12
user = c.WinDLL("user32", use_last_error=True)
user.GetForegroundWindow.restype = c.c_void_p
user.GetWindowThreadProcessId.argtypes = [c.c_void_p, c.POINTER(c.c_uint32)]
user.GetAsyncKeyState.restype = c.c_short
user.PostThreadMessageW.argtypes = [c.c_uint32, c.c_uint32, c.c_size_t, c.c_ssize_t]


def guard_listener(p):
    """Prevent orphaned bindings if the external Python harness is killed."""
    kernel = c.WinDLL("kernel32", use_last_error=True)
    kernel.CreateJobObjectW.restype = c.c_void_p
    job = c.c_void_p(kernel.CreateJobObjectW(None, None))
    if not job:
        raise c.WinError(c.get_last_error())
    # x64 JOBOBJECT_EXTENDED_LIMIT_INFORMATION. Only BasicLimitInformation's
    # LimitFlags is set. No CPU, working-set or other resource limits.
    limits = (c.c_uint32 * 36)()
    limits[4] = 0x2000  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    if not (kernel.SetInformationJobObject(job, 9, limits, c.sizeof(limits))
            and kernel.AssignProcessToJobObject(job, c.c_void_p(int(p._handle)))):
        error = c.WinError(c.get_last_error())
        kernel.CloseHandle(job)
        raise error
    return job


class Keyboard(c.Structure):
    _fields_ = [("vk", c.c_ushort), ("scan", c.c_ushort), ("flags", c.c_uint32),
                ("time", c.c_uint32), ("extra", c.c_size_t)]


class Input(c.Structure):
    # INPUT's union is the size of MOUSEINPUT (32 bytes on x64).
    _fields_ = [("type", c.c_uint32), ("key", Keyboard), ("padding", c.c_byte * 8)]


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def post(thread, msg, w=0, l=0):
    if not user.PostThreadMessageW(thread, msg, w, l):
        raise c.WinError(c.get_last_error())


def inject(key, downs):
    """Inject a single contiguous group. Caller has confirmed registration."""
    require(key in (F23, F24) and c.sizeof(Input) == 40, "unsupported key or ABI")
    group = (Input * (downs + 1))(*(Input(1, Keyboard(key)) for _ in range(downs)),
                                  Input(1, Keyboard(key, 0, 2)))
    # Observer-only safety guard. Wait briefly if the user is holding a modifier.
    deadline = time.monotonic() + 5
    while any(user.GetAsyncKeyState(vk) & 0x8000
              for vk in (0x10, 0x11, 0x12, 0x5B, 0x5C, key)):
        require(time.monotonic() < deadline, "test key or modifier already held")
        time.sleep(0.05)
    start = qpc()
    sent = user.SendInput(len(group), group, c.sizeof(Input))
    end = qpc()
    if sent != len(group):
        if sent:
            user.SendInput(1, c.byref(group[downs]), c.sizeof(Input))
        raise RuntimeError(f"SendInput inserted {sent} of {len(group)}")
    return start, end


def foreground_is_other(pid):
    owner = c.c_uint32()
    user.GetWindowThreadProcessId(user.GetForegroundWindow(), c.byref(owner))
    return owner.value not in (0, pid)


def run(args, output):
    digest = hashlib.sha256(args.exe.read_bytes()).hexdigest()
    start = qpc()
    p = subprocess.Popen([str(args.exe.resolve()), "--probe"], stdin=subprocess.DEVNULL,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    replies = queue.Queue()
    thread = None
    job = None
    current_test = "startup"
    identity = dict(pid=p.pid, freq=FREQ, created=None)

    def log(kind, **fields):
        row = dict(identity, kind=kind, status="ok", observed=qpc())
        row.update(fields)
        output.write(json.dumps(row, separators=(",", ":")) + "\n")
        output.flush()

    def read_pipe():
        for line in p.stdout:
            replies.put((line, qpc()))
        replies.put((b"", qpc()))

    def response(expected):
        line, observed = replies.get(timeout=5)
        require(line, f"unexpected EOF awaiting {expected}")
        event, value, received, processed = line.decode("ascii").split()
        require(event == expected, f"expected {expected}, got {event} {value}")
        return dict(event=event, value=int(value), received=int(received),
                    processed=int(processed), observed=observed)

    def command(test, msg, key, expected, payload=0, **extra):
        nonlocal current_test
        current_test = test
        trigger = qpc()
        post(thread, msg, key, payload)
        result = response(expected)
        log("check", test=test, key=key, trigger=trigger, **result, **extra)
        return result["value"]

    def sample(phase, index=0):
        nonlocal current_test
        current_test = phase
        row = snapshot(p)
        if phase in ("initial", "registered", "pre_shutdown"):
            row.update(modules=modules(p), pages=private_pages(p))
        log("sample", phase=phase, index=index, **row)

    def idle(phase):
        time.sleep(args.settle)
        epoch = time.monotonic()
        for i in range(args.seconds + 1):
            time.sleep(max(0, epoch + i - time.monotonic()))
            require(p.poll() is None and replies.empty(), "unexpected idle activity")
            sample(phase, i)

    def dispatch(key, index, mode, busy=False, downs=1):
        nonlocal current_test
        current_test = f"{mode}-{index}-{'busy' if busy else 'accepted'}"
        other = foreground_is_other(p.pid)
        if mode == "sendinput":
            trigger, submitted = inject(key, downs)
        else:
            trigger = qpc()
            post(thread, HOTKEY, key, key << 16)
            submitted = qpc()
        result = response("busy" if busy else "accepted")
        require(result["value"] == key, "mismatched hotkey")
        log("dispatch", mode=mode, index=index, busy=busy, trigger=trigger,
            submitted=submitted, other_foreground=other, downs=downs, **result)
        return other

    def reserve(key):
        if not user.RegisterHotKey(None, key, 0x4000, key):
            raise c.WinError(c.get_last_error())

    def release(key):
        if not user.UnregisterHotKey(None, key):
            raise c.WinError(c.get_last_error())

    try:
        job = guard_listener(p)
        identity["created"] = creation(p)
        reader = threading.Thread(target=read_pipe, daemon=True)
        reader.start()
        ready = response("ready")
        thread = ready["value"]
        log("check", test="queue_ready", trigger=start, sha256=digest, **ready,
            settle=args.settle, seconds=args.seconds)
        sample("initial")
        command("register", BIND, F23, "bound")
        sample("registered")
        idle("idle_before")

        # Refuse an ordinary key without ever registering or injecting it.
        command("invalid_binding", BIND, 0x41, "invalid")
        reserve(F24)
        try:
            command("collision", BIND, F24, "unavailable")
        finally:
            release(F24)
        # Synthesized repeat downs while F23 is held. An additional hotkey
        # notification would produce a busy response before cancel or rebind.
        background = dispatch(F23, 0, "sendinput", downs=4)
        time.sleep(0.1)
        command("held_repeat_suppression", CANCEL, 0, "cancelled")
        command("rebind", BIND, F24, "bound")
        reserve(F23)
        release(F23)
        log("check", test="former_key_free")
        command("stale_after_rebind", HOTKEY, F23, "stale", F23 << 16)
        for i in range(1, 31):
            background |= dispatch(F24, i, "sendinput")
            command("injection_cancel", CANCEL, 0, "cancelled", index=i)
        log("check", test="other_foreground", verified=background)

        # Deliberately posted stress does not generate desktop key events.
        for i in range(100):
            dispatch(F24, i, "posted")
            dispatch(F24, i, "posted", busy=True)
            command("stress_cancel", CANCEL, 0, "cancelled", index=i)
        command("no_pending_action", CANCEL, 0, "idle")
        sample("post_stress")
        idle("idle_after")
        sample("pre_shutdown")
        command("explicit_unregister", QUIT, 0, "unregistered")
        current_test = "shutdown"
        require(p.wait(timeout=5) == 0, "listener exit failure")
        log("exit", exit_code=p.returncode)
        reserve(F24)
        release(F24)
        log("check", test="key_free_after_exit")
    except BaseException as error:
        timed_out = isinstance(error, (queue.Empty, subprocess.TimeoutExpired))
        log("failure", test=current_test, status="timeout" if timed_out else "error",
            reason=type(error).__name__, detail=str(error) if isinstance(error, RuntimeError) else None,
            winerror=getattr(error, "winerror", None))
        raise
    finally:
        if p.poll() is None:
            if thread:
                user.PostThreadMessageW(thread, QUIT, 0, 0)
            else:
                p.kill()
            try:
                p.wait(timeout=2)
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait(timeout=5)
            log("cleanup", exit_code=p.returncode)
        if job:
            c.windll.kernel32.CloseHandle(job)
        p.stdout.close()
        p.stderr.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--settle", type=int, default=30)
    parser.add_argument("--seconds", type=int, default=300)
    options = parser.parse_args()
    if options.settle < 0 or options.seconds < 1:
        parser.error("need non-negative settling and positive observation duration")
    with options.out.open("x", encoding="utf-8", newline="\n") as stream:
        run(options, stream)
