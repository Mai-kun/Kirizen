"""Run a bounded series on the local interactive desktop. No raw image output."""
import argparse
from contextlib import ExitStack, closing
import json
from pathlib import Path
import subprocess
import time

from probe import background, qpc, require, sample, subject
from fixture import Scene, expected_overlay, monitor_details, pump, read
import numpy as np


def difference(actual, expected):
    require(actual.shape == expected.shape, "shape")
    # Ignore reserved X. No RGB tolerance or edge exclusions.
    mask = np.bitwise_xor(actual.view(np.uint32), expected.view(np.uint32))
    return int(np.count_nonzero(mask & 0x00ffffff))


def capture(row, scene):
    kind, case = row["backend"], row["case"]
    x, y, w, h = row["box"]
    index = row["index"]
    with ExitStack() as stack:
        if case in ("occluded", "popup", "popup_include"):
            owner = scene.hwnd if case.startswith("popup") else 0
            cover = (x + (w - 80 if owner else 80), y + 90, 160, 120)
            other = stack.enter_context(closing(Scene(*cover, index + 47, owner)))
            row["cover_bad"] = difference(read(*cover), other.pixels)
            require(row["cover_bad"] == 0, "cover not visible")
        with subject(row, [kind, case, x, y, w, h, scene.hwnd, index]) as channel:
            for _ in range(3):
                event = channel.get()
                if event["event"] == "result":
                    row["result"] = event
                    break
                stamp = 0
                if event["event"] == "transition":
                    row["transition"] = event
                    if case == "change":
                        stamp = event["paint_start"] = scene.change(index + 1, qpc)
                    elif case == "resize":
                        scene.resize(w - 64, h - 64)
                    elif case == "close":
                        scene.close()
                    else:
                        raise ValueError("unexpected transition")
                    event["resume"] = qpc()
                elif event["event"] == "sample":
                    row["sample"] = sample(channel.p)
                else:
                    raise ValueError("capture protocol")
                channel.p.stdin.write(f"{stamp}\n".encode("ascii"))
                channel.p.stdin.flush()
    result = row["result"]
    require(result["pid"] == row["pid"], "capture PID")
    if case == "inject_loss":
        require(result.get("hr") == "887A0026" and result.get("released"), "injected loss")
        return
    if result.get("hr") in ("800705B4", "887A0027"):
        raise TimeoutError
    require("hr" not in result, "API error")
    require(result.get("bad") == 0 and result.get("initial_bad", 0) == 0, "incorrect frame")
    require(case != "close" or result.get("closed"), "missing closure")


def visible(frame, box, rect, index, full):
    """Bound a matching desktop sample. Never infer physical scanout."""
    x, y, w, h = box
    if rect[2]:
        i, j = rect[2] - 1, rect[3] - 1
        color = (255, 255, 255)
    else:
        i, j = w - 61, h - 99
        color = ((i & 255) >> 1, (j & 255) >> 1,
                 ((index + (i >> 8) + 17 * (j >> 8)) & 255) >> 1)
    frame["attempts"] = 0
    deadline = time.perf_counter() + 1
    while time.perf_counter() < deadline:
        start = qpc()
        found = tuple(read(x + i, y + j, 1, 1)[0, 0, :3]) == color
        end = qpc()
        frame["attempts"] += 1
        if found:
            frame.update(marker_start=start, marker=end)
            break
        frame["miss_start"] = start
        pump()
    else:
        raise TimeoutError
    if full:
        frame["check_start"] = qpc()
        pixels = read(x, y, w, h)
        frame["check_end"] = qpc()
        frame["bad"] = difference(pixels, expected_overlay(w, h, index, rect))
        require(frame["bad"] == 0, "overlay RGB")


