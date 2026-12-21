"""Sign and verify an OFFLINE TEST catalog with a disposable key. Never run payloads.

Use trusted local directories and private temporary storage. The exported public
key documents the rehearsal only. It cannot establish release provenance.
"""
import argparse
from contextlib import contextmanager
import hashlib
import io
import json
import lzma
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tarfile
from tempfile import TemporaryDirectory
import time
import zipfile

import candidate


VERSION = '0.1.0'
SCHEMA = 'kirizen-offline-test-v1'
PUBLISHER = 'TEST ONLY'
TTL = 86400
LIMIT = 64 * 1024 * 1024
PROGRAMS = {'kirizen', 'kirizen-recorder', 'check-runtime.sh'}
NATIVE = PROGRAMS | {'LICENSE', 'THIRD_PARTY_NOTICES.txt', 'USAGE.md', 'DEPENDENCIES.md'}


def openssl(work, *args):
    if os.name == 'nt':
        git = Path(os.environ['ProgramFiles']) / 'Git'
        binary = next((p for p in (git/'mingw64/bin/openssl.exe', git/'usr/bin/openssl.exe')
                       if p.is_file()), None)
    else:
        binary = shutil.which('openssl')
    if not binary:
        raise FileNotFoundError('Need OpenSSL 3 from Git for Windows or Linux')
    subprocess.run([binary, *args], cwd=work, stdin=subprocess.DEVNULL,
                   capture_output=True, check=True, timeout=15)


@contextmanager
def test_signer():
    with TemporaryDirectory(prefix='kirizen-test-key-') as tmp:
        work = Path(tmp)
        openssl(work, 'genpkey', '-algorithm', 'ED25519', '-out', 'key.pem')
        openssl(work, 'pkey', '-in', 'key.pem', '-pubout', '-out', 'public.pem')

        def sign(raw):
            (work/'input').write_bytes(raw)
            openssl(work, 'pkeyutl', '-sign', '-rawin', '-inkey', 'key.pem',
                    '-in', 'input', '-out', 'signature')
            return (work/'signature').read_bytes()

        yield (work/'public.pem').read_bytes(), sign


def targets(version):
    win = f'kirizen-{version}-windows-x64'
    linux = f'kirizen-{version}-experimental-linux-x86_64'
    return {
        'portable': ('windows', 'x64', win + '-portable.zip'),
        'inno': ('windows', 'x64', win + '-setup.exe'),
        'native': ('linux', 'x86_64', linux + '.tar.xz'),
        'appimage': ('linux', 'x86_64', linux + '.AppImage'),
    }


def read_file(path):
    candidate.check_path(path)
    with path.open('rb') as stream:
        data = stream.read(LIMIT + 1)
    if not 0 < len(data) <= LIMIT:
        raise ValueError('Invalid artifact length')
    return data


def catalog(source, version, now):
    files = targets(version)
    candidate.check_directory(source, [name for _, _, name in files.values()])
    artifacts = []
    for kind, (platform, arch, name) in files.items():
        data = read_file(source/name)
        artifacts.append(dict(platform=platform, arch=arch, name=name, format=kind,
                              size=len(data), sha256=hashlib.sha256(data).hexdigest()))
    return dict(schema=SCHEMA, publisher=PUBLISHER, version=version,
                issued=now, expires=now + TTL, artifacts=artifacts)


def version_tuple(version):
    parts = version.split('.') if isinstance(version, str) else []
    if len(parts) != 3 or not all(re.fullmatch(r'0|[1-9][0-9]{0,4}', p) and int(p) <= 65535 for p in parts):
        raise ValueError('Invalid stable version')
    return tuple(map(int, parts))


def verify(raw, signature, pinned_key, now, current=None):
    if not 0 < len(raw) <= 16384 or len(signature) != 64:
        raise ValueError('Invalid metadata or signature length')
    with TemporaryDirectory(prefix='kirizen-verify-') as tmp:
        work = Path(tmp)
        (work/'public.pem').write_bytes(pinned_key)
        (work/'input').write_bytes(raw)
        (work/'signature').write_bytes(signature)
        try:
            openssl(work, 'pkeyutl', '-verify', '-rawin', '-pubin', '-inkey', 'public.pem',
                    '-in', 'input', '-sigfile', 'signature')
        except subprocess.CalledProcessError as error:
            raise ValueError('Signature rejected') from error

    doc = json.loads(raw.decode('utf8'), object_pairs_hook=candidate.unique_keys)
    if (not isinstance(doc, dict) or
            doc.keys() != {'schema', 'publisher', 'version', 'issued', 'expires', 'artifacts'} or
            doc['schema'] != SCHEMA or doc['publisher'] != PUBLISHER):
        raise ValueError('Unexpected test identity')
    issued, expires = doc['issued'], doc['expires']
    if (type(issued) is not int or type(expires) is not int or
            not issued <= now < expires <= issued + TTL):
        raise ValueError('Invalid validity window')
    version = version_tuple(doc['version'])
    if doc['version'] in ('0.1.1','0.1.2') or current in ('0.1.1','0.1.2'):
        raise ValueError('Private channel')
    if current is not None and version <= version_tuple(current):
        raise ValueError('Replay or downgrade')
    expected = targets(doc['version'])
    if not isinstance(doc['artifacts'], list):
        raise ValueError('Invalid catalog')
    for entry in doc['artifacts']:
        if (not isinstance(entry, dict) or
                entry.keys() != {'platform', 'arch', 'format', 'name', 'size', 'sha256'} or
                not isinstance(entry['format'], str) or
                expected.pop(entry['format'], None) != (entry['platform'], entry['arch'], entry['name']) or
                type(entry['size']) is not int or not 0 < entry['size'] <= LIMIT or
                not isinstance(entry['sha256'], str) or not re.fullmatch('[a-f0-9]{64}', entry['sha256'])):
            raise ValueError('Unexpected artifact')
    if expected:
        raise ValueError('Incomplete catalog')
    return doc


