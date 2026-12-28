#!/usr/bin/env bash
# Lead-only. Supply the verified local evaluation AppImage on a Linux filesystem.
set -euo pipefail
umask 077
app=$(realpath "$1")
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
env -i HOME="$tmp" PATH=/usr/bin:/bin LANG=C.UTF-8 GDK_BACKEND=x11 \
    XDG_CONFIG_HOME="$tmp/config" XDG_RUNTIME_DIR="$tmp" XDG_DATA_HOME="$tmp/data" \
    GSETTINGS_BACKEND=memory XDG_SESSION_TYPE=x11 NO_AT_BRIDGE=1 \
    PULSE_SERVER="unix:$tmp/no-audio" \
    dbus-run-session -- xvfb-run -a -s "-screen 0 1280x800x24 -nolisten tcp -noreset" \
    python3 -IB - "$app" <<'PY'
import fcntl, os, shutil, subprocess as sp, sys, time
from pathlib import Path
# Replacement faults, permission changes and relaunch only touch this copy.
image=Path.home()/"fixture.AppImage"
source=Path(sys.argv[1])
shutil.copyfile(source,image)
image.chmod(0o700)
os.environ.update(APPIMAGE="/misleading", APPDIR="/unused", KIRIZEN_APPIMAGE_RUNTIME_PID="1")
def command(*args):
    return sp.check_output(["xdotool",*args],text=True,timeout=5).strip()
def unlocked(handle):
    try:
        fcntl.flock(handle,fcntl.LOCK_EX|fcntl.LOCK_NB)
    except BlockingIOError:
        return False
    fcntl.flock(handle,fcntl.LOCK_UN)
    return True
def inspect(mode,allowed):
    p=sp.run([image,*mode,"--diagnose"],text=True,capture_output=True,timeout=25)
    assert p.returncode==0 and f"image_identity={int(allowed)}" in p.stdout,(p.returncode,p.stdout,p.stderr)
def window_after(existing,proc):
    until=time.monotonic()+15
    while time.monotonic()<until:
        assert proc.poll() is None,"launcher exited before Setup opened"
        windows=sp.run(["xdotool","search","--onlyvisible","--name","Setup$"],
                       text=True,capture_output=True,timeout=3).stdout.splitlines()
        created=set(windows)-set(existing)
        if created:
            assert len(created)==1
            return created.pop()
        time.sleep(.08)
    raise AssertionError("Setup timeout")
def close(proc,window):
    command("windowfocus","--sync",window)
    time.sleep(.2)
    command("key","Escape")
    assert proc.wait(12)==0

def refuse_substitution(owner,appdir):
    # Invoke the same binary without a display to make refusal noninteractive.
    # Duplicate the original loader's handles, retaining the old image inode.
    probe="""import os,sys
for slot in (6,7):
    f=os.open(sys.argv[1]+'/fd/'+str(slot),os.O_RDONLY)
    os.dup2(f,slot)
    os.set_inheritable(slot,True)
os.execv(sys.argv[2],[sys.argv[2],'--diagnose'])
"""
    env=dict(os.environ,APPDIR=str(appdir),APPIMAGE=str(image),KIRIZEN_APPIMAGE_PINNED="1",DISPLAY="")
    executable=appdir/"usr/bin/kirizen"
    def run(pinned):
        argv=[sys.executable,"-I","-c",probe,owner,executable] if pinned else [executable,"--diagnose"]
        return sp.run(argv,text=True,capture_output=True,timeout=20,env=env)
    p=run(True)
    assert p.returncode==0 and "image_identity=1" in p.stdout,(p.stdout,p.stderr)
    assert run(False).returncode!=0  # Copied environment cannot stand in for loader descriptors.
    prior=image.with_suffix(".original")
    image.rename(prior)
    try:
        shutil.copyfile(source,image)
        image.chmod(0o700)
        assert not image.samefile(prior)
        assert run(True).returncode!=0
        image.unlink()
        image.symlink_to(prior)
        assert run(True).returncode!=0
    finally:
        prior.replace(image)
    assert run(True).returncode==0

def exercise(mode):
    inspect(mode,True)
    image.chmod(0o500)
    inspect(mode,False)
    image.chmod(0o700)
    processes=[]
    with image.open("rb") as handle:
        assert unlocked(handle)
        try:
            windows=[]
            for i in range(2):
                proc=sp.Popen([image,*mode,"--settings"],cwd=Path.home())
                processes.append(proc)
                window=window_after(windows,proc)
                windows.append(window)
                owner=Path("/proc")/command("getwindowpid",window)
                assert Path(os.readlink(owner/"exe")).name=="kirizen"
                env=dict(x.split(b"=",1) for x in (owner/"environ").read_bytes().split(b"\0") if b"=" in x)
                appdir=Path(os.fsdecode(env[b"APPDIR"]))
                assert b"KIRIZEN_APPIMAGE_RUNTIME_PID" not in env
                assert image.samefile(owner/"fd/6") and appdir.samefile(owner/"fd/7")
                assert image.samefile(os.fsdecode(env[b"APPIMAGE"]))
                assert not unlocked(handle)
            close(processes[0],windows[0])
            assert not unlocked(handle)
            refuse_substitution(owner,appdir)
            close(processes[1],windows[1])
            assert unlocked(handle)
            assert not (Path.home()/"config/kirizen/settings.ini").exists()
        finally:
            for p in processes:
                if p.poll() is None:
                    p.terminate()
                    p.wait(8)
    inspect(mode,True)
    print(mode or "FUSE","runtime pins, permissions, concurrent leases, stale path, symlink, close and relaunch OK")

exercise(["--appimage-extract-and-run"])
if not os.access("/dev/fuse",os.R_OK|os.W_OK) or not (shutil.which("fusermount3") or shutil.which("fusermount")):
    print("FUSE not exercised, need accessible /dev/fuse and fusermount")
else:
    exercise([])
PY
