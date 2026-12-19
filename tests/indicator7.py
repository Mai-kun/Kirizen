"""Lead-only, unattended dual 1080p synthetic desktop. A 320x180 region
inside our opaque scene, audio off. Never keep any recorded media. Only
PrintWindow client pixels from the PID-pinned indicator enter evidence.
"""
from pathlib import Path
import ctypes as c
from ctypes import wintypes as wt
import json
import shutil
import sys
import time
import numpy as np
from controls7 import (a, r, gate, owned, dimensions, check, require, fg, enabled,
                       application, until, save_dialog, REGION, RECORDER, user)
import visual6 as v
from visual7 import configure


def client(p, h):
    owned(p, h)
    w, height = dimensions(h)[2:]
    require((w,height)==(626,74), "compact geometry")
    dc = check(v.g.create_dc(None))
    bits = v.P()
    dib = check(v.g.create_dib(dc, v.g.info(w,height),0,c.byref(bits),None,0))
    old = check(v.g.select_object(dc,dib))
    try:
        c.memset(bits,0,w*height*4)
        check(v.print_window(h,dc,3))
        check(v.g.flush())
        owned(p,h)
        return np.ctypeslib.as_array((c.c_uint8*(w*height*4)).from_address(bits.value)
                                    ).reshape(height,w,4)[:,:,2::-1].copy()
    finally:
        v.g.select_object(dc,old)
        v.g.delete_object(dib)
        v.g.delete_dc(dc)


def exercise(root,p,h,row,dst):
    owned(p,h)
    child=lambda n: check(a.dlg_item(h,n))
    for n in (10,11,16,18):
        require(gate.msg(child(n),0x147,0,None)==0,"wrong source or audio")
    status=lambda:gate.text(child(103))
    a.command(p,h,100)
    picker=gate.wait_window(REGION,p)
    until(lambda:fg()==picker,"picker")
    owned(p,picker)
    start,end=(-1550,400),(-1231,579)
    require(all(r.at(wt.POINT(*point))==picker for point in (start,end)),"picker covered")
    r.mouse(*start,"down")
    try:
        r.mouse(*end)
    finally:
        r.mouse(*end,"up")
    dlg=until(lambda:save_dialog(p,h),"dialog",12)
    path=root/"synthetic.mp4"
    a.destination(p,path,gate.text(dlg))
    until(lambda:fg()==h and enabled(child(102)),"countdown")
    # Verify the full selected area before the three-second countdown ends.
    expected=v.g.reference(3840,1080,37)[400:580,370:690,:3]
    def safe():
        owned(p,h)
        return np.array_equal(r.read(*start,320,180)[:,:,:3],expected)
    require(safe() and status().startswith("Starting"),"uncovered selection")
    row["countdown"]=True
    preview=client(p,h)
    if int(np.ptp(preview))>80:v.png(dst/"countdown.png",preview)
    until(lambda:status().startswith("●") and "00:01" in status(),"recording",10)
    require(safe(),"scene changed")
    row["recording"]=a.snapshot(p)
    image=client(p,h)
    r.chord(17,18,121)
    until(lambda:"Paused" in status(),"pause")
    row["pause"]=status()
    time.sleep(.25)
    require(status()==row["pause"] and safe(),"pause or scene changed")
    a.command(p,h,101)
    until(lambda:"00:02" in status(),"resume")
    require(safe(),"scene changed")
    r.chord(17,18,122)
    until(lambda:status().startswith("Saved") and path.is_file(),"stop and publish",15)
    row["saved"]=status()
    row["bytes"]=path.stat().st_size
    row["client_range"]=int(np.ptp(image))
    if row["client_range"]>80:
        v.png(dst/"indicator.png",image)
    a.dismiss(p,h)
    r.record_exit(row,p)


if __name__=="__main__":
    a.ensure_idle()
    require(not r.find(RECORDER,None),"existing recorder")
    folder=Path(sys.argv[1])
    folder.mkdir()
    cursor=wt.POINT()
    check(r.cursor(c.byref(cursor)))
    result={"status":"failed"}
    try:
        with gate.install() as root:
            configure(root,"light")
            exe=root/"kirizen-recorder.exe"
            shutil.copyfile(a.BIN/exe.name,exe)
            with application(result,exe,[],RECORDER) as (p,h):
                exercise(root,p,h,result,folder)
            result["status"]="ok"
    finally:
        user.SetCursorPos(cursor.x,cursor.y)
        (folder/"indicator.json").write_text(json.dumps(result),encoding="utf-8")
