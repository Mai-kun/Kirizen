from pathlib import Path
import tempfile,sys,json,subprocess,os
import argparse
parser = argparse.ArgumentParser(description='Check synthetic PNG content with GDI+ on a prebuilt test harness. No timing claims.')
parser.add_argument('log', type=Path, help='trusted managed test log')
parser.add_argument('output', type=Path)
args = parser.parse_args()
import check_outputs as c
from profiles8 import harnesses
exe=harnesses(args.log)["outputs"]
with tempfile.TemporaryDirectory(dir=c.ROOT/"target") as tmp:
    folder=Path(tmp)
    out=subprocess.run([exe,"--ignored","--exact","png_series","--nocapture"],capture_output=True,env=dict(os.environ,KIRIZEN_OUTPUT_FIXTURE="1",KIRIZEN_OUTPUT_DIR=str(folder)),timeout=150,check=True)
    rows=[json.loads(line.split(b'ROW ',1)[1]) for line in out.stdout.splitlines() if b'ROW ' in line]
    assert len(rows)==54 and {r["file"] for r in rows}=={p.name for p in folder.iterdir()}
    with c.decoder() as verify, args.output.open('x') as log:
        for r in rows:
            p=folder/r["file"]
            c.check_chunks(p,r)
            verify(p,r)
            print(json.dumps({k:r[k] for k in ("seq","pattern","width","height","bytes")}|dict(rgb_exact=True,metadata_free=True)),file=log)
print("GDI+ independent exact and clean",len(rows))
