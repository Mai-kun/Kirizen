"""Interrupt only a child recording generated video and generated PCM."""
from pathlib import Path
import argparse
import os
import json
import subprocess
import tempfile
import time
from profiles8 import harnesses


def exercise(recorder, scenario):
    with tempfile.TemporaryDirectory(dir=Path('target').resolve()) as tmp:
        folder = Path(tmp)
        output = folder/'recording.mp4'
        spec = '640,360,30,' + ('30' if scenario=='interrupt' else '3') + ',pattern,auto'
        env = dict(os.environ, KIRIZEN_SAMPLE=spec, KIRIZEN_RECORD_PATH=str(output))
        with subprocess.Popen([recorder,'--exact','--ignored','--nocapture','synthetic_recording'],
                              env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT) as proc:
            try:
                deadline = time.monotonic() + 15
                while not list(folder.glob('Kirizen-*.incomplete.mp4')):
                    if time.monotonic() >= deadline or proc.poll() is not None:
                        raise TimeoutError('no incomplete file')
                    time.sleep(.025)
                if output.exists():
                    raise RuntimeError('premature publication')
                if scenario=='interrupt':
                    time.sleep(.35)
                    if proc.poll() is not None:
                        raise RuntimeError('premature exit')
                    proc.terminate()
                else:
                    with output.open('xb') as f:
                        f.write(b'unchanged')
                report = proc.communicate(timeout=30)[0]
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait()
        if proc.returncode==0 or (scenario=='collision' and
            (output.read_bytes()!=b'unchanged' or b'1 failed' not in report)) or (
                scenario=='interrupt' and output.exists()):
            raise RuntimeError('unexpected publication or outcome')
        partial, = folder.glob('Kirizen-*.incomplete.mp4')
        with partial.open('rb') as f:
            size = f.seek(0,2)
        return dict(case=scenario, exit=proc.returncode, sensitive_stage_bytes=size,
                    destination_unchanged=True, child_exited=True)


if __name__=='__main__':
    args=argparse.ArgumentParser(description=__doc__)
    args.add_argument('log',type=Path)
    args.add_argument('out',type=Path)
    opt=args.parse_args()
    recorder=harnesses(opt.log)['kirizen-recorder']
    with opt.out.open('x',encoding='utf-8') as f:
        for name in ('interrupt','collision'):
            print(json.dumps(exercise(recorder,name)),file=f,flush=True)
