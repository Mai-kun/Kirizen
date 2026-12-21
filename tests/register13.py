"""Temporary registration only. No injected input, hooks, registry writes or clipboard."""
import ctypes as c
import json
import sys
import winreg

u=c.WinDLL("user32",use_last_error=True)
u.RegisterHotKey.argtypes=[c.c_void_p,c.c_int,c.c_uint,c.c_uint]
u.UnregisterHotKey.argtypes=[c.c_void_p,c.c_int]

def state(key,name):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER,key) as h:
            return winreg.QueryValueEx(h,name)
    except FileNotFoundError:
        return None,None

def snapshot():
    return (state(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced","DisabledHotkeys"),
            state(r"Control Panel\Keyboard","PrintScreenKeyForSnippingEnabled"))

before=snapshot()
tests=[("custom",3,119),("print",0,44),("win_shift_s",12,83),("win_s",8,83),("win_shift_r",12,82),("win_e",8,69)]
out={}
for name,mod,key in tests:
    c.set_last_error(0)
    if u.RegisterHotKey(None,42,0x4000|mod,key):
        if not u.UnregisterHotKey(None,42):
            raise c.WinError(c.get_last_error())
        out[name]="registered then released"
    else:
        out[name]=c.get_last_error()
if before!=snapshot():
    raise RuntimeError("configuration changed")
print(json.dumps(dict(build=sys.getwindowsversion().build,registration=out,
                      disabled_present=before[0][1] is not None,
                      disabled_s='S' in str(before[0][0]).upper(),
                      snipping_flag=before[1] == (1,winreg.REG_DWORD),
                      unchanged=True)))
