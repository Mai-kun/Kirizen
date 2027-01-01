"""Prepare or independently verify the signed update catalog.

Use an exclusive local staging directory containing ONLY the approved packages.
Example for the 0.2.3 release
(Python 3.11+, OpenSSL 3):

  python -B packaging/manifest132.py create DIR --version 0.2.3 --channel stable --approve portable inno full appimage --notes-file NOTES
  # Sign the exact bytes of DIR/update.json externally. Put the raw detached
  # Ed25519 signature in DIR/update.json.sig. Never place a signing key here.
  python -B packaging/manifest132.py verify DIR --version 0.2.3 --channel stable --approve portable inno full appimage

Verify v0.1.6 with --version 0.1.6 --approve portable inno full appimage.
Verify v0.1.1 with --version 0.1.1 --approve portable inno stills appimage.
For v0.1.0 use --version 0.1.0 --approve portable stills.
Never regenerate a published release.

"stills" is the six-file archive recognized by v0.1.1. "full" adds a separate
recorder under the -full archive stem. Reserve "native" for old fixtures that
put seven files under the original stem.

The verifier pins the project's DER public key from a trusted checkout. Keep
SHA256SUMS.txt and release-metadata.zip outside DIR. Recheck the downloaded set
before announcing it.
"""
import argparse
import hashlib
import io
import json
import lzma
from pathlib import Path
import stat
import subprocess
import tarfile
from tempfile import TemporaryDirectory
import time
import zipfile

import candidate
import rehearse_update as recipes


KEY = candidate.ROOT / 'src/release-1.der'
JSON = 'update.json'
SIG = JSON + '.sig'
LIFETIME = 180 * 86400
MAX_FILE = 32 << 20
MAX_JSON = 64 << 10


def read(path, limit):
    candidate.check_path(path)
    with path.open('rb') as src:
        value = src.read(limit + 1)
    if not 0 < len(value) <= limit:
        raise ValueError(f'Invalid length of {path.name}')
    return value


def sha(data):
    return hashlib.sha256(data).hexdigest()


def portable(data):
    # Match the updater's contiguous, single-volume ZIP subset. Validate both
    # local and central records, including the empty portable marker.
    remaining = set(candidate.FILES) | {candidate.MARKER}
    end = data[-22:]
    if (len(end) != 22 or end[:8] != b'PK\x05\x06' + bytes(4)
            or end[8:12] != len(remaining).to_bytes(2, 'little') * 2 or end[20:] != bytes(2)):
        raise ValueError('Invalid ZIP footer')
    table = int.from_bytes(end[16:20], 'little')
    if table + int.from_bytes(end[12:16], 'little') != len(data) - 22:
        raise ValueError('Unexpected ZIP table bounds')
    result = {}
    offset = total = 0
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        for item in archive.infolist():
            name = item.orig_filename
            total += item.file_size
            if (name not in remaining or total > recipes.LIMIT or item.file_size > MAX_FILE
                    or (item.file_size == 0) != (name == candidate.MARKER)
                    or item.header_offset != offset or item.extract_version > 20
                    or item.flag_bits or item.extra or item.comment or item.volume
                    or item.compress_type not in (zipfile.ZIP_DEFLATED, zipfile.ZIP_STORED)
                    or stat.S_IFMT(item.external_attr >> 16) not in (0, stat.S_IFREG)
                    or item.external_attr & 0x410
                    or data[offset + 4:offset + 30] != data[table + 6:table + 32]):
                raise ValueError('Unsafe ZIP entry')
            remaining.remove(name)
            offset += 30 + len(name) + item.compress_size
            table += 46 + len(name)
            payload = archive.read(item)
            if len(payload) != item.file_size:
                raise ValueError('Truncated ZIP payload')
            if name in candidate.EXE:
                recipes.check_pe(payload)
            result[name] = sha(payload)
        if remaining or offset != archive.start_dir or table != len(data) - 22:
            raise ValueError('Unexpected ZIP members')
    return result


