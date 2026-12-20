"""Lead-only recorder checks. Explicit loopback uses a guarded test tone. Never open a microphone. Fixture mode requires a
vacant desktop and independently matches *every* captured RGB pixel in Rust.
Pass explicit prebuilt harnesses and a new filename (never a private input)."""
import argparse
import contextlib
import json
import os
from pathlib import Path
import subprocess
import time
import app as a
from gpu8 import Engines


def verify_gif(rgb):
    expected=bytearray()
    for n in range(30):
        row=bytearray([235 if n%10<3 else 20])*(320*3)
        row[15*n:15*n+3]=bytes([170])*3
        expected.extend(row*180)
    a.require(rgb==expected, "unexpected GIF pixels or sequence")


def run(row, exe, reader, path, scenario):
    env = dict(os.environ, KIRIZEN_SAMPLE=scenario, KIRIZEN_RECORD_PATH=str(path.absolute()))
    assert not path.exists()
    scene = contextlib.nullcontext()
    if "fixture" in scenario:
        a.ensure_idle()
        scene = a.covered(37, row)
    row.update(scenario=scenario, binary=a.r.digest(exe), resources=[],
               freq=a.FREQ, before=a.system_times(), load=a.context())
    # Each stdout record is bounded, use communicate between samples to
    # consume the test harness pipe even during longer runs.
    with contextlib.ExitStack() as stack:
        surface = stack.enter_context(scene)
        move = "pointer" in scenario and surface is not None
        if move:
            prior = a.wt.POINT()
            a.check(a.r.cursor(a.c.byref(prior)))
            stack.callback(a.user.SetCursorPos, prior.x, prior.y)
        if surface and "moving" in scenario:
            surface.oracle=surface.pixels.copy()
        row["start"] = a.qpc()
        with subprocess.Popen([exe,"--ignored","--nocapture","synthetic_recording"],
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT,env=env) as p:
            engines=Engines(p,row)
            stack.callback(engines.close)
            deadline = time.monotonic()+int(scenario.split(",")[3])+45
            band = 0
            while True:
                a.r.pump()
                if move:
                    a.require(a.fg() == surface.hwnd, "lost fixture focus")
                    a.r.unheld(*a.r.modifiers, 1, 2, 4)
                    band = (band + 11) % 400
                    x = (-1720 if "pointer-left" in scenario else 200) + band
                    a.check(a.user.SetCursorPos(x, 420))
                    actual = a.wt.POINT()
                    a.check(a.r.cursor(a.c.byref(actual)))
                    a.require((actual.x, actual.y) == (x, 420), "unexpected pointer transform")
                    row["pointer_moves"] = row.get("pointer_moves", 0) + 1
                if "moving" in scenario and surface:
                    surface.pixels[:,band:band+48,2]=surface.oracle[:,band:band+48,2]
                    band=(band+48)%1872
                    surface.pixels[:,band:band+48,2]=surface.oracle[:,band:band+48,2]+32
                    surface._commit()
                try:
                    output = p.communicate(timeout=.1)[0].decode("utf8","replace")
                    break
                except subprocess.TimeoutExpired:
                    if time.monotonic() > deadline:
                        p.kill()
                        raise
                    try:
                        row["resources"].append(a.snapshot(p))
                        engines.sample()
                    except (ValueError,OSError):
                        if p.poll() is None:
                            row["sample_errors"]=row.get("sample_errors",0)+1
            row.update(code=p.returncode,output=output,exit=a.qpc(),after=a.system_times())
    print(output[:335],flush=True)
    assert p.returncode == 0 and "1 passed" in output and path.is_file()
    row.update(bytes=path.stat().st_size,sha256=a.r.digest(path))
    if path.suffix==".mp4":
        read=subprocess.run([reader,"--ignored","--nocapture","decode_recording"],
                            env=env,capture_output=True,timeout=60)
        row.update(reader=read.returncode,decoded=(read.stdout+read.stderr).decode("utf8","replace"))
        print(row["decoded"][-740:])
        assert read.returncode==0 and "1 passed" in row["decoded"]
    else:
        verify=subprocess.check_output(["magick",str(path),"-format","%wx%h %T\n","info:"],timeout=45).decode()
        w,h,_,duration,*_=scenario.split(",")
        frames=verify.splitlines()
        assert all(f.split()[0]==w+"x"+h for f in frames)
        assert sum(int(f.split()[1]) for f in frames)==int(duration)*100
        row.update(decoded=frames)
        # Exact two-colour fixture, only for this bounded zero-drop case.
        if scenario=="320,180,10,3,pattern,auto" and len(frames)==30:
            rgb=subprocess.check_output(["magick",str(path),"-coalesce","-depth","8","rgb:-"],timeout=45)
            verify_gif(rgb)
            row["exact_gif_rgb"]=True
    row.update(status="ok")


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("recorder",type=Path)
    cli.add_argument("decoder",type=Path)
    cli.add_argument("output",type=Path)
    cli.add_argument("spec")
    cli.add_argument("log",type=Path)
    opts=cli.parse_args()
    result=dict(status="failed")
    with opts.log.open("a",encoding="utf-8") as file:
        try:
            run(result,opts.recorder,opts.decoder,opts.output,opts.spec)
        finally:
            print(json.dumps(result,separators=(",",":")),file=file)
