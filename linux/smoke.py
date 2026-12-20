"""Light Xvfb integration using real XTEST events and a separate GTK clipboard reader."""
import ctypes as c
import os
from pathlib import Path
import subprocess as sp
import sys
import time

assert os.environ["KZ_XVFB"]=="1" and "WAYLAND_DISPLAY" not in os.environ
home=Path.home()
binary=Path(sys.argv[1]).resolve()/"kirizen"
config=home/"config"/"kirizen"/"settings.ini"
history=home/"data"/"kirizen"/"history"
children=[]
def run(*a,check=True):
    proc=sp.run(a,timeout=12,text=True,capture_output=True)
    if check and proc.returncode:
        print(proc.stdout,proc.stderr,file=sys.stderr)
        proc.check_returncode()
    return proc
def x(*a):
    return run("xdotool",*map(str,a)).stdout.strip()
def start(*a):
    p=sp.Popen([binary,*a])
    children.append(p)
    return p
def wait(check,detail):
    end=time.monotonic()+12
    while time.monotonic()<end:
        result=check()
        if result:return result
        time.sleep(.08)
    raise RuntimeError((detail,run("xdotool","search","--onlyvisible","--name",".","getwindowname","%@",
                                    check=False).stdout))
def win(name):
    w=wait(lambda:run("xdotool","search","--onlyvisible","--name",name,check=False).stdout.strip(),name)
    w=w.splitlines()[-1]
    x("windowfocus","--sync",w)
    time.sleep(.16)
    return w
def key(*k):
    x("key","--delay","60",*k)
    time.sleep(.16)
def finished(p):
    assert p.wait(12)==0
def prefs(enabled,ru=0):
    config.parent.mkdir(parents=True,exist_ok=True)
    config.write_text(f"[Kirizen]\nversion=1\nhistory={enabled}\nretain=1\nlanguage={2 if ru else 1}\n"
                      f"theme={2 if ru else 1}\nfolder={home}\npattern=sample-{{seq}}\naction=1\n")

def ffi(lib,name,restype,*args):
    f=getattr(lib,name)
    f.restype=restype
    f.argtypes=list(args)
    return f
ptr=c.c_void_p
num=c.c_int
X=c.CDLL("libX11.so.6")
display=ffi(X,"XOpenDisplay",ptr,c.c_char_p)(None)
assert display
root=ffi(X,"XDefaultRootWindow",c.c_ulong,ptr)(display)
ffi(X,"XSetWindowBackground",num,ptr,c.c_ulong,c.c_ulong)(display,root,0x2468ac)
ffi(X,"XClearWindow",num,ptr,c.c_ulong)(display,root)
ffi(X,"XSync",num,ptr,num)(display,0)
pix=c.CDLL("libgdk_pixbuf-2.0.so.0")
def pixels(p):
    assert p
    w,h,n,stride=[ffi(pix,"gdk_pixbuf_get_"+f,num,ptr)(p)
                  for f in ("width","height","n_channels","rowstride")]
    raw=ffi(pix,"gdk_pixbuf_get_pixels",ptr,ptr)(p)
    rows=[c.string_at(raw+y*stride,w*n) for y in range(h)]
    return w,h,n,b"".join(rows)
def read(path):
    return pixels(ffi(pix,"gdk_pixbuf_new_from_file",ptr,c.c_char_p,ptr)(os.fsencode(path),None))

