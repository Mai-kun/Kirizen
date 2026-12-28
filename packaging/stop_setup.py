"""Private Windows 11 lifecycle probe. Only runner_setup.ps1 invokes this.

Hold the verified recovery harness without delete sharing. Terminate the private
Setup job only at the verified file replacement boundary, before Inno changes
uninstall records or links. Never stop anything by process name or PID.
"""
import argparse
from contextlib import contextmanager
import ctypes as c
from ctypes import wintypes as w
import hashlib
import json
import msvcrt
import os
from pathlib import Path
import re
import subprocess
import time
import winreg

CONSENT = "Temporary Kirizen 0.1.6 setup lifecycle with interruption"
BASE_CAPTURE = "777122fdd24b1dd04bce49cdf0fd41e4d0a02489296712c20aa0190a2d96e40a"
BASE_SETTINGS = "97b1d92a909654309eb75f1931befb807b9445d15fd3f21d5574810fe38f08c4"
REG = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{CD913B3C-90FD-410E-B9A0-E2AB6366FC7B}_is1"
MARKER = "Kirizen pending executable replacement: kirizen-settings.exe"
STAGE = re.compile(r"\.kirizen-stage-[0-9a-fA-F]{32}\.tmp")
kernel = c.WinDLL("kernel32", use_last_error=True)
H, P, D, I = w.HANDLE, c.c_void_p, w.DWORD, c.c_int


def api(name, result, *args):
    func = getattr(kernel, name)
    func.restype, func.argtypes = result, args
    return func


def check(ok):
    if not ok:
        raise c.WinError(c.get_last_error())
    return ok


def require(ok, label):
    if not ok:
        raise RuntimeError(label)


class Startup(c.Structure):
    _fields_ = [("cb", D), ("reserved", P * 3), ("dimensions", D * 7), ("flags", D),
                ("show", w.WORD), ("reserved_size", w.WORD), ("reserved_data", P),
                ("stdin", H), ("stdout", H), ("stderr", H)]


class Child(c.Structure):
    _fields_ = [("process", H), ("thread", H), ("pid", D), ("tid", D)]


class Members(c.Structure):
    _fields_ = [("total", D), ("listed", D), ("ids", c.c_size_t * 64)]


close = api("CloseHandle", I, H)
create_file = api("CreateFileW", H, w.LPCWSTR, D, D, P, D, D, H)
file_info = api("GetFileInformationByHandle", I, H, P)
job_info = api("QueryInformationJobObject", I, H, I, P, D, P)
create_process = api("CreateProcessW", I, w.LPCWSTR, w.LPWSTR, P, P, I, D, P, w.LPCWSTR, P, P)


@contextmanager
def pinned(path, expected, delete=False):
    # GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING, OPEN_REPARSE_POINT.
    # Only the already identified temporary stage requests DELETE access.
    handle = create_file(str(path), 0x80000000 | (0x10000 if delete else 0),
                         1, None, 3, 0x200000, None)
    check(handle != H(-1).value)
    try:
        info = (D * 13)()  # BY_HANDLE_FILE_INFORMATION
        check(file_info(handle, info))
        require(not info[0] & 0x410 and info[10] == 1, "expected ordinary single-link file")
        fd = msvcrt.open_osfhandle(handle, os.O_RDONLY | os.O_BINARY)
    except BaseException:
        close(handle)
        raise
    with os.fdopen(fd, "rb") as file:
        require(hashlib.file_digest(file, "sha256").hexdigest() == expected, "file identity")
        yield handle


def members(job):
    info = Members()
    check(job_info(job, 3, c.byref(info), c.sizeof(info), None))
    require(info.total == info.listed <= len(info.ids), "incomplete job identity")
    return list(info.ids[:info.listed])


