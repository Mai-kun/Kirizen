"""Isolated Windows clipboard fixture. Never open or inspect the interactive clipboard."""
import ctypes as c
from ctypes.wintypes import DWORD, HANDLE, LPCWSTR
from contextlib import contextmanager
import os
import struct
import subprocess
import sys
import uuid

user = c.WinDLL("user32", use_last_error=True)
kernel = c.WinDLL("kernel32", use_last_error=True)
gdi = c.WinDLL("gdi32", use_last_error=True)
PTR = c.c_void_p
PREFIX = "KirizenFixture_"


class Unavailable(OSError):
    """The host cannot create the private station. Never fall back to WinSta0."""


def api(library, name, result, *args):
    f = getattr(library, name)
    f.restype, f.argtypes = result, args
    return f


def checked(value):
    if not value:
        raise c.WinError(c.get_last_error())
    return value


get_station = api(user, "GetProcessWindowStation", HANDLE)
set_station = api(user, "SetProcessWindowStation", c.c_int, HANDLE)
get_info = api(user, "GetUserObjectInformationW", c.c_int, HANDLE, c.c_int, PTR, DWORD, PTR)


def station_name(station):
    buf = c.create_unicode_buffer(128)
    needed = DWORD()
    checked(get_info(station, 2, buf, c.sizeof(buf), c.byref(needed)))
    return buf.value


def require_private(expected):
    if not expected.startswith(PREFIX) or station_name(checked(get_station())) != expected:
        raise RuntimeError("private window station required")


@contextmanager
def isolated():
    """Pass only this station and desktop to children via the explicit handle list."""
    create = api(user, "CreateWindowStationW", HANDLE, LPCWSTR, DWORD, DWORD, PTR)
    desktop = api(user, "CreateDesktopW", HANDLE, LPCWSTR, PTR, PTR, DWORD, DWORD, PTR)
    previous = checked(get_station())
    name = PREFIX + uuid.uuid4().hex
    # CWF_CREATE_ONLY rejects an existing object. MAXIMUM_ALLOWED uses the logon token.
    station = create(name, 1, 0x02000000, None)
    if not station:
        raise Unavailable(None, "CreateWindowStationW", None, c.get_last_error())
    screen = None
    try:
        checked(set_station(station))
        try:
            require_private(name)
            screen = checked(desktop("Default", None, None, 0, 0x02000000, None))
        finally:
            checked(set_station(previous))
        for handle in (station, screen):
            os.set_handle_inheritable(handle, True)
        startup = subprocess.STARTUPINFO(lpAttributeList={"handle_list": [station, screen]})
        subprocess.run([sys.executable, "-B", __file__, name, "probe"], startupinfo=startup,
                       check=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
        yield name, startup
    finally:
        if screen:
            checked(api(user, "CloseDesktop", c.c_int, HANDLE)(screen))
        checked(api(user, "CloseWindowStation", c.c_int, HANDLE)(station))


def read_fixture(expected, width, height):
    require_private(expected)
    marker = checked(api(user, "RegisterClipboardFormatW", DWORD, LPCWSTR)(
        "ExcludeClipboardContentFromMonitorProcessing"))
    checked(api(user, "OpenClipboard", c.c_int, HANDLE)(None))
    try:
        data = api(user, "GetClipboardData", HANDLE, DWORD)
        checked(data(marker))
        dib = checked(data(8))
        stride = (width * 3 + 3) & ~3
        length = stride * height
        size = api(kernel, "GlobalSize", c.c_size_t, HANDLE)(dib)
        if size < 40 + length:
            raise ValueError("short DIB")
        ptr = checked(api(kernel, "GlobalLock", PTR, HANDLE)(dib))
        try:
            raw = c.string_at(ptr, 40 + length)
        finally:
            c.set_last_error(0)
            if not api(kernel, "GlobalUnlock", c.c_int, HANDLE)(dib) and c.get_last_error():
                raise c.WinError(c.get_last_error())
        if struct.unpack_from("<IiiHHI", raw) != (40, width, height, 1, 24, 0):
            raise ValueError("DIB format")
        # Expected padded bottom-up BGR for the final small indexed fixtures.
        reference = b"".join(b"".join(bytes((x, y, 37)) for x in range(width)).ljust(stride, b"\0")
                             for y in reversed(range(height)))
        if raw[40:] != reference:
            raise ValueError("DIB pixels or padding")
        # Exercise Windows synthesis of CF_BITMAP as a second consumer path.
        bitmap = checked(data(2))
        dc = checked(api(gdi, "CreateCompatibleDC", HANDLE, HANDLE)(None))
        try:
            info = c.create_string_buffer(44)
            struct.pack_into("<IiiHHI", info, 0, 40, width, -height, 1, 32, 0)
            buf = c.create_string_buffer(width * height * 4)
            read = api(gdi, "GetDIBits", c.c_int, HANDLE, HANDLE, DWORD, DWORD, PTR, PTR, DWORD)
            if read(dc, bitmap, 0, height, buf, info, 0) != height:
                raise ValueError("bitmap scanlines")
            for y in range(height):
                for x in range(width):
                    i = (y * width + x) * 4
                    if buf.raw[i:i+3] != bytes((x, y, 37)):
                        raise ValueError("bitmap pixel")
        finally:
            checked(api(gdi, "DeleteDC", c.c_int, HANDLE)(dc))
    finally:
        checked(api(user, "CloseClipboard", c.c_int)())


if __name__ == "__main__":
    if len(sys.argv) == 1:
        with isolated():
            print("Private station identity verified without clipboard access")
    else:
        require_private(sys.argv[1])
        if sys.argv[2] == "read":
            read_fixture(sys.argv[1], int(sys.argv[3]), int(sys.argv[4]))
