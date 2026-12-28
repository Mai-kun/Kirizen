"""Light Xvfb integration using real XTEST events and a separate GTK clipboard reader."""
import argparse
import configparser
import ctypes as c
import os
from pathlib import Path
import subprocess as sp
import sys
import time

home=Path.home()
if not (__debug__ and os.environ.get("KZ_XVFB")=="1" and "WAYLAND_DISPLAY" not in os.environ
        and os.environ.get("GDK_BACKEND")=="x11" and os.environ.get("PULSE_SERVER")==f"unix:{home}/no-audio"
        and os.environ.get("XDG_CONFIG_HOME")==str(home/"config")):
    raise SystemExit("Use the private linux/smoke.sh wrapper")
parser=argparse.ArgumentParser()
parser.add_argument("bin",type=Path)
parser.add_argument("--setup-scale",action="store_true")
parser.add_argument("--stills",action="store_true")
parser.add_argument("--record-only",action="store_true")
parser.add_argument("--portal-only",action="store_true")
parser.add_argument("--screens",type=Path,help="new directory for synthetic UI screenshots")
args=parser.parse_args()
binary=args.bin.resolve()/"kirizen"
if args.screens:args.screens.mkdir(mode=0o700)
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
    p=sp.Popen([binary,*a],cwd=home)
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

def clipboard_takeover(provider):
    # A distinct X client owns the selection while Kirizen's paste window
    # is still visible. Closing the old provider must leave the new one alone.
    xid=c.c_ulong
    atom=ffi(X,"XInternAtom",xid,ptr,c.c_char_p,num)(display,b"CLIPBOARD",1)
    owner=ffi(X,"XGetSelectionOwner",xid,ptr,xid)
    sync=ffi(X,"XSync",num,ptr,num)
    assert atom and owner(display,atom)
    window=ffi(X,"XCreateSimpleWindow",xid,ptr,xid,num,num,c.c_uint,c.c_uint,c.c_uint,xid,xid)(
        display,root,0,0,1,1,0,0,0)
    try:
        ffi(X,"XSetSelectionOwner",num,ptr,xid,xid,xid)(display,atom,window,0)
        sync(display,0)
        assert owner(display,atom)==window
        key("Escape")
        finished(provider)
        assert owner(display,atom)==window
    finally:
        ffi(X,"XDestroyWindow",num,ptr,xid)(display,window)
        sync(display,0)
    assert not owner(display,atom)
    print("X11 owner displaced while pasting, successor preserved on close, selection released OK")

def shot(w,name):
    # Only the named synthetic top-levels, never the desktop or a chooser.
    if not args.screens:return
    gtk=c.CDLL("libgtk-3.so.0")
    assert ffi(gtk,"gtk_init_check",num,ptr,ptr)(None,None)
    # Xvfb can reuse the same XID for the next process. Never trust a
    # cached foreign GdkWindow's size after the prior tool exited.
    obj=ffi(gtk,"gdk_get_default_root_window",ptr)()
    geo=dict(pair.split("=",1) for pair in x("getwindowgeometry","--shell",w).splitlines())
    left,top,width,height=(int(geo[k]) for k in ("X","Y","WIDTH","HEIGHT"))
    assert obj and min(left,top)>=0 and width>0 and height>0
    bound_w,bound_h=(1600,1000) if args.setup_scale else (1280,800)
    assert left+width<=bound_w and top+height<=bound_h
    buf=ffi(gtk,"gdk_pixbuf_get_from_window",ptr,ptr,num,num,num,num)(obj,left,top,width,height)
    assert buf
    path=args.screens/(name+".png")
    assert ffi(pix,"gdk_pixbuf_savev",num,ptr,c.c_char_p,c.c_char_p,ptr,ptr,ptr)(
        buf,os.fsencode(path),b"png",None,None,None)
    ffi(gtk,"g_object_unref",None,ptr)(buf)
    assert read(path)[:2]==(width,height)
    print("synthetic UI",name,width,height)

