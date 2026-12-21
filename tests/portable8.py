"""Lead-only portable smoke test. Use the local final ZIP and a new JSONL path.

Requires matching target/release binaries, an idle 96 DPI dual-SDR fixture
and free Ctrl+Alt+F8/F9. No Apply, output, recording or clipboard commands.
"""
import argparse
import ctypes as c
from ctypes import wintypes as wt
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import zipfile

from controls7 import RECORDER, REGION
from editor45 import (a, r, gate, api, user, P, I, U, check, require, until, pid,
                      fg, EDITOR, position, dpi, enabled, source)
from visual6 import dimensions, owned, render
from visual7 import configure


FILES = {
    "kirizen.exe": a.BIN,
    "kirizen-settings.exe": a.BIN,
    "kirizen-listener.exe": a.BIN,
    "kirizen-recorder.exe": a.BIN,
    "LICENSE": a.ROOT,
    "THIRD_PARTY_NOTICES.txt": a.ROOT,
    "USAGE.md": a.ROOT / "packaging",
    "kirizen.portable": None,
}


def extract(archive, root, row):
    row["sha256"] = r.digest(archive)
    hashes = {}
    with zipfile.ZipFile(archive) as z:
        require([i.orig_filename for i in z.infolist()] == list(FILES), "ZIP members")
        for name, base in FILES.items():
            path = root / name
            expected = (base / name).read_bytes() if base else b""
            if name == "THIRD_PARTY_NOTICES.txt":
                sys.path.insert(0, str(a.ROOT / "packaging"))
                from notices import assemble
                expected = assemble()
            require(z.getinfo(name).file_size == len(expected), "ZIP member size")
            # Only create regular files by known names. Never honor ZIP attributes.
            with path.open("xb") as out:
                out.write(z.read(name))
            hashes[name] = r.digest(path)
            require(hashes[name] == hashlib.sha256(expected).hexdigest(), "payload mismatch")
    manifest = archive.with_name("manifest.json")
    row["manifest"] = manifest.is_file()
    if row["manifest"]:
        data = json.loads(manifest.read_text("utf8"))
        require(data["artifacts"][archive.name] == row["sha256"] and
                data["payload"] == {k: hashes[k] for k, v in FILES.items() if v},
                "candidate manifest mismatch")
    row["payload"] = hashes


def endpoint_counts(p):
    """Owner-PID table snapshots only. Retain neither addresses nor other PIDs."""
    helper = c.WinDLL("iphlpapi")
    observed = {}
    require(p.poll() is None, "lost process")
    # AF_INET and AF_INET6 OWNER_PID records contain only DWORDs and
    # address bytes. PID is the last DWORD of each row on both ABIs.
    for name, kind, sizes in [("Tcp", 5, (24, 56)), ("Udp", 1, (12, 28))]:
        read = api(helper, "GetExtended" + name + "Table", U, P, P, I, U, U, U)
        for family, width in zip((2, 23), sizes):
            size = U()
            for _ in range(4):
                require(size.value <= 16 << 20, "unexpected IP table extent")
                data = c.create_string_buffer(size.value) if size.value else None
                code = read(data, c.byref(size), False, family, kind, 0)
                if code != 122:
                    break
            require(code == 0 and data and len(data) >= 4, "IP table unavailable")
            count = U.from_buffer(data).value
            require(4 + count*width <= len(data), "short IP table")
            observed[name + ("4" if family == 2 else "6")] = sum(
                U.from_buffer(data, i*width).value == p.pid for i in range(1, count+1))
    require(p.poll() is None, "lost process")
    return observed


def token_status():
    # A filtered administrator token alone does not qualify a standard account.
    advapi = c.WinDLL("advapi32", use_last_error=True)
    open_token = api(advapi, "OpenProcessToken", I, P, U, P)
    info = api(advapi, "GetTokenInformation", I, P, U, P, U, P)
    token = P()
    check(open_token(P(-1), 8, c.byref(token)))  # current process, TOKEN_QUERY
    try:
        def field(kind):
            value, size = U(), U()
            check(info(token, kind, c.byref(value), 4, c.byref(size)))
            require(size.value == 4, "token field size")
            return value.value

        elevation_type = {1: "default", 2: "full", 3: "limited"}[field(18)]
        elevated = bool(field(20))
        admin = bool(api(c.WinDLL("shell32"), "IsUserAnAdmin", I)())
        return dict(elevated=elevated, elevation_type=elevation_type, admin_enabled=admin,
                    standard_user=elevation_type == "default" and not elevated and not admin)
    finally:
        check(r.dispose(token))


def last_input():
    state = (U * 2)(8, 0)
    check(user.GetLastInputInfo(state))
    return state[1]


def shortcuts(free):
    for key in (119, 120):
        bound = gate.bind_capture(key)
        error = c.get_last_error()
        if bound:
            gate.release()
        require(bool(bound) == free and (bound or error == 1409), "shortcut registration")


