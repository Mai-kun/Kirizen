"""Read-only x64 process diagnostics. Inspect page metadata, never page contents."""

import ctypes as c
import mmap
import ntpath
from collections import Counter
from ctypes.wintypes import DWORD, HANDLE, LPWSTR

k32 = c.WinDLL("kernel32", use_last_error=True)
word = c.c_size_t
assert c.sizeof(word) == 8 and mmap.PAGESIZE == 4096


class Region(c.Structure):
    _fields_ = [
        ("base", word), ("allocation", word), ("allocation_protect", DWORD),
        ("partition", c.c_ushort), ("size", word), ("state", DWORD),
        ("protect", DWORD), ("kind", DWORD),
    ]


k32.K32QueryWorkingSet.argtypes = [HANDLE, c.c_void_p, DWORD]
k32.VirtualQueryEx.argtypes = [HANDLE, word, c.POINTER(Region), word]
k32.VirtualQueryEx.restype = word
k32.K32GetMappedFileNameW.argtypes = [HANDLE, word, LPWSTR, DWORD]


def private_pages(p):
    """Count resident, nonshareable pages by backing type at a diagnostic barrier."""
    # Bounded to 128 MiB of resident pages, well above the minimal subjects.
    handle = int(p._handle)
    ws = (word * 32769)()
    if not k32.K32QueryWorkingSet(handle, ws, c.sizeof(ws)):
        raise c.WinError(c.get_last_error())
    # PSAPI_WORKING_SET_BLOCK has Shared at bit 8 and VirtualPage at bit 12.
    region = Region()
    kinds, images = Counter(), Counter()
    name = c.create_unicode_buffer(1024)
    for address in sorted(x & ~4095 for x in ws[1:ws[0]+1] if not x & 256):
        if address >= region.base + region.size:
            if k32.VirtualQueryEx(handle, address, c.byref(region), c.sizeof(region)) != c.sizeof(region):
                raise c.WinError(c.get_last_error())
            kind = {0x1000000: "image", 0x40000: "mapped", 0x20000: "private"}.get(
                region.kind, "other")
            if kind == "image":
                count = k32.K32GetMappedFileNameW(handle, address, name, len(name))
                image = ntpath.basename(name.value).lower() if 0 < count < len(name) else "unknown"
        kinds[kind] += 1
        if kind == "image":
            images[image] += 1
    return {"size": mmap.PAGESIZE, "resident": ws[0], "nonshareable": sum(kinds.values()),
            "by_mapping": dict(kinds), "image_pages": dict(images)}