def recording():
    prefs(0)
    ini=config.with_name("recorder.ini")
    p=start("--record")
    shot(win("Record$"),"record-setup")
    key("ctrl+s")
    wait(ini.is_file,"apply recorder preferences")
    key("Escape")
    finished(p)
    cp=configparser.ConfigParser(interpolation=None)
    cp.read(ini)
    rec=cp["Recorder"]
    assert ini.stat().st_mode&0o077==0 and rec["version"]=="1"
    assert not rec["playback"] and not rec["mic"] and rec["gif"]=="0"
    assert rec["mp4_fps"]=="30" and rec["gif_fps"]=="10" and rec["countdown"]=="3"
    rec.update(pause_key="<Control><Shift>F6",stop_key="<Control><Shift>F7",mp4_seconds="20")
    with ini.open("w") as out:cp.write(out,space_around_delimiters=False)
    print("recorder Apply, defaults, cancellation OK")

    p=start("--record")
    clip=home/"clip.mp4"
    def select(title="Countdown"):
        win("Record$")
        key("ctrl+Return")
        win("Save a new file")
        key("ctrl+a")
        x("type","--delay",12,clip)
        key("Return")
        win("Select")
        x("mousemove",1000,620,"mousedown",1,"mousemove",1159,739,"mouseup",1)
        key("Return")
        win(title)
    # Reserve only the second shortcut from an independent test X client.
    # A partial grab must be released when the user declines local fallback.
    xid=c.c_ulong
    code=ffi(X,"XKeysymToKeycode",c.c_ubyte,ptr,xid)(display,0xffc4)
    assert code
    sync=ffi(X,"XSync",num,ptr,num)
    ffi(X,"XGrabKey",num,ptr,num,c.c_uint,xid,num,num,num)(display,code,5,root,0,1,1)
    sync(display,0)
    try:
        select("^Kirizen$")
        key("Escape")
        win("Record$")
        assert not clip.exists() and not list(home.glob("Kirizen.incomplete.*"))
    finally:
        ffi(X,"XUngrabKey",num,ptr,num,c.c_uint,xid)(display,code,5,root)
        sync(display,0)
    print("recorder shortcut conflict and declined fallback, no output OK")
    select()
    key("Escape")
    win("Record$")
    assert not clip.exists() and not list(home.glob("Kirizen.incomplete.*"))
    print("countdown cancellation, no output OK")
    select()
    shot(win("Recording$"),"record-active")

    # Keep focus outside Kirizen. After stop the same keypresses must reach
    # this independent X11 client again, while setup is still open.
    xid=c.c_ulong
    sink=ffi(X,"XCreateSimpleWindow",xid,ptr,xid,num,num,c.c_uint,c.c_uint,c.c_uint,xid,xid)(
        display,root,3,3,24,24,0,0,0)
    sync=ffi(X,"XSync",num,ptr,num)
    try:
        ffi(X,"XSelectInput",num,ptr,xid,c.c_long)(display,sink,1)
        ffi(X,"XMapWindow",num,ptr,xid)(display,sink)
        sync(display,0)
        for fn,title in (("F6","Paused"),("F6","Recording$"),("F7","Record$")):
            x("windowfocus","--sync",sink)
            key("ctrl+shift+"+fn)
            win(title)
        x("windowfocus","--sync",sink)
        sync(display,1)
        key("ctrl+shift+F6","ctrl+shift+F7")
        sync(display,0)
        event=(c.c_long*24)() # XEvent
        keys=[]
        while ffi(X,"XCheckWindowEvent",num,ptr,xid,c.c_long,ptr)(display,sink,1,c.byref(event)):
            keys.append(ffi(X,"XLookupKeysym",xid,ptr,num)(c.byref(event),0))
        assert {0xffc3,0xffc4}<=set(keys),keys # XK_F6 and XK_F7
    finally:
        ffi(X,"XDestroyWindow",num,ptr,xid)(display,sink)
        sync(display,0)
    win("Record$")
    key("Escape")
    finished(p)
    assert clip.stat().st_size<32*1024*1024 and not list(home.glob("Kirizen.incomplete.*"))
    mp4=clip.read_bytes()
    assert mp4[4:8]==b"ftyp" and all(atom in mp4 for atom in (b"mdat",b"moov",b"avc1"))
    assert b"mp4a" not in mp4
    print("recorder region, reloaded global pause/resume/stop, release and MP4 structure OK",len(mp4))

