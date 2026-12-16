"""Disposable PMv2 test windows and external desktop checks. No pixel persistence."""

import ctypes as c
from ctypes import wintypes as wt
import os

import numpy as np


I, U, P, L = c.c_int, c.c_uint32, c.c_void_p, c.c_ssize_t
user = c.WinDLL("user32", use_last_error=True)
gdi = c.WinDLL("gdi32", use_last_error=True)
dwm = c.WinDLL("dwmapi", use_last_error=True)
kernel = c.WinDLL("kernel32", use_last_error=True)
shcore = c.WinDLL("shcore", use_last_error=True)


def api(lib, fn, result, *args):
    func = getattr(lib, fn)
    func.restype, func.argtypes = result, args
    return func


def check(ok):
    if not ok:
        raise c.WinError(c.get_last_error())
    return ok


def reference(w, h, index):
    """Top-down independent oracle. The fourth channel is reserved by GDI."""
    if not (1 <= w <= 8192 and 1 <= h <= 4320):
        raise ValueError("fixture dimensions")
    x, y = np.arange(w), np.arange(h)[:, None]
    pixels = np.empty((h, w, 4), dtype=np.uint8)
    pixels[:, :, 0] = x & 255
    pixels[:, :, 1] = y & 255
    pixels[:, :, 2] = ((x >> 8) + 17 * (y >> 8) + index) & 255
    pixels[:, :, 3] = 255
    return pixels


# Frozen 5x7 fixture specification shared with pixels.rs. Independent rasterizer
# unpacks six columns (five bits and a space) and scales by nearest neighbor.
_glyphs = {
    "S": [15, 16, 16, 14, 1, 1, 30], "I": [31, 4, 4, 4, 4, 4, 31],
    "Z": [31, 1, 2, 4, 8, 16, 31], "E": [31, 16, 16, 30, 16, 16, 31],
    "/": [1, 1, 2, 4, 8, 16, 16], "Р": [30, 17, 17, 30, 16, 16, 16],
    "А": [14, 17, 17, 31, 17, 17, 17], "З": [30, 1, 1, 14, 1, 1, 30],
    "М": [17, 27, 21, 21, 17, 17, 17], " ": [0] * 7,
    "0": [14, 17, 19, 21, 25, 17, 14], "1": [4, 12, 4, 4, 4, 4, 14],
    "2": [14, 17, 1, 2, 4, 8, 31], "3": [31, 2, 4, 2, 1, 17, 14],
    "4": [2, 6, 10, 18, 31, 2, 2], "5": [31, 16, 16, 30, 1, 17, 14],
    "6": [6, 8, 16, 30, 17, 17, 14], "7": [31, 1, 2, 4, 8, 8, 8],
    "8": [14, 17, 17, 14, 17, 17, 14], "9": [14, 17, 17, 15, 1, 2, 12],
    "x": [0, 0, 17, 10, 4, 10, 17],
}
_glyphs["Е"] = _glyphs["E"]


def expected_overlay(w, h, index, rect):
    source = reference(w, h, index)
    expected = source.copy()
    expected[:, :, :3] >>= 1
    l, t, r, b = rect
    if not (0 <= l <= r <= w and 0 <= t <= b <= h and w >= 304 and h >= 32):
        raise ValueError("invalid overlay geometry")
    if l < r and t < b:
        expected[t:b, l:r] = source[t:b, l:r]
        expected[[t, b - 1], l:r] = 255
        expected[t:b, [l, r - 1]] = 255
    expected[8:32, 8:304, :3] = 0
    label = f"SIZE/РАЗМЕР {r-l}x{b-t}"
    masks = np.array([_glyphs[ch] for ch in label], dtype=np.uint8).T
    bits = np.unpackbits(masks[:, :, None] << 1, axis=2)[:, :, 2:]
    stencil = bits.reshape(7, -1).repeat(2, 0).repeat(2, 1)
    expected[13:27, 12:12+stencil.shape[1], :3] = 255 * stencil[:, :, None]
    return expected