def native(data, root, *, stills=False):
    # Parse one physical header per entry, never apply extended paths or links.
    decoder = lzma.LZMADecompressor(format=lzma.FORMAT_XZ, memlimit=recipes.LIMIT)
    raw = decoder.decompress(data, max_length=recipes.LIMIT + 1)
    if not decoder.eof or decoder.unused_data or len(raw) > recipes.LIMIT or len(raw) % 512:
        raise ValueError('Unexpected XZ stream')
    members = recipes.NATIVE - {'kirizen-recorder'} if stills else recipes.NATIVE
    allowed = {f'{root}/{name}': name for name in members}
    result = {}
    pos = 0
    for i in range(len(allowed) + 1):
        block = raw[pos:pos + 512]
        if not any(block):
            raise ValueError('Missing tar member')
        member = tarfile.TarInfo.frombuf(block, 'ascii', 'strict')
        pos += 512
        path = (root + '/') if i == 0 else member.name
        if (block[:100] != path.encode('ascii').ljust(100, b'\0')
                or any(block[157:257]) or any(block[345:])
                or block[257:265] not in (tarfile.GNU_MAGIC, tarfile.POSIX_MAGIC)
                or member.mode & ~0o777):
            raise ValueError('Unsafe tar header')
        if i == 0:
            if not member.isdir() or member.size:
                raise ValueError('Expected package directory')
            continue
        name = allowed.pop(member.name, None)
        if (not name or member.type != tarfile.REGTYPE or not 0 < member.size <= MAX_FILE
                or member.mode != (0o755 if name in recipes.PROGRAMS else 0o644)):
            raise ValueError('Unsafe tar entry')
        end = pos + member.size
        payload = raw[pos:end]
        pos = end + (-member.size % 512)
        if pos > len(raw) or any(raw[end:pos]):
            raise ValueError('Invalid tar payload')
        if name in ('kirizen', 'kirizen-recorder'):
            recipes.check_elf(payload)
        result[name] = sha(payload)
    if allowed or len(raw) - pos < 1024 or any(raw[pos:]):
        raise ValueError('Unexpected tar members')
    return result


def targets(version):
    available = recipes.targets(version)
    available['stills'] = available['native']
    platform, arch, name = available['native']
    available['full'] = (platform, arch, name.removesuffix('.tar.xz') + '-full.tar.xz')
    # Keep manual migrations out of the legacy automatic Setup discovery path.
    if version in ('0.1.7', '0.2.0', '0.2.1', '0.2.2', '0.2.3'):
        platform, arch, name = available['inno']
        available['inno'] = (platform, arch, name.removesuffix('-setup.exe') + '-manual-setup.exe')
    return available


def inventory(directory, version, approved, signed=None):
    recipes.version_tuple(version)
    available = targets(version)
    if 'native' in approved and ('stills' in approved or 'full' in approved):
        raise ValueError('Cannot combine the legacy native fixture with Linux release archives')
    # Public 0.1.1 is identified by the signed early-access catalog. A
    # historical private package name or version cannot authenticate it.
    if (version == '0.1.2' or not approved or len(set(approved)) != len(approved)
            or not set(approved).issubset(available)):
        raise ValueError('Expected public version and explicit unique approved formats')
    packages = {available[kind][2]: kind for kind in approved}
    if signed is not None and signed.keys() != packages.keys():
        raise ValueError('Signed set differs from approved set')
    candidate.check_directory(directory, [*packages, JSON, SIG] if signed is not None else packages)
    assets = {}
    for name, kind in packages.items():
        data = read(directory / name, MAX_FILE)
        digest = sha(data)
        if signed is not None:
            # Never decompress unauthenticated downloads during verification.
            entry = signed[name]
            if (not isinstance(entry, dict) or entry.get('size') != len(data)
                    or entry.get('sha256') != digest):
                raise ValueError('Signed artifact mismatch')
        files = {}
        if kind == 'portable':
            files = portable(data)
        elif kind in ('native', 'stills', 'full'):
            files = native(data, name.removesuffix('.tar.xz'), stills=kind == 'stills')
        elif kind == 'inno':
            recipes.check_pe(data)
        elif kind == 'appimage':
            recipes.check_elf(data)
            if data[8:11] != b'AI\x02':
                raise ValueError('Expected type 2 AppImage')
        else:
            raise ValueError('Unknown format')
        assets[name] = dict(size=len(data), sha256=digest, files=files)
    if 'stills' in approved and 'full' in approved:
        bridge = assets[available['stills'][2]]['files']
        full = assets[available['full'][2]]['files']
        if any(full[name] != digest for name, digest in bridge.items()):
            raise ValueError('Migration and full archives differ on shared files')
    return assets