def settings():
    login=home/"config"/"autostart"/"kirizen-listener.desktop"
    def saved(enabled):
        cp=configparser.ConfigParser(interpolation=None)
        cp.read(config)
        s=cp["Kirizen"]
        assert s["version"]=="1" and s["onboarded"]=="1"
        assert s["history"]==str(enabled) and s["tray"]==s["updates"]=="0"
        assert config.stat().st_mode&0o077==0 and not login.exists() and not history.exists()
        assert "preferences=valid" in run(binary,"--diagnose").stdout

    def to_updates(window,lang):
        # GTK animates activation of the focused Continue button. Allow each
        # response to reach the next step before sending another Return.
        for _ in range(5):
            key("Return")
            time.sleep(.2)
        shot(window,"setup-privacy-"+lang)
        key("Return")
        time.sleep(.2)
        shot(window,"setup-updates-"+lang)

    assert not config.exists() and not login.exists()
    p=start("--settings")
    shot(win("Setup$"),"setup-welcome")
    key("Escape")
    finished(p)
    assert not config.exists() and not login.exists()

    p=start("--settings")
    win("Setup$")
    key("alt+s")
    window=win("Settings")
    saved(0)
    shot(window,"settings")
    geometry=dict(pair.split("=",1) for pair in x("getwindowgeometry","--shell",window).splitlines())
    x("mousemove","--window",window,int(geometry["WIDTH"])-44,int(geometry["HEIGHT"])-22,"click",1)
    finished(p)
    saved(0)
    print("first setup cancel, skip, private defaults and settings Apply OK")

    # A legacy v1 profile opens Settings directly. Replaying setup should
    # preserve the explicit history preference and write only on Finish.
    prefs(1)
    before=config.read_bytes()
    p=start("--settings")
    win("Settings")
    key("alt+s")
    window=win("Setup$")
    to_updates(window,"en")
    key("Return")
    time.sleep(.2)
    shot(window,"setup-review")
    assert config.read_bytes()==before
    key("Return")
    finished(p)
    saved(1)
    print("legacy settings, setup replay, review and Finish OK")

    def edit_shortcut(fn):
        p=start("--settings")
        win("Settings")
        key("alt+s")
        win("Setup$")
        for _ in range(3):  # Welcome, appearance, current mode.
            key("Return")
            time.sleep(.2)
        key("alt+h","ctrl+a")
        x("type","--delay",20,"<Control><Shift>"+fn)
        for _ in range(4):  # Keys, output, privacy, updates.
            key("Return")
            time.sleep(.2)
        return p  # Finish is focused on the review page.

    # A running listener should adopt the finished setup's shortcut. Another
    # profile must not be able to stop it via that profile's ordinary --quit.
    listening=start("--listen")
    try:
        time.sleep(.6)
        assert listening.poll() is None
        denied=sp.run([binary,"--quit"],timeout=5,
                      env=dict(os.environ,XDG_CONFIG_HOME=str(home/"unrelated")))
        assert denied.returncode!=0 and listening.poll() is None
        p=edit_shortcut("F6")
        key("Return")
        finished(p)
        finished(listening)
        saved(1)
        assert "hotkey=<Control><Shift>F6" in config.read_text()
        anchor=start("--settings")
        win("Settings")
        key("ctrl+shift+F6")
        win("Select")
        key("Escape")
        win("Settings")
        key("Escape")
        finished(anchor)
        run(binary,"--quit")
        assert run(binary,"--quit",check=False).returncode!=0
    finally:
        run(binary,"--quit",check=False)
    print("isolated listener, setup hotkey rebind, real X11 delivery and release OK")

    # Replace the listener while review is open. The preferences can be
    # committed, but the newer process must retain its live F6 binding.
    listening=start("--listen")
    try:
        time.sleep(.6)
        assert listening.poll() is None
        stale=edit_shortcut("F7")
        run(binary,"--quit")
        finished(listening)
        replacement=start("--listen")
        time.sleep(.6)
        assert replacement.poll() is None
        key("Return")
        win("^Kirizen$")  # Saved preferences, stale session warning.
        key("Escape")
        finished(stale)
        assert "hotkey=<Control><Shift>F7" in config.read_text()
        assert replacement.poll() is None
        anchor=start("--settings")
        win("Settings")
        key("ctrl+shift+F6")
        win("Select")
        key("Escape")
        win("Settings")
        key("Escape")
        finished(anchor)
        # A fresh Settings window sees that the listener's grant differs
        # from disk. Saving F7 unchanged should now retry the registration.
        retry=edit_shortcut("F7")
        key("Return")
        finished(retry)
        finished(replacement)
        anchor=start("--settings")
        win("Settings")
        key("ctrl+shift+F7")
        win("Select")
        key("Escape")
        win("Settings")
        key("Escape")
        finished(anchor)
        run(binary,"--quit")
    finally:
        run(binary,"--quit",check=False)
    print("stale Settings cannot stop a successor, fresh Settings reapplies saved F7 and delivers OK")

    # Reserve the proposed capture key outside the application. Saving the
    # new preference should produce a conflict alert and release the old grab.
    code=ffi(X,"XKeysymToKeycode",c.c_ubyte,ptr,c.c_ulong)(display,0xffc5)  # F8
    assert code
    sync=ffi(X,"XSync",num,ptr,num)
    ffi(X,"XGrabKey",num,ptr,num,c.c_uint,c.c_ulong,num,num,num)(display,code,5,root,0,1,1)
    sync(display,0)
    try:
        listening=start("--listen")  # Saved F7.
        time.sleep(.6)
        assert listening.poll() is None
        unchanged=edit_shortcut("F7")
        key("Return")
        finished(unchanged)
        assert listening.poll() is None  # Confirmed grant, no restart.
        p=edit_shortcut("F8")
        key("Return")
        finished(p)
        finished(listening)
        conflict=win("^Kirizen$")
        shot(conflict,"shortcut-conflict")
        # Even with its warning still open, the denied listener must no
        # longer occupy the session address or appear active to Settings.
        assert run(binary,"--quit",check=False).returncode!=0
        key("Escape")
        assert "hotkey=<Control><Shift>F8" in config.read_text()
        assert run(binary,"--quit",check=False).returncode!=0
    finally:
        ffi(X,"XUngrabKey",num,ptr,num,c.c_uint,c.c_ulong)(display,code,5,root)
        sync(display,0)
    print("confirmed shortcut retained, conflicting rebind inactive before and after warning dismissal OK")

    prefs(0,1)
    with config.open("a") as out:out.write("onboarded=0\n")
    before=config.read_bytes()
    p=start("--settings")
    to_updates(win("Первые шаги$"),"ru")
    key("Escape")
    finished(p)
    assert config.read_bytes()==before and not login.exists() and not history.exists()
    print("Russian setup cancellation preserves existing preferences OK")

