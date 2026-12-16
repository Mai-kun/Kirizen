"""External SendInput and desktop-read probes on a covered x64 test desktop."""
import ctypes as c
from ctypes import wintypes as wt
import os
from pathlib import PureWindowsPath
import time

from fixture import api, pump, read
from observer import FREQ, qpc

user = c.WinDLL("user32", use_last_error=True)
kernel = c.WinDLL("kernel32", use_last_error=True)
P, U, I = c.c_void_p, c.c_uint32, c.c_int32


class Keyboard(c.Structure):
    _fields_ = [("vk", c.c_ushort), ("scan", c.c_ushort), ("flags", U),
                ("time", U), ("extra", c.c_size_t)]


class Mouse(c.Structure):
    _fields_ = [("x", I), ("y", I), ("data", U), ("flags", U),
                ("time", U), ("extra", c.c_size_t)]


class Payload(c.Union):
    _fields_ = [("key", Keyboard), ("mouse", Mouse)]


class Input(c.Structure):
    _fields_ = [("kind", U), ("data", Payload)]


if c.sizeof(Input) != 40:
    raise RuntimeError("x64 INPUT layout required")

send = api(user, "SendInput", U, U, P, I)
held = api(user, "GetAsyncKeyState", c.c_short, I)
metric = api(user, "GetSystemMetrics", I, I)
modifiers = (0x10, 0x11, 0x12, 0x5B, 0x5C)


def unheld(*keys):
    if any(held(k) & 0x8000 for k in keys):
        raise RuntimeError("test input already held")


def chord(*keys):
    """Submit one contiguous sequence. Release only keys inserted on a short write."""
    if not 1 <= len(keys) <= 4 or any(not 1 <= k <= 254 for k in keys):
        raise ValueError("invalid test chord")
    unheld(*modifiers, *keys)
    if len(keys) > 1:
        unheld(1, 2, 4)
    group = (Input * (2 * len(keys)))()
    for i, vk in enumerate(keys):
        extended = int(vk in (0x5B, 0x5C, 0x25, 0x26, 0x27, 0x28))
        group[i] = Input(1, Payload(key=Keyboard(vk, 0, extended)))
        group[-1-i] = Input(1, Payload(key=Keyboard(vk, 0, extended | 2)))
    start = qpc()
    sent = send(len(group), group, c.sizeof(Input))
    end = qpc()
    if sent != len(group):
        left = min(sent, len(group) - sent)
        if left:
            send(left, c.byref(group, (len(group) - left) * c.sizeof(Input)), c.sizeof(Input))
        raise RuntimeError("incomplete test chord")
    return start, end


