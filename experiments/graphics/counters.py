"""Read existing local performance counters. Keep only the subject's aggregate."""
import ctypes as c
from ctypes.wintypes import DWORD, HANDLE

pdh = c.WinDLL("pdh")


class Value(c.Structure):
    _fields_ = [("status", DWORD), ("value", c.c_double)]


class Item(c.Structure):
    _fields_ = [("name", c.c_wchar_p), ("value", Value)]


def collect(path, prefix):
    query, counter = HANDLE(), HANDLE()
    if pdh.PdhOpenQueryW(None, 0, c.byref(query)):
        return None
    try:
        if pdh.PdhAddEnglishCounterW(query, path, 0, c.byref(counter)):
            return None
        if pdh.PdhCollectQueryData(query):
            return None
        size, count = DWORD(), DWORD()
        def fetch(buffer):
            return pdh.PdhGetFormattedCounterArrayW(
                counter, 0x200, c.byref(size), c.byref(count), buffer)
        if fetch(None) & 0xffffffff != 0x800007d2 or not 0 < size.value < 16_777_216:
            return None
        buffer = c.create_string_buffer(size.value)
        if fetch(buffer) or count.value * c.sizeof(Item) > len(buffer):
            return None
        values = [item.value.value for item in c.cast(buffer, c.POINTER(Item))[:count.value]
                  if item.name.startswith(prefix) and item.value.status in (0, 1)]
        return int(sum(values)) if values else None
    finally:
        pdh.PdhCloseQuery(query)


def gpu(pid):
    prefix = f"pid_{pid}_"
    return {name.lower(): collect(r"\GPU Process Memory(*)" + "\\" + name + " Usage", prefix)
            for name in ("Dedicated", "Shared")}