def check_pe(data):
    offset = int.from_bytes(data[60:64], 'little')
    if not data.startswith(b'MZ') or offset < 64 or data[offset:offset + 6] != b'PE\0\0\x64\x86':
        raise ValueError('Wrong PE header or machine')


def check_elf(data):
    if not data.startswith(b'\x7fELF\x02\x01\x01') or data[18:20] != b'\x3e\0':
        raise ValueError('Wrong ELF header or machine')


def portable_files(data):
    contents = {}
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        entries = archive.infolist()
        if ([m.orig_filename for m in entries] != [*candidate.FILES, candidate.MARKER]
                or sum(m.file_size for m in entries) > LIMIT):
            raise ValueError('Unexpected ZIP members')
        for member in entries:
            if (stat.S_IFMT(member.external_attr >> 16) not in (0, stat.S_IFREG)
                    or member.external_attr & (stat.FILE_ATTRIBUTE_DIRECTORY | stat.FILE_ATTRIBUTE_REPARSE_POINT)
                    or member.compress_type not in (zipfile.ZIP_DEFLATED, zipfile.ZIP_STORED)
                    or member.flag_bits & 1):
                raise ValueError('Unsafe ZIP entry')
            value = archive.read(member)
            if member.filename == candidate.MARKER:
                if value:
                    raise ValueError('Invalid portable marker')
                continue  # Keep the existing portable marker and preferences.
            if member.filename in candidate.EXE:
                check_pe(value)
            contents[member.filename] = value
    return contents


def native_files(data, base):
    decoder = lzma.LZMADecompressor(format=lzma.FORMAT_XZ, memlimit=LIMIT)
    unpacked = decoder.decompress(data, max_length=LIMIT + 1)
    if len(unpacked) > LIMIT or not decoder.eof or decoder.unused_data:
        raise ValueError('Invalid or oversized XZ stream')
    allowed = {f'{base}/{name}': name for name in NATIVE}
    contents = {}
    with tarfile.open(fileobj=io.BytesIO(unpacked), mode='r:') as archive:
        root = archive.next()
        if root is None or root.name != base or not root.isdir():
            raise ValueError('Unexpected tar directory')
        while (member := archive.next()) is not None:
            name = allowed.pop(member.name, None)
            if (not name or member.type not in (tarfile.REGTYPE, tarfile.AREGTYPE)
                    or member.sparse is not None or not 0 < member.size <= LIMIT
                    or member.mode != (0o755 if name in PROGRAMS else 0o644)):
                raise ValueError('Unsafe tar entry')
            with archive.extractfile(member) as src:
                contents[name] = src.read()
            if name in ('kirizen', 'kirizen-recorder'):
                check_elf(contents[name])
    if allowed:
        raise ValueError('Missing tar member')
    return contents


def payload(source, entry):
    """Return only known, flat filenames. Never pass archive paths to the filesystem."""
    data = read_file(source/entry['name'])
    if len(data) != entry['size'] or hashlib.sha256(data).hexdigest() != entry['sha256']:
        raise ValueError('Artifact length or digest mismatch')
    kind = entry['format']
    if kind == 'portable':
        return portable_files(data)
    if kind == 'native':
        return native_files(data, entry['name'].removesuffix('.tar.xz'))
    if kind == 'appimage':
        check_elf(data)
        if data[8:11] != b'AI\x02':
            raise ValueError('Expected type 2 AppImage')
        return {'Kirizen.AppImage': data}
    if kind == 'inno':
        check_pe(data)
        return {}  # Only an intent can be rehearsed for an opaque installer.
    raise ValueError('Unknown format')


def generate(source, destination):
    if destination.resolve().is_relative_to(source.resolve()):
        raise ValueError('Use a separate destination')
    now = int(time.time())
    raw = (json.dumps(catalog(source, VERSION, now), indent=2) + '\n').encode()
    with test_signer() as (public, sign):
        signature = sign(raw)
    doc = verify(raw, signature, public, now)
    for entry in doc['artifacts']:
        payload(source, entry)
    destination.mkdir(mode=0o700)
    for name, value in [('update.json', raw), ('update.json.sig', signature), ('test-public.pem', public)]:
        with (destination/name).open('xb') as stream:
            stream.write(value)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('destination', type=Path)
    args = parser.parse_args()
    generate(args.source, args.destination)
    print('TEST ONLY. Verified four local artifacts with a disposable key. No installation or release authority.')