def mouse(x, y, action="move"):
    """Send an absolute event at the center of the requested virtual desktop pixel."""
    if action != "up":
        unheld(*modifiers, 2, 4)
    if action == "down":
        unheld(1)
    dx, dy = x - metric(76), y - metric(77)
    w, h = metric(78), metric(79)
    if not (0 <= dx < w <= 32767 and 0 <= dy < h <= 32767):
        raise ValueError("outside test desktop")
    flags = 0xC001 | {"move": 0, "down": 2, "up": 4}[action]
    data = Mouse(((2 * dx + 1) << 15) // w, ((2 * dy + 1) << 15) // h, 0, flags)
    entry = Input(0, Payload(mouse=data))
    start = qpc()
    sent = send(1, c.byref(entry), c.sizeof(Input))
    end = qpc()
    if sent != 1:
        raise RuntimeError("incomplete test pointer")
    return start, end


foreground = api(user, "GetForegroundWindow", P)
at = api(user, "WindowFromPoint", P, wt.POINT)
owner = api(user, "GetWindowThreadProcessId", U, P, P)
get_class = api(user, "GetClassNameW", I, P, P, I)
open_process = api(kernel, "OpenProcess", P, U, I, U)
image = api(kernel, "QueryFullProcessImageNameW", I, P, U, P, P)
close = api(kernel, "CloseHandle", I, P)
snippers = {"snippingtool.exe", "screenclippinghost.exe", "screensketch.exe"}
anchor, target = (348, 455), (923, 825)


def _pid(hwnd):
    pid = U()
    if hwnd:
        owner(hwnd, c.byref(pid))
    return pid.value


def _front(ref, hit=False):
    """Keep unknown processes and titles out of the evidence."""
    hwnd = foreground()
    pid = _pid(hwnd)
    if not pid or hit and _pid(at(wt.POINT(*anchor))) != pid:
        return False
    handle = open_process(0x1000, False, pid)
    if not handle:
        return False
    try:
        buf = c.create_unicode_buffer(1024)
        n = U(len(buf))
        if not image(handle, 0, buf, c.byref(n)):
            return False
        exe = PureWindowsPath(buf.value).name.lower()
        if ref:
            return exe in snippers
        return (exe == "region.exe" and get_class(hwnd, buf, len(buf))
                and buf.value == "KirizenRegion")
    finally:
        close(handle)


def _markers(index, phase, ref, diagnostic=None):
    """One desktop read across the seam. Never retain measured RGB."""
    # 2 left and 2 right exterior points, 2 right interior points.
    strip = read(-80, 710, 625, 1)
    exterior_dim = interior_dim = interior_source = interior_near = 0
    valid = True
    for x in (-80, -48, 8, 40, 512, 544):
        i = x + 1920
        src = (i & 255, 710 & 255, (index + (i >> 8) + 34) & 255)
        rgb = tuple(map(int, strip[0, x + 80, :3]))
        if not ref:
            dim = rgb == tuple(v >> 1 for v in src)
        else:
            # Unknown reference tint. Require attenuation consistent with
            # black blending, 10–96% retention, tolerance 4 levels per channel.
            scale = rgb[1] / src[1]
            dim = (0.1 <= scale <= 0.96
                   and all(abs(a - b * scale) <= 4 for a, b in zip(rgb, src)))
        expected_source = phase == "restored" or phase == "drag" and x >= 512
        valid &= (rgb == src if expected_source else dim)
        if diagnostic is not None:
            if x < 512:
                exterior_dim += int(dim)
            else:
                interior_source += int(rgb == src)
                interior_dim += int(dim)
                interior_near += int(all(abs(a - b) <= 2 for a, b in zip(rgb, src)))
    if diagnostic is not None:
        # A near-source sample cannot substitute for either exact match.
        diagnostic.update(exterior_dim=exterior_dim, interior_dim=interior_dim,
                          interior_source=interior_source, interior_near=interior_near)
    return valid


def _wait(row, index, ref, drag):
    prefix, result = ("response", "response") if drag else ("vis", "visible")
    deadline = time.monotonic() + (1 if drag else 5)
    row[prefix + "_misses"] = 0
    while time.monotonic() < deadline:
        pump()
        start = qpc()
        details = {} if drag and "steps" in row else None
        match = _markers(index, "drag" if drag else "dim", ref, details)
        end = qpc()
        if details is not None:
            row["last_classification"] = details
            if details["exterior_dim"] == 4 and details["interior_near"] == 2:
                row.setdefault("near_response", end)
        if match:
            row[prefix + "_start"] = start
            row[result] = end
            return
        row[prefix + "_last_miss"] = start
        row[prefix + "_misses"] += 1
    raise TimeoutError("reference selection" if drag else "reference dim")


def _cancel(row, index, ref):
    deadline = time.monotonic() + 2
    while time.monotonic() < deadline:
        pump()
        if not _front(ref):
            if _markers(index, "restored", ref):
                row["dismissed"] = qpc()
                return
        elif "cancel_start" not in row:
            row["cancel_start"], row["cancel_end"] = chord(0x1B)
        elif qpc() - row["cancel_end"] > FREQ // 2 and "retry_cancel" not in row:
            row["retry_cancel"] = chord(0x1B)
        time.sleep(0.005)
    raise TimeoutError("dismissal not confirmed")


def compare(row, index, ref, fixed=False):
    """Use only externally observable events. Abort the drag before button-up."""
    row["points"] = [*anchor, *target]
    if tuple(metric(i) for i in range(76, 80)) != (-1920, 0, 3840, 1080):
        raise RuntimeError("pilot requires paired 1080p displays")
    if (_pid(foreground()) != os.getpid() or _pid(at(wt.POINT(*anchor))) != os.getpid()
            or not _markers(index, "restored", ref)):
        raise RuntimeError("unsafe pilot precondition")
    pressed = False
    pair = row["pair"]
    row["delay_ms"] = 0 if fixed else (0, 4, 8, 0, 10, 20, 40, 80, 120, 160)[pair]
    if fixed or pair >= 3:
        row["preposition"] = mouse(*anchor)
        row["steps"] = []
    keys = (0x5B, 0x10, 0x53) if ref else (0x11, 0x12, 0x77)
    row["request"], row["launched"] = chord(*keys)
    try:
        _wait(row, index, ref, False)
        if row["delay_ms"]:
            time.sleep(row["delay_ms"] / 1000)
        if not _front(ref, hit=True):
            raise RuntimeError("pilot foreground or hit-test mismatch")
        row["down_start"], row["down_end"] = mouse(*anchor, "down")
        pressed = True
        # Separate diagnostic stratum after three initial reference misses.
        # Neither intermediate rectangle contains the y=710 interior probes.
        if fixed or pair >= 3:
            for point in ((554, 584), (726, 691)):
                time.sleep(.012)
                if not _front(ref):
                    raise RuntimeError("pilot foreground lost")
                row["steps"].append(mouse(*point))
            time.sleep(.012)
        if not _front(ref):
            raise RuntimeError("pilot foreground lost")
        row["move_start"], row["move_end"] = mouse(*target, "move")
        _wait(row, index, ref, True)
    finally:
        try:
            _cancel(row, index, ref)
        finally:
            if pressed:
                # Never leave a synthetic button held. If dismissal could not
                # be proved, reduce the rectangle to its anchor before release.
                if "dismissed" not in row:
                    try:
                        mouse(*anchor, "move")
                    finally:
                        mouse(*anchor, "up")
                else:
                    mouse(*target, "up")
    if "cancel_start" not in row:
        raise RuntimeError("unconfirmed cancellation")
    row["status"] = "ok"