def portal_failures():
    # Private session bus from smoke.sh, synthetic policy responses only.
    # Keep GTK on Xvfb while routing Kirizen through its portal client.
    from gi.repository import Gio, GLib
    V=GLib.Variant
    root_path="/org/freedesktop/portal/desktop"
    service="org.freedesktop.portal.Desktop"
    keys="org.freedesktop.portal.GlobalShortcuts"
    shot_api="org.freedesktop.portal.Screenshot"
    cast="org.freedesktop.portal.ScreenCast"
    bus=Gio.bus_get_sync(Gio.BusType.SESSION,None)
    owner=bus.call_sync("org.freedesktop.DBus","/org/freedesktop/DBus","org.freedesktop.DBus",
        "RequestName",V("(su)",(service,4)),None,Gio.DBusCallFlags.NONE,2000,None)
    assert owner.unpack()==(1,)  # Never take over an existing service.
    context=GLib.MainContext.default()
    methods={keys:{"CreateSession":["a{sv}"],"ListShortcuts":["o","a{sv}"],
                   "BindShortcuts":["o","a(sa{sv})","s","a{sv}"]},
             shot_api:{"Screenshot":["s","a{sv}"]},
             cast:{"CreateSession":["a{sv}"],"SelectSources":["o","a{sv}"]}}
    calls=[]
    session=None
    def handle(conn,sender,path,iface,method,params,invocation):
        nonlocal session
        args=params.unpack()
        options=args[-1]
        peer=sender[1:].replace(".","_")
        request=f"{root_path}/request/{peer}/{options['handle_token']}"
        result={}
        status=0
        if method=="Screenshot":
            assert options["interactive"] is True
            if scenario=="cancel":
                status=1
            else:
                # Successful reply with a forbidden nonlocal destination.
                result["uri"]=V("s","file://remote.invalid/no-access.png")
        elif method=="CreateSession":
            session=f"{root_path}/session/{peer}/{options['session_handle_token']}"
            result["session_handle"]=V("s",session)
            if scenario=="deny":
                status=2
        elif method=="SelectSources":
            assert args[0]==session and options["types"]==1 and not options["multiple"]
            assert options["cursor_mode"] in (1,2)
            status=2
        elif method=="BindShortcuts":
            assert args[0]==session and [pair[0] for pair in args[1]]==["capture","quit"]
            result["shortcuts"]=V("a(sa{sv})",[(scenario,{"trigger_description":V("s","Ctrl+Alt+9")})])
        else:
            assert method=="ListShortcuts" and args[0]==session
            result["shortcuts"]=V("a(sa{sv})",[])
        calls.append(method)
        invocation.return_value(V("(o)",(request,)))
        conn.emit_signal(sender,request,"org.freedesktop.portal.Request","Response",
                         V("(ua{sv})",(status,result)))
    def property_value(conn,sender,path,iface,name):
        return V("u",{"version":2,"AvailableSourceTypes":1,"AvailableCursorModes":3}[name])
    for api,spec in methods.items():
        xml=f'<node><interface name="{api}"><property name="version" type="u" access="read"/>'
        if api==cast:
            for name in ("AvailableSourceTypes","AvailableCursorModes"):
                xml+=f'<property name="{name}" type="u" access="read"/>'
        for name,types in spec.items():
            xml+=f'<method name="{name}">'
            xml+="".join(f'<arg type="{t}" direction="in"/>' for t in types)
            xml+='<arg type="o" direction="out"/></method>'
        node=Gio.DBusNodeInfo.new_for_xml(xml+"</interface></node>")
        assert bus.register_object(root_path,node.interfaces[0],handle,property_value,None)

    def pump(until):
        end=time.monotonic()+10
        while not until():
            assert time.monotonic()<end,(scenario,calls)
            while context.iteration(False):pass
            time.sleep(.01)
    def client(arg):
        calls.clear()
        p=sp.Popen([binary,arg],cwd=home,env=dict(os.environ,XDG_SESSION_TYPE="wayland"),
                   stdout=sp.PIPE,stderr=sp.PIPE,text=True)
        children.append(p)
        return p
    prefs(0)
    for scenario in ("deny","quit","capture"):
        p=client("--listen")
        if scenario=="capture":
            pump(lambda:"BindShortcuts" in calls)
            time.sleep(.35)
            assert p.poll() is None
            # The portal can revoke the sole usable binding later.
            bus.emit_signal(None,root_path,keys,"ShortcutsChanged",V("(oa(sa{sv}))",(session,[])))
        pump(lambda:p.poll() is not None)
        out,err=p.communicate(timeout=3)
        assert p.returncode==1 and calls==(["CreateSession"] if scenario=="deny" else
                                          ["CreateSession","ListShortcuts","BindShortcuts"]),(out,err,calls)
        if scenario=="capture":
            assert "Capture = Ctrl+Alt+9" in out and "session ended" in err,(out,err)
        else:
            assert "Shortcut not active" in err,err
    print("Private portal denial, quit-only refusal, capture-only grant and revocation OK")
    for scenario in ("cancel","remote"):
        p=client("--capture")
        win("^Kirizen$")
        key("alt+y")
        pump(lambda:bool(calls))
        if scenario=="remote":
            win("^Kirizen$")
            key("Escape")
        pump(lambda:p.poll() is not None)
        assert p.returncode==int(scenario=="remote") and calls==["Screenshot"]
        assert not history.exists() and not list(home.glob("*.png"))
    print("Private interactive Screenshot portal cancellation and nonlocal URI refusal, no output OK")
    if not args.stills:
        scenario="screencast"
        p=client("--record")
        win("Record$")
        key("ctrl+Return")
        win("Save a new file")
        key("ctrl+a")
        x("type","--delay",12,home/"blocked.mp4")
        key("Return")
        pump(lambda:"SelectSources" in calls)
        win("^Kirizen$")
        key("Escape")
        win("Record$")
        key("Escape")
        finished(p)
        assert calls==["CreateSession","SelectSources"]
        assert not list(home.glob("*.mp4")) and not list(home.glob("Kirizen.incomplete.*"))
        print("Private ScreenCast source denial before PipeWire or publication OK")

