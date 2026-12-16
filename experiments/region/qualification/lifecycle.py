"""Outside timed trials, classify a live Popen listener's handles on Windows x64."""

from collections import Counter
import ctypes as c

from observer import DWORD, FREQ, HANDLE, api, check, handles as count, process_times, qpc


class Entry(c.Structure):
    # PSS_HANDLE_ENTRY in Windows SDK 10.0.26100.0, ProcessSnapshot.h.
    # Retain no object names, addresses, access masks or individual handles.
    _fields_ = [
        ("handle", HANDLE), ("flags", DWORD), ("kind", DWORD),
        ("basic", DWORD * 10), ("length", c.c_ushort), ("type_name", HANDLE),
        ("object_length", c.c_ushort), ("object_name", HANDLE),
        ("specific", c.c_uint64 * 6),
    ]


if c.sizeof(Entry) != 136 or Entry.type_name.offset != 64:
    raise RuntimeError("PSS_HANDLE_ENTRY requires the x64 SDK layout")

capture = api("PssCaptureSnapshot", HANDLE, DWORD, DWORD, c.POINTER(HANDLE), result=DWORD)
create = api("PssWalkMarkerCreate", HANDLE, c.POINTER(HANDLE), result=DWORD)
walk = api("PssWalkSnapshot", HANDLE, DWORD, HANDLE, c.POINTER(Entry), DWORD, result=DWORD)
release = api("PssWalkMarkerFree", HANDLE, result=DWORD)
free = api("PssFreeSnapshot", HANDLE, HANDLE, result=DWORD)
current = api("GetCurrentProcess", result=HANDLE)


def success(status):
    if status:
        raise c.WinError(status)


def histogram(process):
    snap, marker = HANDLE(), HANDLE()
    types = Counter()
    # HANDLES + HANDLE_TYPE_SPECIFIC_INFORMATION. No VA clone or object names.
    success(capture(process, 0x24, 0, c.byref(snap)))
    try:
        success(create(None, c.byref(marker)))
        try:
            while True:
                entry = Entry()
                status = walk(snap, 2, marker, c.byref(entry), c.sizeof(entry))
                if status == 259:  # ERROR_NO_MORE_ITEMS
                    return dict(sorted(types.items()))
                success(status)
                name = "Unknown"
                if (entry.flags & 1 and entry.type_name and
                        0 < entry.length <= 256 and entry.length % 2 == 0):
                    # Bytes, not characters. Read only while the marker is valid.
                    name = c.wstring_at(entry.type_name, entry.length // 2).rstrip("\0")
                types[name] += 1
        finally:
            success(release(marker))
    finally:
        # Snapshot belongs to the calling observer, not the sampled listener.
        success(free(current(), snap))


def handles(listener):
    """Bracket the PSS walk with independent counts on the original child handle."""
    result = dict(pid=listener.pid, freq=FREQ, start=qpc())
    before, after = DWORD(), DWORD()
    created, stopped, *_ = process_times(listener)
    if stopped or listener.poll() is not None:
        raise ValueError("listener exited before observation")
    check(count(listener._handle, c.byref(before)))
    try:
        result["types"] = histogram(listener._handle)
    except OSError as exc:
        result.update(types=None, unavailable=exc.winerror)
    check(count(listener._handle, c.byref(after)))
    if listener.poll() is not None or process_times(listener)[:2] != (created, 0):
        raise ValueError("listener identity changed")
    result.update(created=created, before=before.value, after=after.value, end=qpc())
    return result