def overlay(row):
    x, y, w, h = row["box"]
    case = row["case"]
    index = row["index"]
    frames = row["frames"] = []
    with subject(row, [row["backend"], x, y, w, h, index]) as channel:
        ready = row["ready"] = channel.get()
        require(ready["event"] == "ready" and ready["pid"] == row["pid"], "overlay startup")
        hwnd = ready.pop("hwnd")
        # In fast trials probe the handler immediately. In visual trials keep
        # the initial state fixed until independently observed.
        if case == "visual":
            visible(ready, row["box"], [0]*4, index, True)

        def post(message, key, a, b, rect, check=False):
            event = channel.send(hwnd, message, key, (b << 16) | a)
            frames.append(event)
            require(event["event"] == "frame" and event["rect"] == rect, "selection")
            if event["changed"] and (case != "pace" or check):
                visible(event, row["box"], rect, index, check)

        u, v = w // 4, h // 4
        post(0x201, 1, u, v, [u, v, u+1, v+1])
        moves = {"pace": 48, "visual": 24}.get(case, 4)
        for n in range(1, moves + 1):
            a = u + (w//2) * n // moves
            b = v + (h//2) * n // moves
            rect = [u, v, a+1, b+1]
            post(0x200, 1, a, b, rect, n == moves and case != "fast")
        post(0x202, 0, a, b, rect)
        post(0x100, 0x27, 0, 0, [u+1, v, a+2, b+1], case != "fast")
        if row["diagnostic"]:
            row["sample"] = sample(channel.p)
            start = row["idle_start"] = channel.send(hwnd, 0x802a)
            time.sleep(0.5)
            stop = row["idle_end"] = channel.send(hwnd, 0x802a)
            row["rest"] = sample(channel.p)
            require(start["presents"] == stop["presents"], "unexpected idle redraw")
        row["cancel"] = channel.send(hwnd, 0x100, 0x1b)
        require(row["cancel"]["event"] == "exit", "cancel")


def schedule(suite, count):
    if suite == "pair":
        for n in range(count):
            yield "wgc", "pair", "span", n, False
    elif suite == "recovery":
        for n in range(count):
            yield "dxgi", "change", "primary", n, False
            yield "wgc", "static", "primary", n, True
            yield "window", "resize", "window", n, False
            yield "window", "close", "window", n, False
    elif suite == "capture":
        kinds = ["gdi", "dxgi", "wgc"]
        for n in range(count):
            for backend in kinds[n%3:] + kinds[:n%3]:
                yield backend, "static", "primary", n, False
    elif suite == "overlay":
        for n in range(count):
            for backend in (("dib", "flip") if n%2 == 0 else ("flip", "dib")):
                yield backend, "fast", "primary", n, False
    else:
        for backend in ("gdi", "dxgi", "wgc"):
            for screen in ("primary", "secondary"):
                yield backend, "static", screen, 0, True
            yield backend, "change", "primary", 0, False
        yield "gdi", "static", "span", 0, True
        yield "dxgi", "inject_loss", "primary", 0, False
        for case in ("static", "occluded", "popup", "popup_include", "resize", "close"):
            yield "window", case, "window", 0, case == "static"
        if suite == "extended":
            for backend in ("dxgi", "wgc"):
                yield backend, "pair", "span", 0, False
        for screen in ("primary", "secondary", "span"):
            for backend in ("dib", "flip"):
                yield backend, "visual", screen, 0, True
                if suite == "extended":
                    yield backend, "pace", screen, 0, False


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suite", choices=["smoke", "capture", "overlay", "extended", "recovery", "pair"])
    parser.add_argument("output", type=Path)
    parser.add_argument("--count", type=int, default=30)
    parser.add_argument("--start", type=int, default=0, help="first sequence after a paused batch")
    parser.add_argument("--only", nargs="+")
    args = parser.parse_args()
    require(1 <= args.count <= 200, "trial count")
    displays = monitor_details()
    require(all(m["color"] == "SDR" and m["rotation"] == 0 for m in displays), "SDR only")
    p = displays[0]
    boxes = dict(primary=(0, 0, p["w"], p["h"]), window=(180, 160, 800, 600))
    if len(displays) == 2:
        s = displays[1]
        boxes["secondary"] = (s["x"], s["y"], s["w"], s["h"])
        if s["x"] == -s["w"] and s["y"] == 0 and p["h"] == s["h"]:
            boxes["span"] = (s["x"], 0, s["w"]+p["w"], p["h"])
    context = background()
    with args.output.open("x", encoding="utf-8", newline="\n") as out:
        for seq, (backend, case, screen, n, diagnostic) in enumerate(schedule(args.suite, args.count)):
            if seq < args.start or screen not in boxes or args.only and backend not in args.only:
                continue
            if seq and seq % 12 == 0:
                context = background()
            require(monitor_details() == displays, "display topology changed")
            box = boxes[screen]
            kind = "overlay" if backend in ("dib", "flip") else "capture"
            index = 25 + (seq * 9) % 170
            row = dict(kind=kind, backend=backend, case=case, screen=screen, seq=seq,
                       index=index, box=box, pair=n, diagnostic=diagnostic, context=context,
                       displays=displays, status="error")
            try:
                # The overlay has an independent frozen image. A differently
                # indexed backdrop prevents observing unrelated desktop data.
                with closing(Scene(*box, index if kind == "capture" else 202)) as scene:
                    row["fixture_bad"] = difference(read(*box), scene.pixels)
                    require(row["fixture_bad"] == 0, "fixture not fully visible")
                    if kind == "capture":
                        capture(row, scene)
                    else:
                        overlay(row)
                row["status"] = "ok"
            except (TimeoutError, subprocess.TimeoutExpired):
                row["status"] = "timeout"
            except (ValueError, RuntimeError, OSError) as exc:
                row["reason"] = type(exc).__name__ if isinstance(exc, OSError) else str(exc)[:80]
            finally:
                print(json.dumps(row, separators=(",", ":")), file=out, flush=True)
                print(seq, backend, screen, case, row["status"], row.get("reason", ""), flush=True)
            pump()


if __name__ == "__main__":
    main()
