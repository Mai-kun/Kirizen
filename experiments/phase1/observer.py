"""Windows x64, CPython. Sample a live Popen child via its original kernel handle."""

import argparse
import ctypes as c
import json
import struct
from ctypes.wintypes import DWORD, HANDLE


if c.sizeof(HANDLE) != 8:
    raise RuntimeError("The diagnostic layouts require 64-bit Windows Python")

kernel = c.WinDLL("kernel32", use_last_error=True)
U64 = c.c_uint64
P = c.POINTER


def api(name, *args, result=c.c_int):
    func = getattr(kernel, name)
    func.argtypes, func.restype = args, result
    return func


def check(ok):
    if not ok:
        raise c.WinError(c.get_last_error())


def ticks(func):
    value = U64()
    check(func(c.byref(value)))
    return value.value


FREQ = ticks(api("QueryPerformanceFrequency", P(U64)))
counter = api("QueryPerformanceCounter", P(U64))


def qpc():
    return ticks(counter)


class Memory(c.Structure):
    # PROCESS_MEMORY_COUNTERS_EX2, psapi.h. Initialize the extension to a sentinel
    # so a missing result cannot become a successful zero-byte measurement.
    _fields_ = [("cb", DWORD), ("faults", DWORD)] + [
        (name, U64) for name in (
            "peak_ws", "ws", "peak_paged", "paged", "peak_nonpaged", "nonpaged",
            "pagefile", "peak_commit", "private_commit", "private_ws", "shared_commit"
        )
    ]


class Performance(c.Structure):
    # PERFORMANCE_INFORMATION from psapi.h. Memory quantities are page counts.
    _fields_ = [
        ("cb", DWORD), ("commit", U64), ("limit", U64), ("peak", U64),
        ("total", U64), ("available", U64), ("cache", U64), ("kernel", U64),
        ("paged", U64), ("nonpaged", U64), ("page_size", U64),
        ("handles", DWORD), ("processes", DWORD), ("threads", DWORD),
    ]


memory = api("K32GetProcessMemoryInfo", HANDLE, P(Memory), DWORD)
performance = api("K32GetPerformanceInfo", P(Performance), DWORD)
pid_for = api("GetProcessId", HANDLE, result=DWORD)
times = api("GetProcessTimes", HANDLE, *([P(U64)] * 4))
host = api("GetSystemTimes", *([P(U64)] * 3))
cycles = api("QueryProcessCycleTime", HANDLE, P(U64))
handles = api("GetProcessHandleCount", HANDLE, P(DWORD))
io = api("GetProcessIoCounters", HANDLE, P(U64))
enum = api("K32EnumProcessModules", HANDLE, P(HANDLE), DWORD, P(DWORD))
name_for = api("K32GetModuleBaseNameW", HANDLE, HANDLE, c.c_wchar_p, DWORD, result=DWORD)
query = c.WinDLL("ntdll").NtQuerySystemInformation
query.argtypes = DWORD, c.c_void_p, DWORD, P(DWORD)
query.restype = DWORD


def process_times(p):
    if pid_for(p._handle) != p.pid:
        raise ValueError("Child PID does not match process handle")
    values = [U64() for _ in range(4)]
    check(times(p._handle, *(c.byref(v) for v in values)))
    return tuple(v.value for v in values)


def creation(p):
    return process_times(p)[0]


def system_times():
    # All in 100 ns units. Kernel time includes idle time.
    idle, kern, user = U64(), U64(), U64()
    check(host(c.byref(idle), c.byref(kern), c.byref(user)))
    return dict(system_idle=idle.value, system_kernel=kern.value, system_user=user.value)


