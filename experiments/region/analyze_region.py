"""Replay each run independently with nearest-rank statistics."""
from collections import Counter, defaultdict
from pathlib import Path
import json
import sys

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"phase1"))
from analyze import stats, counts, load_percent


def metrics(row):
    scale=1000/row["freq"]
    def delta(a,b):
        return round((b-a)*scale,6)
    yield "request_visible",delta(row["request"],row["visible"])
    yield "request_response",delta(row["request"],row["response"])
    yield "visible_sample",delta(row["vis_start"],row["visible"])
    yield "down_response",delta(row["down_start"],row["response"])
    if row["case"]=="reference":
        yield "move_response",delta(row["move_start"],row["response"])
        yield "request_dismissed",delta(row["request"],row["dismissed"])
        return
    if row.get("result"):
        s=row["result"]
        for a,b in (("main","discovery"),("discovery","discovered"),
                    ("capture_start","dib_start"),("dib_start","dib"),("dib","blit_start"),
                    ("blit_start","blit_end"),("blit_end","flush"),("transfer_start","frozen"),
                    ("dim_start","dim_end"),("dim_end","window_start"),("window_start","window_end"),
                    ("show","submit"),("submit","returned"),("down","first_change_return"),
                    ("confirm","crop"),("cancel","closed"),("closed","cleanup")):
            if a in s and b in s:
                yield a+"_"+b,delta(s[a],s[b])
        for name in ("main","flush","frozen","submit","returned","focused","down"):
            if name in s:
                yield "request_"+name,delta(row["request"],s[name])
        if "down" in s:
            yield "down_delivery",delta(row["down_start"],s["down"])
    if "launch" in row:
        launch=row["launch"]
        yield "request_hotkey",delta(row["request"],launch["hotkey"])
        yield "launch",delta(launch["start"],launch["end"])
    else:
        yield "launch",delta(row["request"],row["launched"])
    if "finish" in row:
        yield "finish_exit",delta(row["finish"][0],row["exit"])
    yield "cpu_ms",(row["kernel_100ns"]+row["user_100ns"])/10000
    if "worker" in row:
        for key in ("private_ws","private_commit","ws","peak_ws","peak_commit","handles","threads"):
            yield "worker_"+key,row["worker"][key]
            if "listener" in row and not key.startswith("peak"):
                yield "aggregate_"+key,row["worker"][key]+row["listener"][key]


def report(rows):
    groups=defaultdict(list)
    idle=defaultdict(list)
    trials=[]
    for row in rows:
        if row["kind"]=="trial":
            key="/".join([row["mode"],row["variant"],row["case"]])
            groups[key].append(row)
            trials.append(row)
        if row["kind"]=="idle":
            idle[row["phase"]].append(row)
    result={"total":counts(trials),"groups":{},"idle":{}}
    if trials:
        result["busy"]=load_percent(rows[0]["before"],trials[-1]["after"])
    for key,group in groups.items():
        errors=Counter()
        values=defaultdict(list)
        for row in group:
            if row["status"]!="ok":
                errors[row.get("reason",row["status"])]+=1
            elif "response" in row:
                for k,v in metrics(row):
                    values[k].append(v)
        entry=counts(group)|{"errors":dict(errors)}
        for name,data in values.items():
            entry[name]=stats(data)
        for name in ("request_visible","request_response","request_returned"):
            if name in values:
                for limit in (16.7,50):
                    entry[f"{name}_le_{limit}"]=sum(v<=limit for v in values[name])
        result["groups"][key]=entry
    for phase,samples in idle.items():
        a,b=samples[0],samples[-1]
        seconds=(b["sample_start"]-a["sample_start"])/a["freq"]
        cpu=sum(b[k]-a[k] for k in ("user_100ns","kernel_100ns"))/10000
        result["idle"][phase]=dict(
            seconds=seconds,settle=(a["sample_start"]-a["start"])/a["freq"],
            cpu_ms=cpu,cpu_percent=cpu/10/seconds if seconds else None,
            cycles=b["cycles"]-a["cycles"],busy=load_percent(a,b),
            met=sum(r["private_ws"]<=1048576 for r in samples),
            **{k:stats([r[k] for r in samples]) for k in
               ("threads","handles","ws","private_ws","private_commit","peak_ws","peak_commit")})
    return result


def summarize(folder):
    results={}
    for path in sorted(folder.glob("*.jsonl")):
        results[path.stem]=report([json.loads(r) for r in path.read_text().splitlines()])
    return results


if __name__=="__main__":
    folder=Path("evidence")
    summaries=summarize(folder)
    (folder/"summary.json").write_text(json.dumps(summaries,indent=2,sort_keys=True)+"\n",
                                        encoding="utf-8",newline="\n")
    for run,data in summaries.items():
        print(run,data["total"],data.get("busy"))
