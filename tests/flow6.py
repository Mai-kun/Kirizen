"""Lead-only functional gate on the unattended dual-SDR fixture.

Run on prebuilt release binaries. No real scrolling, clipboard commands,
user settings, image retention or timing claims. The controller owns every
pixel of the scrolling target and changes only the synthetic viewport.
"""
import argparse
from contextlib import ExitStack
import json
from pathlib import Path

from editor45 import EDITOR, position
import modes45 as modes
import product
from product import a, check, require, r, until


CASES = ("cancel", "scroll", "picker", "history")
BROWSER = "KirizenHistory"
LEFT, TOP, WIDTH, HEIGHT, STEP = 300, 200, 320, 240, 80
X = LEFT + 1920


def foreground(p, name):
    def ready():
        require(p.poll() is None, "unexpected worker exit")
        h = r.find(name, None)
        if h and r.pid(h) == p.pid and product.visible(h) and r.fg() == h:
            return h
    return until(ready, "foreground " + name, 18)


def finish(p, row):
    r.record_exit(row, p)
    require(p.wait(timeout=3) == 0, "failed worker")


def save_editor(p, package, row):
    h = foreground(p, EDITOR)
    row["editor"] = a.snapshot(p)
    modes.keys(h, 17, 83)
    until(lambda: next(package.glob("*.png"), None), "editor save")
    until(lambda: not product.text(h).startswith("*"), "dirty after save")
    require(p.poll() is None and r.pid(h) == p.pid, "editor identity")
    check(r.send(h, 0x10, 0, 0))


def sample(p, h, expected):
    r.mouse(LEFT, TOP)
    until(lambda: modes.cursor() == (LEFT, TOP), "sample cursor")
    modes.keys(h, ord("P"))
    dialog = a.dialog(p, "Kirizen · Color")
    until(lambda: r.fg() == dialog, "picker foreground")
    blue, green, red = expected[0, 0, :3]
    for n, label in [(710, f"#{red:02X}{green:02X}{blue:02X}"),
                     (711, f"RGB({red}, {green}, {blue})")]:
        require(product.text(check(a.dlg_item(dialog, n))) == label, "sample mismatch")
    modes.keys(dialog, 27)


def scroll(p, package, scene, h, expected, row):
    modes.keys(h, ord("S"))
    prompt = a.dialog(p, "Kirizen")
    # Never send the global chords on a shortcut-conflict error.
    require(a.dlg_item(prompt, 1) and a.dlg_item(prompt, 2), "scroll startup")
    until(lambda: r.fg() == prompt, "scroll prompt focus")
    a.command(p, prompt, 1)
    until(lambda: not product.visible(prompt), "scroll prompt close")

    def control(key):
        require(p.poll() is None and not r.difference(r.read(*r.BOX), scene.pixels),
                "unsafe scroll input")
        modes.keys(scene.hwnd, 17, 18, key)

    until(lambda: not r.difference(r.read(*r.BOX), scene.pixels), "unsettled desktop")
    if r.fg() != scene.hwnd:
        r.focus(scene)
    row["first_frame"] = a.snapshot(p)
    if row["case"] == "cancel":
        control(0x74)  # Ctrl+Alt+F5
        return
    scene.pixels[TOP:TOP+HEIGHT, X:X+WIDTH] = expected[STEP:]
    scene._commit()
    until(lambda: not r.difference(r.read(*r.BOX), scene.pixels), "synthetic scroll")
    control(0x75)  # Ctrl+Alt+F6
    control(0x76)  # Ctrl+Alt+F7, queued after append
    product.wait_window(EDITOR, p)
    check(position(scene.hwnd, -2, 0, 0, 0, 0, 0x13))
    save_editor(p, package, row)
    row.update(offset=STEP, frames=2)


