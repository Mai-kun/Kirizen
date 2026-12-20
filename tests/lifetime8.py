"""Lead-only. Use an unattended synthetic desktop, no clipboard output."""
import argparse
import ctypes
from pathlib import Path
import tempfile
import json
import shutil
import time
import app as a
import product


def run(suite, write):
    # Loaded stability uses sparse functional checks only. Keep the two
    # five-minute idle traces but never publish activation timing from it.
    stability = suite == "stability"
    timing = suite == 'dispatch'
    folder = a.ROOT/'target/timing8' if timing else a.BIN
    with tempfile.TemporaryDirectory(dir=a.ROOT/'target') as tmp:
        base=Path(tmp)
        (base/'kirizen.portable').touch()
        for name in ('kirizen.exe','kirizen-listener.exe'):
            shutil.copyfile(folder/name,base/name)
        a.ensure_idle()
        a.require(not a.r.find(product.LISTENER,None),'listener already present')
        a.APP=base/'kirizen.exe'
        display=a.r.monitor_details()
        a.require([(d['x'],d['y'],d['w'],d['h'],d['dpi'],d['color']) for d in display]==
                  [(0,0,1920,1080,96,'SDR'),(-1920,0,1920,1080,96,'SDR')],'geometry')
        write(dict(kind='host',suite=suite,freq=a.FREQ,displays=display,
                   preflight=[dict(functional_only=True,compiler=product.compilers())] if stability else a.preflight(),context=a.context(),
                   hashes={p.name:a.r.digest(p) for p in base.glob('*.exe')}))
        a.ensure_idle()
        with tempfile.TemporaryFile() as diagnostics:
            # Unrelated work can begin after the preflight. Flag it without
            # discarding any listener observations or scoring those as quiet.
            def idle_sample(row):
                if row["seq"] % 30 == 0:
                    row["compiler_visible"] = product.compilers()
                write(row)

            with a.resident(write,base/'kirizen-listener.exe',stream=diagnostics) as (proc,job):
                if not timing:
                    a.idle(proc,idle_sample,'before')
                    a.ensure_idle()
                position=a.wt.POINT()
                a.check(a.r.cursor(ctypes.byref(position)))
                try:
                    for n in range(3 if timing else 100):
                        a.require(a.r.monitor_details()==display,'display changed')
                        if stability:
                            time.sleep(1)
                            deferred = None
                        else:
                            deferred = product.quiet()
                        row=dict(kind='trial',deferred_s=deferred,freq=a.FREQ,seq=n,index=37 if not timing and n%10==9 else 45+n,mode='A',
                                 case='save' if not timing and n%10==9 else 'fast',status='failed')
                        try:
                            with tempfile.TemporaryDirectory(dir=base) as out, a.covered(row["index"],row) as scene:
                                row['before']=a.system_times()
                                a.trial(row,scene,proc,job,Path(out))
                                row['after']=a.system_times()
                                row['compiler_after'] = product.compilers()
                                row['status']='ok'
                        finally:
                            if stability:
                                row = {k: row[k] for k in ("kind","seq","case","status","code","listener","worker","compiler_after") if k in row}
                            write(row)
                finally:
                    a.user.SetCursorPos(position.x,position.y)
                if not timing:
                    a.idle(proc,idle_sample,'after')
            diagnostics.seek(0)
            marks=[(k,int(v)) for k,v in (line.split() for line in diagnostics.read().decode().splitlines())]
            if timing:
                write(dict(kind='diagnostics',marks=marks))
                for name in ('listener_hotkey','listener_dispatch','listener_spawn','listener_spawned','listener_complete'):
                    a.require(sum(key==name for key,_ in marks)==3,'missing '+name)
        write(dict(kind='end',compiler=product.compilers(),context=a.context()))


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('suite',choices=['dispatch','idle','stability'])
    parser.add_argument('log',type=Path)
    opt=parser.parse_args()
    with opt.log.open('x',encoding='utf8') as file:
        run(opt.suite,lambda row:print(json.dumps(row,separators=(',',':')),file=file,flush=True))