def smoke():
    print(run(binary,"--diagnose").stdout.strip())
    if args.stills:
        assert not (binary.parent/"kirizen-recorder").exists()
        assert run(binary,"--record",check=False).returncode==2
        print("Recording unavailable as expected")
    else: print(run(binary.parent/"kirizen-recorder","--diagnose").stdout.strip())
    if (binary.parent/"worker-test").exists():
        print(run(binary.parent/"worker-test").stdout.strip())
        assert not list(home.glob("Kirizen.incomplete.*")), "pre-frame refusal left a stage"
    assert not history.exists()
    settings()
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
    shot(win("^\\* Kirizen"),"editor")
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
    assert (w,h,n)==(1280,800,4) and data==bytes.fromhex("2468acff")*(w*h)
    clipboard_takeover(p)
    files=list(history.glob("*.png"))
    assert len(files)==1 and read(files[0])[:2]==(1280,800)
    print("Xvfb isolated live clipboard, enabled history count retention OK")
    p=start()
    win("Select")
    prefs(0)
    x("mousemove",100,80,"mousedown",1,"mousemove",259,199,"mouseup",1)
    key("ctrl+c")
    win("Clipboard")
    assert pixels(ffi(gtk,"gtk_clipboard_wait_for_image",ptr,ptr)(cb))==(
        160,120,4,bytes.fromhex("2468acff")*(160*120))
    key("Escape")
    finished(p)
    assert not ffi(gtk,"gtk_clipboard_wait_for_image",ptr,ptr)(cb)
    print("X11 repeat copy after takeover, exact read and no manager after provider exit OK")
    assert list(history.glob("*.png"))==files
    print("history disabled during active selection, no new entry OK")
    # Disabled retention keeps this older synthetic entry. After filtering,
    # row zero must open it instead of the newest full-screen capture.
    prefix,stamp=files[0].stem.rsplit("-",1)
    older=history/f"{prefix}-{int(stamp)-1000000}.png"
    with older.open("xb") as out:out.write(saved.read_bytes())
    older.chmod(0o600)
    p=start("--history")
    win("History$")
    key("ctrl+f")
    x("type","--delay",20,"99999x99999")
    key("Return")
    assert not run("xdotool","search","--onlyvisible","--name","Editor$",check=False).stdout
    key("ctrl+f")
    x("type","--delay",20,"261x161")
    key("alt+a")  # Filtered Clear all must not even prompt.
    assert not run("xdotool","search","--onlyvisible","--name","^Kirizen$",check=False).stdout
    key("ctrl+f","Return")
    win("Editor$")
    key("F6","ctrl+c")
    win("Clipboard$")
    w,h,n,data=pixels(ffi(gtk,"gtk_clipboard_wait_for_image",ptr,ptr)(cb))
    assert (w,h)==(261,161) and data[:3]==bytes.fromhex("2468ac")
    key("Escape")
    win("Editor$")
    key("Escape")
    win("History$")
    key("ctrl+f","Escape","alt+a")
    win("^Kirizen$")  # Escape removed the filter and restored Clear all.
    key("Escape")
    win("History$")
    key("Escape")
    finished(p)
    assert set(history.glob("*.png"))=={older,files[0]}
    print("history filter, empty result, exact editor copy and guarded Clear all OK")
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
    if not args.stills: recording()
    for fields in ("version=90","version=1\nupdates=1x","version=1\nupdates=3",
                   "version=1\nupdates=0\nupdates=1","version=1\nonboarded=2"):
        invalid=f"[Kirizen]\n{fields}\n".encode()
        config.write_bytes(invalid)
        assert "preferences=invalid" in run(binary,"--diagnose").stdout
        assert config.read_bytes()==invalid
    print("corrupt version, update policy and setup preference refusal OK")
try:
    if args.setup_scale:
        assert not config.exists()
        p=sp.Popen([binary,"--settings"],cwd=home,env=dict(os.environ,GDK_SCALE="2"))
        children.append(p)
        w=win("Setup$")
        time.sleep(.25)
        assert "WIDTH=1120" in x("getwindowgeometry","--shell",w)
        shot(w,"setup-2x")
        key("Escape")
        finished(p)
        assert not config.exists()
    elif args.portal_only:portal_failures()
    elif args.record_only:recording()
    else:smoke()
finally:
    for child in children:
        if child.poll() is None:
            child.terminate()
            child.wait(10)
