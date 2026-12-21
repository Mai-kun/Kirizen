"""Use BuildMgr for creation and builds. Run read-only verification directly."""
import argparse
import os
import hashlib
import json
import re
from pathlib import Path
import shutil
import stat
import subprocess
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / 'target/release'
EXE = ['kirizen.exe','kirizen-settings.exe','kirizen-listener.exe','kirizen-recorder.exe']
FILES = [*EXE,'LICENSE','THIRD_PARTY_NOTICES.txt','USAGE.md']
VERSION = tomllib.loads((ROOT/'Cargo.toml').read_text('utf8'))['package']['version']
PREFIX = f'kirizen-{VERSION}-windows-x64'
ZIP = PREFIX + '-portable.zip'
SETUP = PREFIX + '-setup.exe'
ARTIFACTS = [ZIP, SETUP]
MANIFEST = 'manifest.json'
SUMS = 'SHA256SUMS.txt'
DISTRIBUTION = [*ARTIFACTS, MANIFEST, SUMS]
MARKER = 'kirizen.portable'


def sha(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def run(*cmd):
    print('>', *cmd, flush=True)
    subprocess.run(cmd, check=True, cwd=ROOT)


def inventory():
    packages = tomllib.loads((ROOT/'Cargo.lock').read_text('utf8'))['package']
    locked = {(p['name'],p['version']) for p in packages if 'source' in p}
    text = (ROOT/'THIRD_PARTY_NOTICES.txt').read_text('utf8')
    listed = set(re.findall(r'^([\w-]+) (\d[\w.+-]*) \(',text,re.M))
    if locked != listed:
        raise ValueError(f'Update license inventory for {locked ^ listed}')
    if 'Copyright (c) 2026 Mai-kun' not in (ROOT/'LICENSE').read_text('utf8'):
        raise ValueError('Kirizen license missing')
    print(f'Notices cover {len(locked)} locked packages. Review licenses and current advisories separately.')


def gate():
    # Restrict path rewriting to this build, preserving existing toolchain flags.
    flags = os.environ.get('CARGO_ENCODED_RUSTFLAGS')
    args = flags.split('\x1f') if flags else os.environ.get('RUSTFLAGS', '').split()
    home = Path.home()
    for path, label in [(home, 'profile'), (ROOT, 'kirizen'),
                        (Path(os.environ.get('CARGO_HOME', home/'.cargo')), 'cargo')]:
        for prefix in sorted({str(path.resolve()), path.resolve().as_posix()}):
            args.append(f'--remap-path-prefix={prefix}=/build/{label}')
    os.environ['CARGO_ENCODED_RUSTFLAGS'] = '\x1f'.join(args)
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


def source(name):
    base = BIN if name in EXE else ROOT/'packaging' if name == 'USAGE.md' else ROOT
    return base/name


def payload_digest(name):
    if name == 'THIRD_PARTY_NOTICES.txt':
        from notices import assemble
        return hashlib.sha256(assemble()).hexdigest()
    return sha(source(name))


def package(out):
    from binary_privacy import check
    for name in EXE:
        check(source(name))
    stage = out/'payload'
    out.mkdir(parents=True, exist_ok=True)
    check_directory(out, [])
    stage.mkdir()
    for name in FILES:
        if name == 'THIRD_PARTY_NOTICES.txt':
            from notices import assemble
            (stage/name).write_bytes(assemble())
        else:
            shutil.copyfile(source(name), stage/name)
    with zipfile.ZipFile(out/ZIP,'x',zipfile.ZIP_DEFLATED) as z:
        for name in FILES:
            z.write(stage/name, name)
        z.writestr(MARKER, b'')
    installer(out)


def installer(out):
    from binary_privacy import check
    stage = out/'payload'
    check_directory(out, [ZIP], staged=True)
    check_directory(stage, FILES)
    for name in EXE:
        check(stage/name)
    configured = os.environ.get("KIRIZEN_ISCC")
    compiler = Path(configured) if configured else ROOT/"target/tools13/inno/ISCC.exe"
    if not compiler.is_absolute() or not compiler.is_file():
        raise ValueError("Provide the absolute path to the reviewed Inno Setup 7 compiler in KIRIZEN_ISCC")
    run(compiler, "/Q", f"/DStage={stage.resolve()}", f"/DReleaseVersion={VERSION}",
        f"/O{out.resolve()}", f"/F{Path(SETUP).stem}", ROOT/"packaging/kirizen.iss")
    check_path(out/SETUP)


def check_path(path, *, directory=False):
    info = path.lstat()
    reparse = getattr(info, 'st_file_attributes', 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    kind = stat.S_ISDIR if directory else stat.S_ISREG
    if reparse or not kind(info.st_mode) or (not directory and info.st_nlink != 1):
        raise ValueError(f'Unexpected file type or link at {path}')


def check_directory(path, files, *, staged=False):
    check_path(path, directory=True)
    names = {p.name for p in path.iterdir()}
    expected = set(files)
    if staged:
        expected.add('payload')
    if names != expected:
        raise ValueError(f'{path.name} missing {expected - names}, unexpected {names - expected}')
    for name in files:
        check_path(path/name)


def check_payload(out, hashes, *, distributed=False):
    if not distributed:
        check_directory(out/'payload', FILES)
        for name in FILES:
            if sha(out/'payload'/name) != hashes[name] or payload_digest(name) != hashes[name]:
                raise ValueError(f'Stage or source mismatch for {name}')
    with zipfile.ZipFile(out/ZIP) as archive:
        members = archive.infolist()
        if [m.orig_filename for m in members] != [*FILES, MARKER]:
            raise ValueError('Unexpected ZIP members')
        for member in members:
            kind = stat.S_IFMT(member.external_attr >> 16)
            if kind not in (0, stat.S_IFREG) or member.external_attr & (
                    stat.FILE_ATTRIBUTE_DIRECTORY | stat.FILE_ATTRIBUTE_REPARSE_POINT):
                raise ValueError(f'Invalid ZIP file type for {member.filename}')
            with archive.open(member) as f:
                if member.filename == MARKER:
                    if member.file_size or f.read(1):
                        raise ValueError('Portable marker must be empty')
                elif hashlib.file_digest(f, 'sha256').hexdigest() != hashes[member.filename]:
                    raise ValueError(f'ZIP payload mismatch for {member.filename}')


def checksums(artifacts, manifest):
    hashes = {**artifacts, MANIFEST: hashlib.sha256(manifest).hexdigest()}
    return ''.join(f'{hashes[name]}  {name}\n' for name in [*ARTIFACTS, MANIFEST]).encode('ascii')


def create_metadata(out):
    check_directory(out, ARTIFACTS, staged=True)
    payload = {name: payload_digest(name) for name in FILES}
    check_payload(out, payload)
    artifacts = {name: sha(out/name) for name in ARTIFACTS}
    data = dict(version=VERSION, platform="Windows x64", signed=False, public=False,
                payload=payload, artifacts=artifacts)
    manifest = (json.dumps(data, indent=2) + '\n').encode('utf8')
    with (out/MANIFEST).open('xb') as f:
        f.write(manifest)
    with (out/SUMS).open('xb') as f:
        f.write(checksums(artifacts, manifest))
    print(json.dumps(data))


def unique_keys(items):
    result = dict(items)
    if len(result) != len(items):
        raise ValueError('Duplicate manifest key')
    return result


def verify(out, reference, *, distributed=False):
    """Compare to a separately retained trusted manifest. Never install or extract."""
    check_directory(out, DISTRIBUTION, staged=not distributed)
    check_path(reference)
    if reference.resolve().is_relative_to(out.resolve()) or reference.samefile(out/MANIFEST):
        raise ValueError('Reference must be an independent file outside the candidate')
    manifest = reference.read_bytes()
    data = json.loads(manifest.decode('utf8'), object_pairs_hook=unique_keys)
    if (not isinstance(data, dict) or
            data.keys() != {'version', 'platform', 'signed', 'public', 'payload', 'artifacts'} or
            data['version'] != VERSION or data['platform'] != 'Windows x64' or
            data['signed'] is not False or data['public'] is not False):
        raise ValueError('Unexpected reference identity')
    for key, names in [('artifacts', ARTIFACTS), ('payload', FILES)]:
        hashes = data[key]
        if (not isinstance(hashes, dict) or hashes.keys() != set(names) or
                any(not isinstance(h, str) or not re.fullmatch('[0-9a-f]{64}', h)
                    for h in hashes.values())):
            raise ValueError(f'Invalid reference {key}')
    for name, expected in [(MANIFEST, manifest), (SUMS, checksums(data['artifacts'], manifest))]:
        with (out/name).open('rb') as f:
            if f.read(len(expected) + 1) != expected:
                raise ValueError(f'Reference mismatch for {name}')
    for name in ARTIFACTS:
        if sha(out/name) != data['artifacts'][name]:
            raise ValueError(f'Reference mismatch for {name}')
    check_payload(out, data['payload'], distributed=distributed)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('step',choices=['all','gate','package','installer','verify'])
    parser.add_argument('out',type=Path)
    parser.add_argument('--reference', type=Path, help='independently retained trusted manifest')
    parser.add_argument('--distributed', action='store_true', help='require exactly four files, no stage')
    opt=parser.parse_args()
    if opt.step == 'verify':
        if opt.reference is None:
            parser.error('verify requires --reference')
        try:
            verify(opt.out, opt.reference, distributed=opt.distributed)
        except (ValueError, OSError, zipfile.BadZipFile) as exc:
            parser.exit(1, f'Integrity verification failed. {exc}\n')
        print(f'Verified Kirizen {VERSION} against the supplied reference. Unsigned local candidate.')
        raise SystemExit(0)
    if opt.reference is not None or opt.distributed:
        parser.error('--reference and --distributed apply only to verify')
    inventory()
    if opt.step in ('all','gate'):
        gate()
    dest=opt.out.resolve()
    if opt.step in ('all','package'):
        package(dest)
    if opt.step=='installer':
        installer(dest)
    if opt.step!='gate':
        create_metadata(dest)
