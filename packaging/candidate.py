"""Run from the root via BuildMgr. No nested launcher, installs, signing or uploads."""
import argparse
import hashlib
import json
import re
from pathlib import Path
import shutil
import subprocess
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / 'target/release'
EXE = ['kirizen.exe','kirizen-settings.exe','kirizen-listener.exe','kirizen-recorder.exe']
FILES = [*EXE,'LICENSE','THIRD_PARTY_NOTICES.txt','USAGE.md']
VERSION = tomllib.loads((ROOT/'Cargo.toml').read_text('utf8'))['package']['version']
PREFIX = f'kirizen-{VERSION}-windows-x64'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(*cmd):
    print('>', *cmd, flush=True)
    subprocess.run(cmd, check=True, cwd=ROOT)


def inventory():
    packages = tomllib.loads((ROOT/'Cargo.lock').read_text('utf8'))['package']
    locked = {(p['name'],p['version']) for p in packages if 'source' in p}
    text = (ROOT/'THIRD_PARTY_NOTICES.txt').read_text('utf8')
    listed = set(re.findall(r'^([\w-]+) ([\d.]+) \(',text,re.M))
    if locked != listed:
        raise ValueError(f'Update license inventory for {locked ^ listed}')
    if 'Copyright (c) 2026 Mai-kun' not in (ROOT/'LICENSE').read_text('utf8'):
        raise ValueError('Kirizen license missing')
    print(f'Notices cover {len(locked)} locked packages. Review licenses and current advisories separately.')


def gate():
    run('cargo','fmt','--check')
    failures = []
    for phase in [
        ('clippy','--keep-going','--','-D','warnings'),
        ('clippy','--keep-going','--features','timing','--','-D','warnings'),
        ('test','--features','timing','--no-fail-fast','--','--test-threads=1'),
    ]:
        try:
            run('cargo',phase[0],'--frozen','--release','--all-targets',*phase[1:])
        except subprocess.CalledProcessError:
            failures.append(phase)
    if failures:
        raise SystemExit(f'Package withheld after gate failures {failures}')
    run('cargo','build','--frozen','--release','--features','timing','--bin','kirizen','--bin','kirizen-listener')
    directory = ROOT/'target/timing8'
    directory.mkdir(exist_ok=True)
    for name in ('kirizen.exe','kirizen-listener.exe'):
        shutil.copyfile(BIN/name, directory/name)
    run('cargo','build','--frozen','--release','--bins')


def stage_files(stage):
    stage.mkdir(parents=True)
    for name in FILES:
        base = BIN if name in EXE else ROOT/'packaging' if name=='USAGE.md' else ROOT
        shutil.copyfile(base/name,stage/name)


def package(out):
    stage = out/'payload'
    stage_files(stage)
    zipfile_path = out/(PREFIX+'-portable.zip')
    with zipfile.ZipFile(zipfile_path,'x',zipfile.ZIP_DEFLATED) as z:
        for name in FILES:
            z.write(stage/name, name)
        z.writestr('kirizen.portable', b'')
    installer(out)


def installer(out):
    stage = out/'payload'
    msi = out/(PREFIX+'.msi')
    run('powershell.exe','-NoProfile','-NonInteractive','-File','packaging/installer.ps1',
        '-Source',stage,'-Output',msi,'-Version',VERSION)
    run('powershell.exe','-NoProfile','-NonInteractive','-File','packaging/inspect-msi.ps1',
        '-Path',msi,'-Source',stage,'-Version',VERSION)


def verify(out, portable_only=False, *, create=False):
    stage = out/'payload'
    hashes = {name:sha(stage/name) for name in FILES}
    for name in FILES:
        base = BIN if name in EXE else ROOT/'packaging' if name=='USAGE.md' else ROOT
        assert hashes[name]==sha(base/name),name
    files = [out/(PREFIX+'-portable.zip')]
    if not portable_only:
        files.append(out/(PREFIX+'.msi'))
    with zipfile.ZipFile(files[0]) as z:
        assert z.namelist()==FILES+['kirizen.portable'] and not z.read('kirizen.portable')
        assert z.testzip() is None
        for name in FILES:
            assert hashlib.sha256(z.read(name)).hexdigest()==hashes[name]
    data = dict(version=VERSION, platform="Windows x64", signed=False, public=False,
                payload=hashes, artifacts={p.name:sha(p) for p in files})
    manifest = out/'manifest.json'
    if create:
        with manifest.open('x',encoding='utf8') as f:
            f.write(json.dumps(data,indent=2)+'\n')
        with (out/'SHA256SUMS.txt').open('x',encoding='utf8') as f:
            f.write(''.join(f'{sha(p)}  {p.name}\n' for p in [*files,manifest]))
    assert json.loads(manifest.read_text('utf8'))==data
    assert (out/'SHA256SUMS.txt').read_text('utf8')==''.join(f'{sha(p)}  {p.name}\n' for p in [*files,manifest])
    print(json.dumps(data))


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('step',choices=['all','gate','package','installer','verify','portable-only'])
    parser.add_argument('out',type=Path)
    opt=parser.parse_args()
    if __debug__ is False:
        raise RuntimeError('Assertions must be enabled')
    inventory()
    if opt.step in ('all','gate'):
        gate()
    dest=opt.out.resolve()
    if opt.step in ('all','package'):
        package(dest)
    if opt.step=='installer':
        installer(dest)
    if opt.step!='gate':
        verify(dest,opt.step=='portable-only',create=opt.step!='verify')
