"""Lead only. Verify fit while still in the OS sizing loop on a synthetic PNG."""
from editor45 import (a, r, gate, c, wt, check, until, position, screen, client, require, fg,
                      EDITOR, source, api, user, P, I, qpc, np)
from pathlib import Path
import argparse, json, time, shutil
bounds = api(user,"GetWindowRect",I,P,P)
def trial(base):
    a.ensure_idle()
    require(not r.find(EDITOR,None),"editor present")
    with gate.install() as root:
        if base:
            shutil.copyfile(a.ROOT/"target/control45/kirizen.exe", a.APP)
        image = root/"test.png"
        data = source(image)
        row=dict(kind='resize',baseline=base,hash=r.digest(a.APP),freq=r.FREQ)
        cur=wt.POINT()
        check(r.cursor(c.byref(cur)))
        try:
            with a.covered(37,row) as scene:
                check(position(scene.hwnd,-2,0,0,0,0,0x13))
                with r.spawn(a.APP,["--open",image],row) as (p,_):
                    h=gate.wait_window(EDITOR,p)
                    until(lambda:fg()==h,"foreground")
                    check(position(h,None,140,130,1010,632,4))
                    def matching(mode='fit'):
                        rc=wt.RECT()
                        pt=wt.POINT()
                        check(client(h,c.byref(rc)))
                        check(screen(h,c.byref(pt)))
                        w,ht=rc.right-208,rc.bottom-144
                        scale={'fit':min((w-32)/480,(ht-32)/272),'actual':1,'manual':1.25}[mode]
                        iw,ih=int(480*scale+.5),int(272*scale+.5)
                        dx,dy=(w-iw)//2,(ht-ih)//2
                        x,y=iw//5,ih//6
                        require(fg()==h,"foreground lost")
                        sample=r.read(pt.x+196+dx+x,pt.y+112+dy+y,1,1)[0,0,:3]
                        return bool(abs(sample.astype(int)-data[y*272//ih,x*480//iw]).max()<=2)
                    until(matching,"initial fit")
                    rc=wt.RECT()
                    check(bounds(h,c.byref(rc)))
                    x,y=rc.right-3,rc.bottom-3
                    require(r.at(wt.POINT(x,y))==h,"unsafe drag")
                    r.mouse(x,y,"down")
                    try:
                        time.sleep(.09)
                        start=qpc()
                        r.mouse(x+220,y+147)
                        def resized():
                            rc=wt.RECT()
                            check(bounds(h,c.byref(rc)))
                            return rc.right>x+150
                        until(resized,"native corner drag")
                        try:
                            until(matching,"stale while sizing",1.25)
                            row['live_ms']=(qpc()-start)*1000/r.FREQ
                        except TimeoutError:
                            row['live_ms']=None
                    finally:
                        r.mouse(x+220,y+147,"up")
                    try:
                        until(matching,"fit after release")
                    except TimeoutError:
                        if not base:
                            raise
                        row['fit_after']=False
                        check(r.send(h,0x10,0,0))
                        require(p.wait(timeout=4)==0,"clean exit")
                        return row
                    row['fit_after']=True
                    for i,(command,mode) in enumerate([(125,"actual"),(127,"manual"),(124,"fit")]):
                        a.command(p,h,command)
                        until(lambda:matching(mode),mode)
                        check(position(h,None,140,130,1020+80*i,640+60*i,4))
                        time.sleep(.2)
                        until(lambda:matching(mode),mode+" resized")
                        row[mode]=True
                    require(not gate.text(h).startswith('*'),"resize dirtied document")
                    check(r.send(h,0x10,0,0))
                    require(p.wait(timeout=4)==0,"clean exit")
                    return row
        finally:
            user.SetCursorPos(cur.x,cur.y)
if __name__=="__main__":
    args=argparse.ArgumentParser()
    args.add_argument("log",type=Path)
    args.add_argument("--baseline",action="store_true")
    args.add_argument("--runs",type=int,default=1)
    opts=args.parse_args()
    with opts.log.open("x",encoding="utf-8") as out:
        for i in range(opts.runs):
            row=trial(opts.baseline)
            print(json.dumps(row),file=out,flush=True)
            print(row)
            require(opts.baseline or row['live_ms'] is not None,"failed live fit")