def desktop(root, write):
    displays = r.monitor_details()
    require([(d["x"], d["y"], d["w"], d["h"], d["dpi"], d["rotation"], d["color"])
             for d in displays] == [(0, 0, 1920, 1080, 96, 0, "SDR"),
                                    (-1920, 0, 1920, 1080, 96, 0, "SDR")], "display configuration")
    for klass in (gate.SETTINGS, gate.LISTENER, EDITOR, RECORDER, REGION, "KirizenDelay"):
        require(not r.find(klass, None), "existing application")
    configure(root, "light", exports=True)
    png = root / "Тест изображения.png"
    image = source(png)[:, :, ::-1]
    original = {p.name: r.digest(p) for p in root.iterdir()}
    a.ensure_idle()
    shortcuts(True)
    cursor = wt.POINT()
    check(r.cursor(c.byref(cursor)))
    stamp = None
    try:
        # Only the existing fixture focus procedure uses SendInput. After that
        # all commands go directly to windows owned by our pinned processes.
        with a.covered(37, {}) as scene:
            stamp = last_input()

            def guard():
                r.unheld(*r.modifiers, 1, 2, 4)
                require(last_input() == stamp and not scene.failed, "desktop activity")

            cases = [
                (gate.LISTENER, "kirizen-listener.exe", []),
                (a.WINDOW, "kirizen.exe", []),
                (gate.SETTINGS, "kirizen-settings.exe", []),
                (EDITOR, "kirizen.exe", ["--open", png]),
                (RECORDER, "kirizen-recorder.exe", []),
            ]
            for klass, name, args in cases:
                row = dict(kind=klass, status="failed")
                try:
                    guard()
                    until(lambda: fg() == scene.hwnd, "lost fixture")
                    if klass == gate.SETTINGS:
                        # Allow ordinary non-topmost windows over our cover.
                        check(position(scene.hwnd, -2, 0, 0, 0, 0, 0x13))
                    require(r.monitor_details() == displays, "display changed")
                    def covered():
                        guard()
                        require(fg() == scene.hwnd, "lost fixture")
                        return not r.difference(r.read(*r.BOX), scene.pixels)

                    until(covered, "incomplete fixture", 2)
                    guard()
                    require(fg() == scene.hwnd and not r.find(klass, None), "unsafe activation")
                    with r.spawn(root / name, args, row) as (p, _):
                        if klass == gate.LISTENER:
                            h = until(lambda: r.find(klass, None), "listener endpoint")
                            require(p.poll() is None and pid(h) == p.pid and not gate.visible(h)
                                    and fg() == scene.hwnd, "unexpected listener")
                            shortcuts(False)
                            row["shortcuts_registered"] = True
                        else:
                            h = gate.wait_window(klass, p)
                            until(lambda: fg() == h, "foreground")
                            guard()
                            require(dpi(h) == 96, "unsupported DPI")
                            inspect(p, h, row, scene, image)
                            owned(p, h)
                        row["endpoints"] = endpoint_counts(p)
                        guard()
                        a.dismiss(p, h)
                        require(p.wait(timeout=5) == 0 and not r.find(klass, None), "exit")
                    if klass == gate.LISTENER:
                        shortcuts(True)
                        row["shortcuts_released"] = True
                    guard()
                    require({p.name: r.digest(p) for p in root.iterdir()} == original,
                            "portable directory changed")
                    row["status"] = "ok"
                finally:
                    write(row)
    finally:
        if stamp is not None and last_input() == stamp:
            check(user.SetCursorPos(cursor.x, cursor.y))


def inspect(p, h, row, scene, image):
    def control(n):
        owned(p, h)
        item = check(a.dlg_item(h, n))
        require(pid(item) == p.pid and gate.visible(item), "unexpected control")
        return item

    owned(p, h)
    if row["kind"] == a.WINDOW:
        require(dimensions(h) == r.BOX, "overlay geometry")
        a.verify_scene(scene)
        row.update(overlay_rgb_except_hints=True, cancel="WM_CLOSE")
    elif row["kind"] == gate.SETTINGS:
        require(gate.text(control(100)) == "General" and
                gate.msg(control(110), 0x147, 0, None) == 1, "portable language")
        require(all(gate.msg(control(n), 0xF0, 0, None) == 0 for n in (111, 112)),
                "listener or tray enabled")
        row.update(language="english", resident=False, tray=False)
    elif row["kind"] == EDITOR:
        _, _, width, height = dimensions(h)
        rows, cols = image.shape[:2]
        left, top = 196 + (width-208-cols)//2, 112 + (height-144-rows)//2
        a.command(p, h, 125)  # Actual size
        until(lambda: r.np.array_equal(render(p, h)[top:top+rows, left:left+cols], image),
              "editor source pixels")
        row["exact_png_pixels"] = cols * rows
    elif row["kind"] == RECORDER:
        require(enabled(control(100)) and not enabled(control(101))
                and not enabled(control(102)), "recorder busy")
        for n in (16, 18):
            require(gate.msg(control(n), 0x147, 0, None) == 0
                    and not gate.msg(control(n), 0x157, 0, None), "audio not off")
        row.update(idle=True, audio_off=True)


def run(archive, write):
    write(dict(kind="host", windows_build=sys.getwindowsversion().build,
               freq=a.FREQ, **token_status()))
    with tempfile.TemporaryDirectory(prefix="Киризен portable ", dir=a.ROOT / "target") as tmp:
        root = Path(tmp)
        row = dict(kind="archive", status="failed")
        try:
            extract(archive, root, row)
            row["status"] = "ok"
        finally:
            write(row)
        desktop(root, write)
    require(not root.exists(), "portable directory survived cleanup")
    write(dict(kind="end", status="ok", temporary_directory_removed=True))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("archive", type=Path)
    cli.add_argument("log", type=Path)
    opts = cli.parse_args()
    with opts.log.open("x", encoding="utf8", newline="\n") as log:
        def record(row):
            print(json.dumps(row, separators=(",", ":")), file=log, flush=True)

        try:
            run(opts.archive, record)
        except Exception as exc:
            record(dict(kind="end", status="failed", error=type(exc).__name__))
            raise
