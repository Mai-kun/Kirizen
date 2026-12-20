"""Replay retained synthetic recorder samples without a graphical session."""
import json
from pathlib import Path
import math
import re
import sys


def busy(before, after):
    total = sum(after[k]-before[k] for k in ("system_kernel","system_user"))
    return round(100*(1-(after["system_idle"]-before["system_idle"])/total),2)


def describe(items):
    items=sorted(items)
    def pct(q):
        return items[math.ceil(q*len(items))-1]
    return [len(items),items[0],pct(.5),pct(.95),items[-1]] if items else None


def replay(row):
    result={k:row.get(k) for k in ("status","scenario")}
    if "output" not in row:
        return result
    assert row["exit"]>=row["start"]
    result["load"]=busy(row["before"],row["after"])
    output=row["output"]
    samples=row["resources"]
    if samples:
        assert len({(r["pid"],r["created"]) for r in samples})==1
        result.update({k:max(r[k] for r in samples) for k in
                       ("private_ws","ws","peak_ws","private_commit","handles")})
        used=lambda r:r["kernel_100ns"]+r["user_100ns"]
        result["cpu_core_s"]=round(used(samples[-1])/1e7,3)
    if row["status"]!="ok":
        return result
    assert row["code"]==0 and row["bytes"]>0
    values={k:int(v) for k,v in re.findall(r"(\w+): (\d+)",output)}
    slots=math.prod(int(v) for v in row["scenario"].split(",")[2:4])
    assert values["samples"]+values["dropped"]==slots
    result.update(values)
    result["wall_ms"]=round(1000*(row["exit"]-row["start"])/row["freq"])
    result["interval_us"]=describe(json.loads(re.search(r"intervals: (\[.*?\])",output)[1]))
    result["kbps"]=round(row["bytes"]*8/values["duration_ms"])
    if isinstance(row["decoded"],str):
        assert row["reader"]==0 and "1 passed" in row["decoded"]
        count=int(re.search(r"video samples=(\d+)",row["decoded"])[1])
        assert count==values["samples"]
        peaks=re.findall(r"peak_abs=(\d+)",row["decoded"])
        if peaks:
            result["av_peak_ms"]=max(map(int,peaks))/10000
        marker=re.search(r"changes=(\d+) reversals=(\d+) frame_ids=(\[.*?\])",row["decoded"])
        if marker:
            ids=json.loads(marker[3])
            assert len(ids)==count and int(marker[2])==0
            assert int(marker[1])==sum(a!=b for a,b in zip(ids,ids[1:]))
            result["decoded_distinct"]=len(set(ids))
            result["decoded_changes"]=int(marker[1])
            result["distinct_per_s"]=round(len(set(ids))*1000/values["duration_ms"],2)
        readings=[s["max_pct"]["VideoEncode"] for s in row.get("gpu_samples",[]) if "VideoEncode" in s["max_pct"]]
        result["gpu_encode_pct"]=describe(readings)
        result["encoder"]=re.findall(r"encoder_\w+=[^\n]*",output)
    else:
        count=len(row["decoded"])
        assert count==values["samples"]
    result["fps"]=round(count*1000/values["duration_ms"],2)
    return result


if __name__=="__main__":
    for path in sorted(Path(sys.argv[1]).glob("media*.jsonl")):
        for line in path.read_text("utf8").splitlines():
            print(json.dumps(replay(json.loads(line))))