def monitor_details():
    """Windows SDK 26100 wingdi.h layouts, QDC_ONLY_ACTIVE_PATHS on x64."""
    path_count, mode_count = U(), U()
    sizes = api(user, "GetDisplayConfigBufferSizes", I, U, P, P)
    query = api(user, "QueryDisplayConfig", I, U, P, P, P, P, P)
    get_info = api(user, "DisplayConfigGetDeviceInfo", I, P)
    monitor_at = api(user, "MonitorFromPoint", P, wt.POINT, U)
    dpi = api(shcore, "GetDpiForMonitor", I, P, I, P, P)
    # DISPLAYCONFIG_PATH_INFO is 72 bytes. DISPLAYCONFIG_MODE_INFO has an
    # aligned 48-byte union after its 16-byte header. Reject topology races.
    code = sizes(2, c.byref(path_count), c.byref(mode_count))
    if code:
        raise c.WinError(code)
    paths = ((U * 18) * path_count.value)()
    modes = ((c.c_uint64 * 8) * mode_count.value)()
    code = query(2, c.byref(path_count), paths, c.byref(mode_count), modes, None)
    if code:
        raise c.WinError(code)
    result = []
    for path in paths[:path_count.value]:
        mode = (U * 16).from_buffer(modes[path[3]])
        if mode[0] != 1 or mode[1] != path[2] or mode[2:4] != path[:2]:
            raise RuntimeError("unexpected source mode")
        x, y = I(mode[7]).value, I(mode[8]).value
        hmon = check(monitor_at(wt.POINT(x, y), 0))
        dx, dy = U(), U()
        scale = dx.value if dpi(hmon, 0, c.byref(dx), c.byref(dy)) == 0 else None
        # DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2 on the target endpoint.
        color = (U * 9)(15, 36, *path[5:8])
        active = None if get_info(color) != 0 else {0: "SDR", 1: "WCG", 2: "HDR"}.get(color[8])
        result.append(dict(x=x, y=y, w=mode[4], h=mode[5], dpi=scale,
                           rotation=(path[10] - 1) * 90, color=active,
                           hz=path[12] / path[13] if path[13] else None,
                           adapter_luid=[I(path[1]).value, path[0]],
                           source=path[2], target=path[7]))
    return sorted(result, key=lambda m: (m["x"] != 0 or m["y"] != 0, m["x"], m["y"]))


def monitors():
    return [(m["x"], m["y"], m["w"], m["h"], m["hz"]) for m in monitor_details()]


get_dc = api(user, "GetDC", P, P)
release_dc = api(user, "ReleaseDC", I, P, P)
create_dc = api(gdi, "CreateCompatibleDC", P, P)
delete_dc = api(gdi, "DeleteDC", I, P)
create_dib = api(gdi, "CreateDIBSection", P, P, P, U, P, P, U)
select_object = api(gdi, "SelectObject", P, P, P)
delete_object = api(gdi, "DeleteObject", I, P)
blit = api(gdi, "BitBlt", I, P, I, I, I, I, P, I, I, U)
draw = api(gdi, "SetDIBitsToDevice", I, P, I, I, U, U, I, I, U, U, P, P, U)
flush = api(gdi, "GdiFlush", I)


def info(w, h):
    if not (1 <= w <= 8192 and 1 <= h <= 4320):
        raise ValueError("DIB dimensions")
    # BITMAPINFOHEADER with one plane, 32 bpp, BI_RGB, negative height.
    return (I * 10)(40, w, -h, 1 | (32 << 16))


def read(x, y, w, h):
    """Sample a controlled on-screen rectangle. Does not prove physical scanout."""
    header = info(w, h)
    bits = P()
    screen = check(get_dc(None))
    dc = bitmap = old = None
    try:
        dc = check(create_dc(screen))
        bitmap = check(create_dib(screen, header, 0, c.byref(bits), None, 0))
        old = check(select_object(dc, bitmap))
        check(blit(dc, 0, 0, w, h, screen, x, y, 0x00CC0020))
        check(flush())
        # Copy synchronously before deselecting and releasing the DIB.
        view = (c.c_uint8 * (w * h * 4)).from_address(check(bits.value))
        return np.ctypeslib.as_array(view).reshape(h, w, 4).copy()
    finally:
        if old:
            select_object(dc, old)
        if dc:
            delete_dc(dc)
        if bitmap:
            delete_object(bitmap)
        release_dc(None, screen)