def smoke():
    print(run(binary,"--diagnose").stdout.strip())
    print(run(binary.parent/"kirizen-recorder","--diagnose").stdout.strip())
    if (binary.parent/"worker-test").exists():
        print(run(binary.parent/"worker-test").stdout.strip())
    assert not history.exists()
    p=start("--settings")
    window=win("Settings")
    geometry=dict(pair.split("=",1) for pair in x("getwindowgeometry","--shell",window).splitlines())
    x("mousemove","--window",window,int(geometry["WIDTH"])-44,int(geometry["HEIGHT"])-22,"click",1)
    finished(p)
    assert "version=1" in config.read_text() and config.stat().st_mode&0o077==0
    assert "preferences=valid" in run(binary,"--diagnose").stdout
    print("settings apply and reload OK")
    prefs(0)
    p=start("--history")
    win("History")
    key("Escape")
    finished(p)
    assert not history.exists()
    print("history disabled, settings lifecycle OK")
    p=start()
    win("Select")
    x("mousemove",360,240,"mousedown",1,"mousemove",100,80,"mouseup",1)
    key("z","Right","ctrl+s")
    finished(p)
    saved=home/"sample-001.png"
    w,h,n,data=read(saved)
    print("capture",w,h,n,data[:4].hex())
    assert (w,h,n)==(261,161,3) and data==bytes.fromhex("2468ac")*(w*h)
    assert not history.exists()
    p=start("--open",saved)
    e=win("Editor")
    x("windowsize",e,1030,720)
    key("F6","ctrl+1","ctrl+0","ctrl+r")
    win("^\\* Kirizen")
    key("ctrl+z","ctrl+y","ctrl+z","Escape")
    finished(p)
    print("editor open, resize, Fit, actual, rotate, undo, redo, close OK")
    prefs(1)
    p=start()
    win("Select")
    key("f")
    x("mousemove",100,100,"mousedown",1,"mousemove",300,100,"sleep",.15,
      "mousemove",180,280,"sleep",.15,"mousemove",100,100,"mouseup",1)
    key("Return")
    finished(p)
    w,h,n,data=read(home/"sample-002.png")
    assert n==4 and {0,255}==set(data[3::4])
    print("lasso alpha and collision OK",w,h)
    p=start()
    win("Select")
    key("a","ctrl+c")
    clip=win("Clipboard")
    gtk=c.CDLL("libgtk-3.so.0")
    assert ffi(gtk,"gtk_init_check",num,ptr,ptr)(None,None)
    cb=ffi(gtk,"gtk_clipboard_get",ptr,ptr)(ffi(gtk,"gdk_atom_intern_static_string",ptr,c.c_char_p)(b"CLIPBOARD"))
    w,h,n,data=pixels(ffi(gtk,"gtk_clipboard_wait_for_image",ptr,ptr)(cb))
    assert (w,h)==(1280,800) and data[:3]==bytes.fromhex("2468ac")
    key("Escape")
    finished(p)
    files=list(history.glob("*.png"))
    assert len(files)==1 and read(files[0])[:2]==(1280,800)
    print("Xvfb isolated live clipboard, enabled history count retention OK")
    prefs(0,1)
    p=start("--settings")
    win("Настройки")
    key("Escape")
    finished(p)
    prefs(0)
    anchor=start("--settings")
    focus=win("Settings")
    p=start("--listen")
    time.sleep(.6)
    assert p.poll() is None
    assert run(binary,"--listen",check=False).returncode==1
    x("windowfocus",focus)
    key("ctrl+shift+F8")
    win("Select")
    x("mousemove",200,200,"mousedown",1,"mousemove",300,260,"mouseup",1)
    key("Return")
    wait(lambda:(home/"sample-003.png").exists(),"saved by listener")
    x("windowfocus",focus)
    key("ctrl+shift+F8")
    win("Select")
    key("r","Return")
    wait(lambda:(home/"sample-004.png").exists(),"recall")
    assert read(home/"sample-003.png")==read(home/"sample-004.png")
    proc=Path("/proc")/str(p.pid)
    maps=(proc/"maps").read_text()
    assert not any(name in maps for name in ("libavcodec","libavformat","libpipewire"))
    def usage():
        return tuple((proc/"stat").read_text().split()[13:15])
    start_ticks=usage()
    time.sleep(2)
    print("listener idle 2s ticks",start_ticks,usage(),[l for l in (proc/"smaps_rollup").read_text().splitlines()
          if l.split(":")[0] in ("Rss","Pss","Private_Clean","Private_Dirty")])
    x("windowfocus",focus)
    key("ctrl+shift+F9")
    finished(p)
    key("Escape")
    finished(anchor)
    print("Russian settings, listener conflict, activation, recall and quit OK")
    p=start("--record")
    win("Record")
    key("Escape")
    finished(p)
    print("recorder panel and cancellation OK")
    config.write_bytes(b"[Kirizen]\nversion=90\n")
    assert "preferences=invalid" in run(binary,"--diagnose").stdout
    assert config.read_bytes()==b"[Kirizen]\nversion=90\n"
    print("corrupt preference refusal OK")
try:
    smoke()
finally:
    for child in children:
        if child.poll() is None:
            child.terminate()
            child.wait(10)
