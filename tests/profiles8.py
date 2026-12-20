"""Run from the root with a trusted timing test log. No desktop pixels. Clipboard contention only, no read or write."""
from pathlib import Path
import argparse
import os
import re
import subprocess
import sys
import tempfile


def harnesses(log):
    images = {}
    for unit, name in re.findall(r'Running (?:unittests )?(\S+) \((target[\\/]release[\\/][^)]+\.exe)\)', log.read_text('utf-8-sig')):
        binary = Path(name).resolve(strict=True)
        if not binary.is_relative_to(Path("target/release").resolve()):
            raise ValueError("outside release")
        images[Path(unit).stem] = binary
    return images


def run(cmd, env, evidence, marker):
    proc = subprocess.run(cmd, capture_output=True, timeout=100, env=env)
    with evidence.open('xb') as f:
        f.write(proc.stdout + proc.stderr)
    print(evidence.name, proc.returncode, flush=True)
    proc.check_returncode()
    if marker not in proc.stdout:
        raise ValueError("missing test marker")


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('log', type=Path)
    parser.add_argument('out', type=Path)
    args = parser.parse_args()
    binaries = harnesses(args.log)
    opts = ["--ignored","--nocapture","--test-threads=1"]
    with tempfile.TemporaryDirectory(dir=Path("target").resolve()) as tmp:
        folder = Path(tmp)/"fixtures"
        env = dict(os.environ, KIRIZEN_CODEC_FIXTURE=str(folder), KIRIZEN_OUTPUT_FIXTURE='1')
        run([binaries["main"],*opts],env,args.out/"profiles.txt",b"5 passed")
        run([sys.executable,"-B","tests/decode6.py",folder],env,args.out/"decode.txt",b"black1.png")
        run([binaries["lib"],*opts,"--exact","clipboard::tests::contention"],env,
            args.out/"contention.txt",b"1 passed")
        run([binaries["outputs"],*opts,"--exact","clipboard_prepare"],env,
            args.out/"prepare.txt",b"1 passed")
        env.update(KIRIZEN_SAMPLE="640,360,30,1,silent,auto",
                   KIRIZEN_RECORD_PATH=str(Path(tmp)/'never.mp4'))
        run([binaries['kirizen-recorder'],*opts,'--exact','synthetic_recording'],env,
            args.out/"veto.txt",b"vetoed silent fixture")
        if Path(env["KIRIZEN_RECORD_PATH"]).exists():
            raise ValueError('silent output published')