proc = c.WINFUNCTYPE(L, P, U, c.c_size_t, L)
default = api(user, "DefWindowProcW", L, P, U, c.c_size_t, L)
begin = api(user, "BeginPaint", P, P, P)
end = api(user, "EndPaint", I, P, P)
invalidate = api(user, "InvalidateRect", I, P, P, I)
update = api(user, "UpdateWindow", I, P)
move = api(user, "SetWindowPos", I, P, P, I, I, I, I, U)
destroy = api(user, "DestroyWindow", I, P)
create = api(user, "CreateWindowExW", P, U, c.c_wchar_p, c.c_wchar_p, U,
             I, I, I, I, P, P, P, P)
attribute = api(dwm, "DwmSetWindowAttribute", I, P, U, P, U)
_windows = {}


@proc
def paint(hwnd, msg, wp, lp):
    scene = _windows.get(hwnd)
    if msg == 0x82:  # WM_NCDESTROY, including owned-popup teardown
        _windows.pop(hwnd, None)
    if scene is not None and msg == 0x0F:
        # PAINTSTRUCT (72 bytes on x64), owned until EndPaint. Never let a
        # Python exception escape through the window procedure.
        state = (c.c_uint64 * 9)()
        dc = begin(hwnd, state)
        try:
            h, w, _ = scene.pixels.shape
            if not dc or draw(dc, 0, 0, w, h, 0, 0, 0, h, scene.pixels.ctypes.data, info(w, h), 0) <= 0:
                scene.failed = True
        except Exception:
            scene.failed = True
        finally:
            end(hwnd, state)
        return 0
    return default(hwnd, msg, wp, lp)


class WindowClass(c.Structure):
    _fields_ = [("style", U), ("proc", proc), ("extra", I), ("window", I),
                ("instance", P), ("icon", P), ("cursor", P), ("brush", P),
                ("menu", c.c_wchar_p), ("name", c.c_wchar_p)]


_class = WindowClass(name=f"KirizenFixture{os.getpid()}", proc=paint)


def pump():
    msg = wt.MSG()
    while user.PeekMessageW(c.byref(msg), None, 0, 0, 1):
        user.DispatchMessageW(c.byref(msg))


class Scene:
    """Controller-thread-only HWND. Explicitly close each fixture in finally."""

    def __init__(self, x, y, w, h, index, owner=0):
        if not _class.instance:
            _class.instance = api(kernel, "GetModuleHandleW", P, P)(None)
            check(api(user, "RegisterClassW", c.c_ushort, P)(c.byref(_class)))
        self.x, self.y, self.index = x, y, index
        self.failed = False
        self.pixels = reference(w, h, index)
        # TOPMOST | TOOLWINDOW | NOACTIVATE. Only this process's own DWM
        # attributes are touched. No persistent desktop or display changes.
        self.hwnd = check(create(0x08000088, _class.name, "", 0x80000000,
                                 x, y, w, h, owner, None, _class.instance, None))
        _windows[self.hwnd] = self
        try:
            for key in (3, 33):  # disable transitions, do not round corners
                check(attribute(self.hwnd, key, c.byref(I(1)), 4) == 0)
            self._show()
        except BaseException:
            self.close()
            raise

    def _show(self):
        h, w, _ = self.pixels.shape
        check(move(self.hwnd, -1, self.x, self.y, w, h, 0x0050))
        self._commit()

    def _commit(self):
        check(invalidate(self.hwnd, None, 0))
        check(update(self.hwnd))
        check(flush())
        check(dwm.DwmFlush() == 0)
        if self.failed or self.hwnd not in _windows:
            raise RuntimeError("fixture paint or lifetime failure")

    def resize(self, w, h):
        self.pixels = reference(w, h, self.index)
        self._show()

    def change(self, index, clock=None):
        h, w, _ = self.pixels.shape
        self.index = index
        self.pixels = reference(w, h, index)
        paint_start = clock() if clock else None
        self._commit()
        return paint_start

    def close(self):
        if _windows.get(self.hwnd) is self:
            check(destroy(self.hwnd))
        self.pixels = None