def launch(job, setup, install, work, log):
    args = [setup, "/SP-", "/CURRENTUSER", "/LANG=en", "/VERYSILENT", "/SUPPRESSMSGBOXES",
            "/NORESTART", "/NOCLOSEAPPLICATIONS", "/NORESTARTAPPLICATIONS",
            "/KIRIZENUPGRADE=1", "/TASKS=", f"/DIR={install}", f"/LOG={log}"]
    # The loader cannot create descendants before assignment to this unnamed
    # job. No breakaway permission, inherited handles or persistent limits.
    cmd = c.create_unicode_buffer(subprocess.list2cmdline(args))
    si, child = Startup(cb=c.sizeof(Startup), flags=1, show=0), Child()
    (work / "interrupt-launching").touch(exist_ok=False)
    check(create_process(str(setup), cmd, None, None, False, 0x08000004, None, str(work),
                         c.byref(si), c.byref(child)))
    try:
        check(api("AssignProcessToJobObject", I, H, H)(job, child.process))
        image, count = c.create_unicode_buffer(32768), D(32768)
        check(api("QueryFullProcessImageNameW", I, H, D, P, P)(
            child.process, 0, image, c.byref(count)))
        require(Path(image.value) == setup and members(job) == [child.pid], "unexpected Setup identity")
        start, end, kernel_time, user_time = (c.c_uint64() for _ in range(4))
        check(api("GetProcessTimes", I, H, P, P, P, P)(
            child.process, c.byref(start), c.byref(end), c.byref(kernel_time), c.byref(user_time)))
        previous = api("ResumeThread", D, H)(child.thread)
        check(previous != 0xffffffff)
        return child, start.value
    except Exception:
        # This is the exact suspended process just created by this call.
        check(api("TerminateProcess", I, H, D)(child.process, 88))
        require(api("WaitForSingleObject", D, H, D)(child.process, 5000) == 0,
                "suspended process cleanup")
        close(child.process)
        raise
    finally:
        close(child.thread)


def pending(log):
    try:
        data = log.read_bytes()
    except (FileNotFoundError, PermissionError):
        # CRT-backed pathlib reads can populate errno without winerror.
        return False
    except OSError as exc:
        if exc.winerror not in (2, 5, 32, 33):
            raise
        return False
    return MARKER.encode("ascii") in data or MARKER.encode("utf-16-le") in data


def remove_stage(handle):
    # FileDispositionInfo on this pinned stage only.
    disposition = w.BOOL(1)
    check(api("SetFileInformationByHandle", I, H, I, P, D)(
        handle, 4, c.byref(disposition), c.sizeof(disposition)))


def identity(handle):
    info = (D * 13)()
    check(file_info(handle, info))
    return [info[7], info[11], info[12], info[1], info[2]]  # volume, ID and creation time


def stop(job, child, install, log, args, evidence):
    deadline = time.monotonic() + 120
    ready = None
    while members(job):
        require(time.monotonic() < deadline, "Setup job still active outside confirmed boundary")
        stages = [p for p in install.iterdir() if STAGE.fullmatch(p.name)]
        if not stages:
            ready = None
        elif ready is None:
            ready = time.monotonic()
        # Inno can buffer log records. In either case require the new
        # Capture and *complete* staged Settings under simultaneous pins.
        # The old Settings and journal are pinned for the whole job.
        logged = pending(log)
        if logged or (ready is not None and time.monotonic() - ready > 1):
            if len(stages) == 1:
                try:
                    with pinned(install / "kirizen.exe", args.capture), \
                            pinned(stages[0], args.settings) as stage:
                        ids = members(job)
                        require(child.pid in ids, "lost original Setup process")
                        evidence.update(marker=logged, job_pids=ids, capture=args.capture,
                                        settings=args.parent.lower(), staged_settings=args.settings)
                        check(api("TerminateJobObject", I, H, D)(job, 87))
                        deadline = time.monotonic() + 15
                        while members(job):
                            require(time.monotonic() < deadline, "Setup descendants still active")
                            time.sleep(.025)
                        require(api("WaitForSingleObject", D, H, D)(child.process, 5000) == 0,
                                "Setup still active")
                        code = D()
                        check(api("GetExitCodeProcess", I, H, P)(child.process, c.byref(code)))
                        evidence.update(stage=stages[0].name, identity=identity(stage))
                    require(stages[0].is_file(), "crash left no stage")
                    evidence.update(interrupted=code.value == 87, exit_code=code.value,
                                    stage_retained=True)
                    return
                except OSError as exc:
                    if "job_pids" in evidence or exc.winerror not in (2, 5, 32, 33):
                        raise
        time.sleep(.05)
    # No forced stop on an unverified boundary. Report the miss so the
    # caller can complete the verified upgrade and removal before failing QA.
    evidence.update(interrupted=False)


