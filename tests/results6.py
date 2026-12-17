"""Lead-only offline replay. Run on a completed, sanitized Phase 6 evidence directory."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import compare6
import editor45

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("folder", type=Path)
d = parser.parse_args().folder.resolve(strict=True)


def rows(name):
    with name.open(encoding="utf-8") as file:
        return [json.loads(s) for s in file]


def stats(values):
    seq = sorted(values)
    return dict(n=len(seq), p50=seq[math.ceil(.5*len(seq))-1], p95=seq[math.ceil(.95*len(seq))-1])


def emit(**data):
    print(json.dumps(data, separators=(",",":")))


for name in ["control-editor", "editor", "pairs45", "pairs6"]:
    emit(source=name, editor=editor45.replay(d/(name+".jsonl")))
for name in sorted(d.glob("**/vs*.jsonl")):
    head, *events = rows(name)
    compare6.setup(head["reference"])
    result = compare6.bench.replay(name)
    assert result["complete"] and result["failures"] == 0
    emit(source=name.relative_to(d).as_posix(), reference=head["reference"],
         candidate=head["candidate"], analysis=result)
for name in sorted(d.glob("**/visual.jsonl")):
    shots = rows(name)
    assert len(shots)==4
    for shot in shots:
        file = name.parent/(shot['kind']+('-dark' if shot['dark'] else '-light')+'.png')
        assert shot['status']=='ok' and hashlib.sha256(file.read_bytes()).hexdigest()==shot['sha256']
    emit(source=name.relative_to(d).as_posix(), shots=len(shots))
for name in sorted(d.glob("**/resize.jsonl")):
    samples = rows(name)
    if (name.parent/"third.jsonl").exists():
        samples += rows(name.parent/"third.jsonl")
    assert all(all(row[k] for k in ["fit_after","fit","manual","actual"]) and not row["code"] for row in samples)
    emit(source=name.relative_to(d).as_posix(), live_ms=stats(row["live_ms"] for row in samples))
for name in sorted(d.glob("**/profiles.txt")):
    s=name.read_text()
    assert s.count("success=true exact=true")==6 and "5 passed" in s
    def series(pattern):
        return stats(int(x) for x in re.findall(pattern,s))
    emit(source=name.relative_to(d).as_posix(),
         editing={k:series("history n=[0-9]+.*?"+k+"=([0-9]+)") for k in ("draw_ns","undo_ns","redo_ns","bytes")},
         replay_ns=series("replay n=[0-9]+ undo_ns=([0-9]+)"),
         stitch_ns=series("stitch trial=[0-9]+ ns=([0-9]+)"),
         export_us={k:series("export file="+re.escape(k)+" trial=[0-9]+ us=([0-9]+)")
                    for k in ("gradient.png","gradient.webp","q60.jpg","q90.jpg","alpha.webp")},
         ocr_us={k:series("ocr language="+k+" trial=[0-9]+ total_us=([0-9]+)") for k in ("en-US","ru")})

# Cross-check outcomes and image identity. Native pixel assertions run during collection.
bins = {r["exe"]: r["sha256"] for r in rows(d/"imports.jsonl") if r["folder"]=="release"}
for suite,kind,count in [("modes","mode",17),("workflow","workflow",3),("flow","flow",4),
                         ("output","output",1),("smoke","trial",11)]:
    data = rows(d/"final"/(suite+".jsonl"))
    trials = [r for r in data if r["kind"]==kind]
    assert len(trials)==count and all(r["status"]=="ok" and not r.get("forced") for r in trials)
    if suite=="flow":
        assert data[0]["sha256"] == bins["kirizen.exe"]
        assert trials[1]["decoded"] and trials[3]["disabled_no_write"]
    if suite=="output":
        r=trials[0]
        assert r["binary"]==bins["kirizen.exe"] and r["exact"] and not r["WebP"]["max"]
        assert max(r["JPEG"]["mae"])<=4
    emit(source=suite, successful=count)
for name in ["direct","resident"]:
    host=rows(d/"final"/("vs45-"+name+".jsonl"))[0]
    for exe,(digest,_) in host["builds"]["45"].items():
        assert bins[exe]==digest
m=rows(d/"menu.jsonl")[1]
assert all(m[k] for k in ("registered","removed","rollback","rebind","stopped"))
emit(source="tray",menu_kib=[r["private_ws"]//1024 for r in m["menu_cycles"]],
     disabled_kib=m["after_menu_disable"]["private_ws"]//1024)
large=rows(d/"release.jsonl")[0]
assert large["binary"]==bins["kirizen.exe"] and large["status"]=="ok"
assert len(large["strokes"])==45 and large["save_blocked"] and large["masked_pixels"]==201*181
emit(source="large", preview=large["down_preview_ms"],release=large["up_midpoint_ms"])