def encode(version, issued, notes, assets, channel='early-access'):
    if channel not in ('early-access', 'stable') or (channel == 'stable' and '-' in version):
        raise ValueError('Invalid release channel')
    if (type(issued) is not int or not isinstance(notes, str) or not notes.strip()
            or any(ord(c) < 32 and c not in '\n\r\t' for c in notes)):
        raise ValueError('Invalid release details')
    record = dict(schema=1, project='Mai-kun/Kirizen', channel=channel,
                  version=version, issued=issued, expires=issued + LIFETIME,
                  assets=assets, notes=notes)
    raw = (json.dumps(record, sort_keys=True, ensure_ascii=False, indent=2) + '\n').encode()
    if len(raw) > MAX_JSON:
        raise ValueError('Metadata too large')
    return raw


def create(directory, version, approved, notes, channel='early-access'):
    assets = inventory(directory, version, approved)
    raw = encode(version, int(time.time()), notes, assets, channel)
    with (directory / JSON).open('xb') as output:
        output.write(raw)


def verify(directory, version, approved, channel='early-access'):
    candidate.check_path(directory, directory=True)
    raw = read(directory / JSON, MAX_JSON)
    signature = read(directory / SIG, 64)
    if len(signature) != 64:
        raise ValueError('Invalid signature length')
    # Authenticate the same bytes we parse, independently of the Rust client.
    with TemporaryDirectory(prefix='kirizen-verify-') as tmp:
        work = Path(tmp)
        (work / JSON).write_bytes(raw)
        (work / SIG).write_bytes(signature)
        recipes.openssl(work, 'pkeyutl', '-verify', '-rawin', '-pubin', '-keyform', 'DER',
                        '-inkey', KEY, '-in', JSON, '-sigfile', SIG)
    record = json.loads(raw.decode(), object_pairs_hook=candidate.unique_keys)
    if not isinstance(record, dict) or not isinstance(record.get('assets'), dict):
        raise ValueError('Invalid signed record')
    issued = record.get('issued')
    if type(issued) is not int or not issued <= int(time.time()) < issued + LIFETIME:
        raise ValueError('Outside release validity period')
    assets = inventory(directory, version, approved, record['assets'])
    # Exact canonical comparison rejects extra fields and JSON type confusion.
    if raw != encode(version, issued, record.get('notes'), assets, channel):
        raise ValueError('Release identity, inventory or digest mismatch')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('action', choices=['create', 'verify'])
    parser.add_argument('directory', type=Path)
    parser.add_argument('--version', required=True)
    parser.add_argument('--approve', nargs='+', required=True, choices=list(targets(candidate.VERSION)))
    parser.add_argument('--channel', choices=['early-access', 'stable'], default='early-access')
    parser.add_argument('--notes-file', type=Path)
    args = parser.parse_args()
    if (args.action == 'create') != (args.notes_file is not None):
        parser.error('Supply --notes-file for creation only')
    try:
        if args.action == 'create':
            create(args.directory, args.version, args.approve, read(args.notes_file, MAX_JSON).decode('utf-8-sig'), args.channel)
            print('Created unsigned update.json. External signing and verification required.')
        else:
            verify(args.directory, args.version, args.approve, args.channel)
            print('Verified Ed25519 signature, release identity, approved set and payload hashes.')
    except (ValueError, OSError, subprocess.SubprocessError, zipfile.BadZipFile,
            tarfile.TarError, lzma.LZMAError) as error:
        parser.exit(1, f'Manifest {args.action} failed. {error}\n')