def main(args):
    require(args.consent == CONSENT and not os.getenv("GITHUB_ACTIONS")
            and not c.WinDLL("shell32").IsUserAnAdmin() and c.sizeof(Startup) == 104,
            "explicit non-elevated x64 host lifecycle only")
    require(re.fullmatch(r"Kirizen-QA-[a-f0-9]{32}", args.session), "temporary session only")
    require(all(re.fullmatch(r"[a-f0-9]{64}", s) for s in (args.sha256, args.capture, args.settings))
            and args.capture != BASE_CAPTURE and args.settings != BASE_SETTINGS, "candidate identities")
    work = Path(__file__).resolve().parents[1] / "target" / args.session
    install = Path(os.environ["LOCALAPPDATA"]) / "Programs" / args.session
    setup = args.setup.absolute()
    with pinned(setup, args.sha256):
        if args.preflight:
            return
        require(work.is_dir() and install.is_dir() and work.resolve() == work
                and install.resolve() == install, "ordinary fixture directories")
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, REG) as key:
            require(Path(winreg.QueryValueEx(key, "Inno Setup: App Path")[0]) == install
                    and winreg.QueryValueEx(key, "DisplayVersion")[0] == "0.1.6",
                    "owned 0.1.6 registration")
        if args.retire:
            data = json.loads((work / "interrupt.json").read_bytes())
            require(data["quiescent"] and data["interrupted"] and data["stage_retained"]
                    and data["candidate"] == args.sha256 and STAGE.fullmatch(data["stage"])
                    and not (install / ".kirizen-pending-v1").exists(), "not recovered")
            stage = install / data["stage"]
            with pinned(install / "kirizen-settings.exe", args.settings), \
                    pinned(stage, args.settings, delete=True) as handle:
                require(identity(handle) == data["identity"], "different stage")
                remove_stage(handle)
            require(not stage.exists(), "stage survived cleanup")
            print("PASS ignored original orphan through replay, removed by file ID and hash")
            return
        require(args.intent and re.fullmatch(r"[a-fA-F0-9]{64}", args.intent), "missing intent hash")
        log = work / "interrupt.log"
        require(not log.exists() and not any(STAGE.fullmatch(p.name) for p in install.iterdir()),
                "existing log or stage")
        temp = work / "interrupt-temp"
        temp.mkdir()
        os.environ["TEMP"] = os.environ["TMP"] = str(temp)
        with pinned(install / "kirizen.exe", BASE_CAPTURE):
            pass
        require(args.parent and re.fullmatch(r"[a-fA-F0-9]{64}", args.parent)
                and args.parent.lower() not in (BASE_SETTINGS, args.settings), "missing test parent")
        with pinned(install / "kirizen-settings.exe", args.parent.lower()), \
                pinned(install / ".kirizen-pending-v1", args.intent.lower()):
            job = check(api("CreateJobObjectW", H, P, P)(None, None))
            evidence = dict(candidate=args.sha256, intent=args.intent, interrupted=False)
            try:
                child, started = launch(job, setup, install, work, log)
                try:
                    evidence.update(launcher=child.pid, creation_time=started)
                    stop(job, child, install, log, args, evidence)
                    require(not members(job), "job not empty")
                finally:
                    close(child.process)
            finally:
                try:
                    # Preserve the Settings lock while a failed attempt unwinds
                    # naturally. A timeout is never permission to stop a process.
                    deadline = time.monotonic() + 30
                    while members(job):
                        require(time.monotonic() < deadline, "could not confirm job exit")
                        time.sleep(.1)
                    evidence["quiescent"] = True
                    with (work / "interrupt.json").open("x", encoding="utf-8") as file:
                        json.dump(evidence, file)
                finally:
                    close(job)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--preflight", action="store_true")
    parser.add_argument("--retire", action="store_true")
    parser.add_argument("--intent")
    parser.add_argument("--parent")
    parser.add_argument("consent")
    parser.add_argument("session")
    parser.add_argument("setup", type=Path)
    parser.add_argument("sha256")
    parser.add_argument("capture")
    parser.add_argument("settings")
    main(parser.parse_args())