def capture(package, row, index):
    case = row["case"]
    with a.covered(index, row) as scene, r.spawn(a.APP, [], row) as (p, _):
        end = TOP + HEIGHT + (STEP if case == "scroll" else 0)
        expected = scene.pixels[TOP:end, X:X+WIDTH].copy()
        h = foreground(p, a.WINDOW)
        modes.expect_view(h, scene.pixels)
        if case == "picker":
            sample(p, h, expected)
        else:
            modes.gesture(h, [(LEFT, TOP), (LEFT + WIDTH - 1, TOP + HEIGHT - 1)])
            modes.expect_view(h, scene.pixels, [X, TOP, X + WIDTH, TOP + HEIGHT])
            if case in ("scroll", "cancel"):
                scroll(p, package, scene, h, expected, row)
            else:
                modes.keys(h, 17, 83)
        finish(p, row)
    if case not in ("picker", "cancel"):
        modes.verify_file(package, row, expected)
    require(not list(package.glob("*.png")), "unexpected export")
    return expected


def browser(package, store, expected, row, action):
    with a.covered(66, row) as scene:
        check(position(scene.hwnd, -2, 0, 0, 0, 0, 0x13))
        with r.spawn(a.APP, ["--history"], row) as (p, _):
            h = foreground(p, BROWSER)
            status = check(a.dlg_item(h, 608))
            until(lambda: product.text(status).startswith("Preview"), "history thumbnail")
            row["browser"] = a.snapshot(p)
            require(action in (602, 605, 606) and len(list(store.glob("kz-*.png"))) == 1
                    and product.text(check(a.dlg_item(h, 609))) == "Local history"
                    and store.parent == package == a.APP.parent and (package/"kirizen.portable").is_file()
                    and "history=true" in (package/"settings.ini").read_text(encoding="utf-8").splitlines(),
                    "disposable history only")
            a.command(p, h, action)
            if action == 602:
                save_editor(p, package, row)
            else:
                a.command(p, a.dialog(p, "Kirizen"), 6)  # IDYES in our worker only
                until(lambda: product.text(status) == "History is empty", "history cleanup")
                require(not list(store.glob("*.png")), "retained entry")
                modes.keys(h, 27)
            finish(p, row)
    if action == 602:
        modes.verify_file(package, row, expected)


def history(package, store, row):
    capture(package, row, 37)
    require(not store.exists(), "disabled history created storage")
    row["disabled_no_write"] = True
    with (package / "settings.ini").open("a", encoding="utf-8") as settings:
        settings.write("history=true\nhistory_limit=1\n")
    for index in (51, 52, 53):
        step = row[f"capture{index}"] = dict(case="record")
        expected = capture(package, step, index)
        require(len(list(store.glob("*.png"))) == 1, "retention count")
        if index == 52:
            # Exact decoded output proves the newest image survived pruning.
            browser(package, store, expected, row.setdefault("edit", dict(case="reload")), 602)
            browser(package, store, expected, row.setdefault("delete", {}), 605)
        elif index == 53:
            browser(package, store, expected, row.setdefault("clear", {}), 606)


def run(write, cases):
    a.ensure_idle()
    displays = r.monitor_details()
    require([(d["x"], d["y"], d["w"], d["h"], d["dpi"], d["rotation"], d["color"])
             for d in displays] == [(0, 0, 1920, 1080, 96, 0, "SDR"),
                                    (-1920, 0, 1920, 1080, 96, 0, "SDR")], "display configuration")
    with product.install() as package, ExitStack() as stack:
        stack.callback(a.user.SetCursorPos, *modes.cursor())
        write(dict(kind="host", displays=displays, freq=r.FREQ, sha256=r.digest(a.APP)))
        store = package / "Kirizen-History-v1"
        for case in cases:
            row = dict(kind="flow", case=case, status="failed")
            try:
                require(r.monitor_details() == displays and not store.exists(), "fixture changed")
                require(not any(r.find(name, None) for name in (EDITOR, BROWSER, a.WINDOW)),
                        "existing application")
                modes.settings(package, 0)
                if case == "history":
                    history(package, store, row)
                else:
                    capture(package, row, 37)
                    require(not store.exists(), "implicit history")
                row["status"] = "ok"
            except Exception as exc:
                row["failure"] = type(exc).__name__
                if type(exc) in (ValueError, TimeoutError):
                    row["detail"] = str(exc)[:65]
                raise
            finally:
                write(row)
                print(case, row["status"], flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--case", choices=CASES)
    args = parser.parse_args()
    with args.log.open("x", encoding="utf-8", newline="\n") as out:
        run(lambda row: print(json.dumps(row, separators=(",", ":")), file=out, flush=True),
            [args.case] if args.case else CASES)
