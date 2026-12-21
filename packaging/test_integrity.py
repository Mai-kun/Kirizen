"""Exercise the verifier on disposable copies of a trusted local build. No installation."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import warnings
import zipfile

import candidate as rc


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def snapshot(root):
    return {p.relative_to(root): (digest(p), p.stat().st_mtime_ns) if p.is_file() else None
            for p in root.rglob('*')}


def probe(label, out, reference, expected='', *, distributed=False):
    command = [sys.executable, '-B', '-O', rc.__file__, 'verify', out]
    if reference is not None:
        command.extend(['--reference', reference])
    if distributed:
        command.append('--distributed')
    before = snapshot(out.parent)
    result = subprocess.run(command, capture_output=True, text=True)
    if snapshot(out.parent) != before:
        raise RuntimeError(f'{label} modified the candidate or reference')
    status = 2 if reference is None else int(bool(expected))
    if result.returncode != status or expected not in result.stderr:
        raise RuntimeError(f'{label} unexpected exit {result.returncode} {result.stderr}')
    print(json.dumps(dict(case=label, exit=status, unchanged=True)), flush=True)


def replace_metadata(out):
    # Simulate replacement of an artifact and both adjacent digest files.
    data = json.loads((out/rc.MANIFEST).read_bytes())
    data['artifacts'] = {name: digest(out/name) for name in rc.ARTIFACTS}
    (out/rc.MANIFEST).write_bytes((json.dumps(data, indent=2) + '\n').encode())
    sums = ''.join(f'{digest(out/name)}  {name}\n' for name in [*rc.ARTIFACTS, rc.MANIFEST])
    (out/rc.SUMS).write_bytes(sums.encode())


def zip_probes(out, synthetic):
    # Use a separate synthetic reference matching the modified outer ZIP so
    # the verifier must actually inspect its members and payload hashes.
    with zipfile.ZipFile(out/rc.ZIP) as archive:
        members = [(name, archive.read(name)) for name in archive.namelist()]
    for label, entries, reason in [
        ('missing marker', members[:-1], 'Unexpected ZIP members'),
        ('nonempty marker', members[:-1] + [(rc.MARKER, b'x')], 'Portable marker'),
        ('duplicate', members + [members[0]], 'Unexpected ZIP members'),
        ('unexpected', members + [('../extra', b'x')], 'Unexpected ZIP members'),
        ('missing notice', [(k, v) for k, v in members if k != 'THIRD_PARTY_NOTICES.txt'],
         'Unexpected ZIP members'),
        ('changed guide', [(k, b'x' if k == 'USAGE.md' else v) for k, v in members],
         'ZIP payload mismatch'),
    ]:
        with zipfile.ZipFile(out/rc.ZIP, 'w') as archive, warnings.catch_warnings():
            warnings.filterwarnings('ignore', 'Duplicate name', UserWarning)
            for name, value in entries:
                archive.writestr(name, value)
        replace_metadata(out)
        shutil.copyfile(out/rc.MANIFEST, synthetic)
        probe('ZIP ' + label, out, synthetic, reason, distributed=True)


def run(build, reference):
    rc.verify(build, reference)
    with tempfile.TemporaryDirectory(prefix='integrity-', dir=rc.ROOT/'target') as tmp:
        root = Path(tmp)
        out = root/'candidate'
        trusted = root/'reference.json'
        shutil.copyfile(reference, trusted)
        shutil.copytree(build, out)
        probe('intact build', out, trusted)
        probe('no reference', out, None, 'verify requires --reference')
        probe('self reference', out, out/rc.MANIFEST, 'independent file')
        probe('absent reference', out, root/'absent.json', 'Integrity verification failed')
        stage = out/'payload'
        for name in rc.FILES:
            path = stage/name
            path.write_bytes(b'changed')
            probe('changed staged ' + name, out, trusted, 'Stage or source mismatch')
            path.unlink()
            probe('missing staged ' + name, out, trusted, 'missing')
            shutil.copyfile(build/'payload'/name, path)
        (stage/'extra').mkdir()
        probe('extra stage directory', out, trusted, 'unexpected')
        probe('unexpected stage in distribution', out, trusted, 'unexpected', distributed=True)
        stage.rename(root/'saved-stage')
        probe('missing stage in build', out, trusted, 'missing')
        probe('intact distribution', out, trusted, distributed=True)
        extra = out/'extra.txt'
        extra.write_bytes(b'unknown')
        probe('unexpected distributed file', out, trusted, 'unexpected', distributed=True)
        extra.unlink()
        for name in rc.DISTRIBUTION:
            path = out/name
            with path.open('ab') as stream:
                stream.write(b'x')
            probe('changed ' + name, out, trusted, 'Reference mismatch for ' + name, distributed=True)
            path.unlink()
            probe('missing ' + name, out, trusted, 'missing', distributed=True)
            shutil.copyfile(build/name, path)
        with (out/rc.SETUP).open('ab') as stream:
            stream.write(b'x')
        replace_metadata(out)
        probe('SETUP with replacement metadata', out, trusted, 'Reference mismatch for manifest.json',
              distributed=True)
        shutil.copyfile(build/rc.SETUP, out/rc.SETUP)
        zip_probes(out, root/'synthetic.json')
    print(json.dumps(dict(status='ok', reference_sha256=digest(reference))))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('build', type=Path)
    parser.add_argument('--reference', type=Path, required=True)
    args = parser.parse_args()
    run(args.build, args.reference)