def thread_stats(pid, created):
    # Windows 11 x64 SystemProcessInformation (5), winternl.h + phnt ntexapi.h.
    # Undocumented fields are diagnostics. Validate offsets via process identity,
    # record lengths and owning PID of each thread. Keep only the child's totals.
    size = 2 ** 20
    used = DWORD()
    while size <= 64 * 2 ** 20:
        buf = c.create_string_buffer(size)
        status = query(5, buf, size, c.byref(used))
        if status != 0xC0000004:  # STATUS_INFO_LENGTH_MISMATCH
            break
        size = max(size * 2, used.value)
    if status:
        raise OSError(f"SystemProcessInformation returned {status:#x}")
    pos = 0
    while pos + 256 <= used.value:
        step, count, private, start, owner = struct.unpack_from("<IIQ16xQ40xQ", buf, pos)
        if owner == pid:
            end = pos + step if step else used.value
            if start != created or pos + 256 + count * 80 > end or end > used.value:
                raise ValueError("Process identity or scheduler layout mismatch")
            switches = 0
            for i in range(count):
                offset = pos + 256 + i * 80
                thread_owner, n = struct.unpack_from("<Q16xI", buf, offset + 40)
                if thread_owner != pid:
                    raise ValueError("Thread ownership mismatch")
                switches += n
            return dict(threads=count, context_switches=switches, native_private_ws=private)
        if step < 256:
            break
        pos += step
    raise ValueError("No matching process in scheduler snapshot")


def snapshot(p):
    begin = qpc()
    created, exited, kernel_time, user_time = process_times(p)
    if exited or p.poll() is not None:
        raise ValueError("Expected a live child")
    m = Memory(cb=c.sizeof(Memory), private_ws=2**64 - 1)
    check(memory(p._handle, c.byref(m), m.cb))
    if m.cb != c.sizeof(Memory) or m.private_ws > m.ws:
        raise ValueError("Private Working Set unavailable from PSAPI EX2")
    cpu, count, ops = U64(), DWORD(), (U64 * 6)()
    check(cycles(p._handle, c.byref(cpu)))
    check(handles(p._handle, c.byref(count)))
    check(io(p._handle, ops))
    extra = thread_stats(p.pid, created)
    context = system_times()
    machine = Performance()
    check(performance(c.byref(machine), c.sizeof(machine)))
    if p.poll() is not None:
        raise ValueError("Child exited during sample")
    return dict(
        pid=p.pid, created=created, freq=FREQ, sample_start=begin, sample_end=qpc(),
        private_ws=m.private_ws, ws=m.ws, peak_ws=m.peak_ws, faults=m.faults,
        private_commit=m.private_commit, peak_commit=m.peak_commit,
        system_commit=machine.commit * machine.page_size,
        system_available=machine.available * machine.page_size,
        user_100ns=user_time, kernel_100ns=kernel_time, cycles=cpu.value,
        handles=count.value, reads=ops[0], read_bytes=ops[3], **extra, **context
    )


def modules(p):
    """Module basenames only. Use outside timed paths, while the child is waiting."""
    creation(p)
    needed = DWORD()
    items = (HANDLE * 512)()
    check(enum(p._handle, items, c.sizeof(items), c.byref(needed)))
    if needed.value > c.sizeof(items):
        raise ValueError("Incomplete module enumeration")
    names = []
    for item in items[:needed.value // c.sizeof(HANDLE)]:
        buf = c.create_unicode_buffer(512)
        check(name_for(p._handle, item, buf, len(buf)))
        names.append(buf.value)
    return sorted(names, key=str.casefold)


if __name__ == "__main__":
    import os
    from types import SimpleNamespace

    parser = argparse.ArgumentParser(description="Cost of back-to-back Python QPC reads")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    pid = os.getpid()
    created = creation(SimpleNamespace(pid=pid, _handle=-1))
    pairs = [(qpc(), qpc()) for _ in range(100)]
    with open(args.out, "x", encoding="utf-8", newline="\n") as out:
        for start, end in pairs:
            print(json.dumps(dict(kind="calibration", status="ok", freq=FREQ, pid=pid,
                                  created=created, start=start, end=end)), file=out)
