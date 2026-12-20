"""Reconcile trusted candidate evidence without running the application."""
from pathlib import Path
import argparse
import json
import math
import results7
import replay_app


def rows(path):
    return [json.loads(line) for line in path.read_text("utf-8-sig").splitlines()]


def summary(values):
    data = sorted(values)
    assert data
    return dict(n=len(data), minimum=data[0], p50=data[math.ceil(.5*len(data))-1],
                p95=data[math.ceil(.95*len(data))-1], maximum=data[-1])


def activation(path):
    data = rows(path)
    hz = data[0]["freq"]
    assert data[0]["reference"]=="7" and data[0]["candidate"]=="8"
    runs = [r for r in data if r['kind']=='trial']
    assert runs and data[-1]['kind']=='end'
    for label in sorted({r['version'] for r in runs}):
        group = [r for r in runs if r['version']==label]
        assert all(r["status"]=="ok" for r in group)
        def delta(row, key):
            return round((row[key]-row['request'])*1000/hz,4)
        ms = [delta(r,'response') for r in group]
        out = dict(source=path.name, version={'32':'7','45':'8'}.get(label,label),
                   ms=summary(ms), visible=summary(delta(r,'visible') for r in group),
                   within50=sum(n<=50 for n in ms), within16_7=sum(n<=16.7 for n in ms),
                   host_busy=summary(results7.busy(r['before'],r['after']) for r in group),
                   compiler_after=sum(r['compiler_after'] for r in group))
        if label=='timing':
            names='request main settings configured capture gdi_start blit copied detached pixels frame window submit returned'.split()
            stamps = [r|r['timing'] for r in group]
            out['segments_ms'] = {a+'-'+b:summary(round((r[b]-r[a])*1000/hz,4)
                for r in stamps) for a,b in zip(names,names[1:])}
        print(json.dumps(out))


def idle(path):
    data=rows(path)
    trials=[r for r in data if r['kind']=='trial']
    assert len(trials)==100 and all(r['status']=='ok' for r in trials)
    assert sum(r.get('decoded',False) for r in trials)==10
    assert data[-1]['kind']=='end'
    identity=replay_app.identity(next(r['initial'] for r in data if r['kind']=='registration'))
    for t in trials:
        replay_app.sample(t['listener'],identity)
    for phase in ('before','after'):
        samples=[r for r in data if r['kind']=='idle' and r['phase']==phase]
        assert [r['seq'] for r in samples]==list(range(301))
        assert len({(r['pid'],r['created']) for r in samples})==1
        first,last=samples[0],samples[-1]
        print(json.dumps(dict(source=path.name,phase=phase,protocol=replay_app.idle(samples,identity,data[0]['freq']),seconds=(last['sample_end']-first['sample_start'])/data[0]['freq'],
             within=sum(r['private_ws']<=1048576 for r in samples),
             cpu_ms=sum(last[k]-first[k] for k in ('kernel_100ns','user_100ns'))/10000,
             resources={k:summary(r[k] for r in samples)
                        for k in ('private_ws','ws','private_commit','threads','handles')})))


def dispatch(path):
    data=rows(path)
    trials=[r for r in data if r['kind']=='trial']
    assert data[-1]['kind']=='end' and len(trials)==3
    marks=next(r['marks'] for r in data if r['kind']=='diagnostics')
    for t in trials:
        start=t['request']
        times={k:round((v-start)*1000/t['freq'],4) for k,v in marks
               if 0<=v-start<next((o['request']-start for o in trials if o['request']>start),10**12)}
        assert 0<=times['listener_hotkey']<=times['listener_dispatch']<=times['listener_spawn']<=times['listener_spawned']<=times['listener_complete']
        print(json.dumps(dict(source=path.name,seq=t['seq'],ms=times)))


if __name__=='__main__':
    args=argparse.ArgumentParser(description=__doc__)
    args.add_argument('folder',type=Path)
    opt=args.parse_args()
    for name in ('direct','resident','timing'):
        activation(opt.folder/f'vs7-{name}.jsonl')
    dispatch(opt.folder/'dispatch.jsonl')
    path=opt.folder/'idle.jsonl'
    if (opt.folder/'steady.jsonl').is_file():
        path=opt.folder/'steady.jsonl'
    observations=rows(path)
    if observations and observations[-1].get('kind')=='end':
        idle(path)
    else:
        print(json.dumps(dict(source=path.name, status='incomplete', observations=len(observations))))
        raise SystemExit('stable idle not qualified')
