"""Metadata-only explanation of an isolation refusal. Never obtain a
capture service, sample data or session names. No default endpoints.
Use --snapshot for read-only session counts without initializing audio clients."""
import ctypes as c
import json
import os
import uuid
import time
from contextlib import ExitStack

P, U = c.c_void_p, c.c_uint32
ref = c.byref
ole = c.OleDLL("ole32")
kernel = c.WinDLL("kernel32")

def guid(text):
    return (c.c_ubyte*16).from_buffer_copy(uuid.UUID(text).bytes_le)

def call(p, index, *args):
    ptr = c.cast(p, c.POINTER(c.POINTER(P))).contents[index]
    f = c.WINFUNCTYPE(c.c_long, P, *(type(n) for n in args))(ptr)
    hr = f(p, *args)
    if hr < 0:
        raise OSError(hex(hr & 0xffffffff))
    return hr

def data(p, index, *args, typ=P):
    item = typ()
    call(p, index, *args, c.cast(ref(item), P))
    return item

def iid(text):
    return c.cast(guid(text), P)

def device_id(endpoint):
    p = data(endpoint, 5)
    try:
        return c.wstring_at(p)
    finally:
        ole.CoTaskMemFree(p)

def inspect(stack, p, index, *args):
    obj = data(p, index, *args)
    stack.callback(call, obj, 2)
    return obj

def classify(pid):
    if pid == os.getpid():
        return 'test'
    if not pid:
        return 'no-pid'
    session = U()
    if kernel.ProcessIdToSessionId(U(pid), ref(session)):
        return 'service-session' if not session.value else 'interactive-session'
    return 'unknown'

def sessions(manager):
    with ExitStack() as stack:
        ls = inspect(stack, manager, 5)
        active = []
        for n in range(data(ls,3,typ=U).value):
            session = inspect(stack, ls, 4, U(n))
            if data(session,3,typ=U).value == 1:
                extra = inspect(stack, session, 0, iid('bfb7ff88-7239-4fc9-8fa2-07c950be9c6d'))
                active.append(classify(data(extra,14,typ=U).value))
        return active

def probe(device, paired):
    with ExitStack() as stack:
        mgr = inspect(stack, device, 3, iid('77aa99a0-1bd6-484f-8bc7-2c654c9a9b6f'),U(23),P())
        row = dict(before=sessions(mgr))
        if row["before"]:
            return row
        client = inspect(stack, device, 3, iid('1cb9ad4c-dbfa-4c32-b178-c2f568a703b2'),U(23),P())
        wave = (c.c_ushort*9)(1,2,48000,0,192000 & 65535,192000 >> 16,4,16,0)
        if paired:
            output = inspect(stack, device, 3, iid('1cb9ad4c-dbfa-4c32-b178-c2f568a703b2'),U(23),P())
            call(output,3,U(0),U(0x88080000),c.c_longlong(2500000),c.c_longlong(0),c.cast(wave,P),P())
            row['render_only']=sessions(mgr)
        call(client,3,U(0),U(0x88020000),c.c_longlong(2500000),c.c_longlong(0),c.cast(wave,P),P())
        row["initialized"]=sessions(mgr)
        call(client,10)
        try:
            row["start"]=sessions(mgr)
            time.sleep(.15)
            row["later"]=sessions(mgr)
        finally:
            call(client,11)
        time.sleep(.15)
        row["stop"]=sessions(mgr)
        return row

def run(snapshot=False):
    ole.CoInitializeEx(None,0)
    with ExitStack() as stack:
        stack.callback(ole.CoUninitialize)
        root=P()
        ole.CoCreateInstance(iid('BCDE0395-E52F-467C-8E3D-C4579291692E'),None,23,
                             iid('A95664D2-9614-4F35-A746-DE8DB63617E6'),ref(root))
        stack.callback(call,root,2)
        defaults={device_id(inspect(stack,root,4,U(0),U(role))) for role in range(3)}
        devices=inspect(stack,root,3,U(0),U(1))
        for index in range(data(devices,3,typ=U).value):
            device=inspect(stack,devices,4,U(index))
            if device_id(device) not in defaults:
                try:
                    if snapshot:
                        mgr = inspect(stack, device, 3, iid('77aa99a0-1bd6-484f-8bc7-2c654c9a9b6f'),U(23),P())
                        print(json.dumps({"active":len(sessions(mgr))}))
                        continue
                    for paired in (False,True):
                        print(json.dumps(dict(paired=paired,**probe(device,paired))))
                        time.sleep(.5)
                except OSError as e:
                    print(json.dumps({"error":str(e)}))

if __name__=="__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--snapshot", action="store_true")
    run(parser.parse_args().snapshot)
