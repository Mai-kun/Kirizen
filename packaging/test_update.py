"""Offline protocol and file replacement rehearsal. All installations are synthetic."""
import hashlib
import io
import json
import lzma
import os
from pathlib import Path
import shutil
import stat
import tarfile
from tempfile import TemporaryDirectory
import unittest
import zipfile

import candidate
import rehearse_update as update


NOW = 1800000000
NEW = '0.3.0'
USER_DATA = {
    'settings.ini': b'language=ru', 'recorder.ini': b'mic=off',
    'Kirizen-History-v1/entry.png': b'synthetic history', 'unrelated.txt': b'keep',
}


def synthetic_files(kind, version):
    tag = version.encode()
    pe = b'MZ' + bytes(58) + (64).to_bytes(4, 'little') + b'PE\0\0\x64\x86' + tag
    elf = b'\x7fELF\x02\x01\x01\0' + bytes(10) + b'\x3e\0' + tag
    if kind == 'appimage':
        return {'Kirizen.AppImage': elf[:8] + b'AI\x02' + elf[11:]}
    if kind == 'native':
        return {name: elf if name in ('kirizen', 'kirizen-recorder') else name.encode() + tag
                for name in sorted(update.NATIVE)}
    return {name: pe if name in candidate.EXE else name.encode() + tag for name in candidate.FILES}


def make_release(folder, version, *, zip_link=False, tar_type=tarfile.REGTYPE, escape=False):
    folder.mkdir()
    names = {kind: folder/name for kind, (_, _, name) in update.targets(version).items()}
    with zipfile.ZipFile(names['portable'], 'x') as out:
        for name, value in synthetic_files('portable', version).items():
            member = zipfile.ZipInfo(name)
            if zip_link and name == 'kirizen.exe':
                member.external_attr = (stat.S_IFLNK | 0o777) << 16
            out.writestr(member, value)
        out.writestr(candidate.MARKER, b'')
        if escape:
            out.writestr('../outside', b'bad')
    with tarfile.open(names['native'], mode='x:xz', preset=0) as out:
        base = names['native'].name.removesuffix('.tar.xz')
        root = tarfile.TarInfo(base)
        root.type = tarfile.DIRTYPE
        out.addfile(root)
        for name, value in synthetic_files('native', version).items():
            member = tarfile.TarInfo(f'{base}/{name}')
            member.mode = 0o755 if name in update.PROGRAMS else 0o644
            if name == 'kirizen' and tar_type != tarfile.REGTYPE:
                member.type = tar_type
                member.linkname = '../outside'
                out.addfile(member)
            else:
                if escape and name == 'kirizen':
                    member.name = f'{base}/../../outside'
                member.size = len(value)
                out.addfile(member, io.BytesIO(value))
    names['appimage'].write_bytes(synthetic_files('appimage', version)['Kirizen.AppImage'])
    names['inno'].write_bytes(synthetic_files('inno', version)['kirizen.exe'] + b'opaque setup')
    return names


def snapshot(folder):
    return {p.relative_to(folder).as_posix(): p.read_bytes() for p in folder.rglob('*') if p.is_file()}


class Installation:
    """Only constructed in temporary storage. A caught interruption exercises rollback.

    Assumes exclusive ownership of the fixture. No crash recovery or real process detection.
    """
    def __init__(self, kind, key, enter, scope):
        private = enter(TemporaryDirectory(prefix='kirizen-upgrade-'))
        self.live = Path(private)/'current'
        self.scope = scope
        self.kind = kind
        self.key = key
        self.version = update.VERSION
        self.original = synthetic_files(kind, self.version)
        self.user = USER_DATA.copy()
        if kind == 'portable':
            self.user[candidate.MARKER] = b''
        for name, data in {**self.original, **self.user}.items():
            path = self.live/name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)

    def attempt(self, source, raw, signature, *, policy='manual', automatic=False,
                confirmed=None, opted_in=False, scope='user', busy=False, hook=None):
        if policy == 'manual' and automatic:
            return 'disabled'
        if policy not in ('manual', 'notify', 'unattended') or (policy == 'unattended' and not opted_in):
            return 'consent required'
        doc = update.verify(raw, signature, self.key, NOW, self.version)
        version = doc['version']
        if policy != 'unattended' and confirmed != version:
            return 'available'
        if busy:
            return 'busy'
        if scope != self.scope or scope not in ('user', 'machine') or (scope == 'machine' and self.kind != 'inno'):
            return 'unsupported'
        entry = next(item for item in doc['artifacts'] if item['format'] == self.kind)
        files = update.payload(source, entry)
        if self.kind == 'inno':
            if scope == 'machine' and policy == 'unattended':
                return 'elevation required'
            return f'Inno {scope} intent'
        if files.keys() != self.original.keys():
            raise ValueError('Unexpected managed files')
        with TemporaryDirectory(dir=self.live.parent) as temp:
            stage = Path(temp)
            for name, value in files.items():
                (stage/name).write_bytes(value)
                if name in update.PROGRAMS or name == 'Kirizen.AppImage':
                    (stage/name).chmod(0o755)
            if hook:
                hook('staged', stage)
            for name, value in files.items():
                if (update.read_file(stage/name) != value or
                        update.read_file(self.live/name) != self.original[name]):
                    raise ValueError('Staged or installed bytes changed')
            backup = stage/'backup'
            backup.mkdir()
            replaced = []
            try:
                for name in files:
                    shutil.copy2(self.live/name, backup/name)
                    (stage/name).replace(self.live/name)
                    replaced.append(name)
                    if hook:
                        hook('replaced', stage)
                if any(update.read_file(self.live/name) != value for name, value in files.items()):
                    raise ValueError('Invalid installed bytes')
            except Exception:
                for name in reversed(replaced):
                    (backup/name).replace(self.live/name)
                raise
        self.version, self.original = version, files
        return 'updated'


class Rehearsal(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = Path(cls.enterClassContext(TemporaryDirectory()))
        cls.source = cls.root/'new'
        make_release(cls.source, NEW)
        cls.key, sign = cls.enterClassContext(update.test_signer())
        cls.sign = staticmethod(sign)
        cls.raw = json.dumps(update.catalog(cls.source, NEW, NOW)).encode()
        cls.signature = sign(cls.raw)

    def install(self, kind, scope='user'):
        return Installation(kind, self.key, self.enterContext, scope)

    def test_catalog_exports_only_public_test_material(self):
        folder, dest = self.root/'baseline', self.root/'metadata'
        make_release(folder, '0.1.0')
        before = snapshot(folder)
        update.generate(folder, dest)
        exported = snapshot(dest)
        self.assertEqual(exported.keys(), {'update.json', 'update.json.sig', 'test-public.pem'})
        pin = exported['test-public.pem']
        self.assertTrue(pin.startswith(b'-----BEGIN PUBLIC KEY-----'))
        doc = json.loads(exported['update.json'])
        self.assertEqual(doc['version'], '0.1.0')
        self.assertEqual(doc['publisher'], 'TEST ONLY')
        update.verify(exported['update.json'], exported['update.json.sig'], pin, doc['issued'])
        self.assertEqual({e['name']: e['sha256'] for e in doc['artifacts']},
                         {k: hashlib.sha256(v).hexdigest() for k, v in before.items()})
        with self.assertRaises(FileExistsError):
            update.generate(folder, dest)
        self.assertEqual(snapshot(folder), before)
        self.assertEqual(snapshot(dest), exported)
        (folder/'unexpected').touch()
        with self.assertRaises(ValueError):
            update.generate(folder, self.root/'bad')
        self.assertFalse((self.root/'bad').exists())

    def test_upgrade_all_policies_preserves_profile(self):
        for kind in ('portable', 'native', 'appimage'):
            for policy in ('manual', 'notify', 'unattended'):
                with self.subTest(kind=kind, policy=policy):
                    app = self.install(kind)
                    result = app.attempt(self.source, self.raw, self.signature, policy=policy,
                                         automatic=policy == 'unattended', opted_in=policy == 'unattended',
                                         confirmed=None if policy == 'unattended' else NEW)
                    self.assertEqual(result, 'updated')
                    self.assertEqual(app.version, NEW)
                    self.assertEqual(snapshot(app.live), {**synthetic_files(kind, NEW), **app.user})
                    if os.name == 'posix':
                        for name in (update.PROGRAMS | {'Kirizen.AppImage'}) & app.original.keys():
                            self.assertEqual(stat.S_IMODE((app.live/name).stat().st_mode), 0o755)
                    with self.assertRaisesRegex(ValueError, 'Replay'):
                        app.attempt(self.source, self.raw, self.signature, confirmed=NEW)

    def test_no_consent_or_busy_preserves_current(self):
        app = self.install('portable')
        before = snapshot(app.live)
        self.assertEqual(app.attempt(None, b'', b'', automatic=True), 'disabled')
        for args, result in [
                (dict(policy='notify', automatic=True), 'available'),
                (dict(policy='manual'), 'available'),
                (dict(policy='notify', confirmed='0.1.9'), 'available'),
                (dict(policy='unattended', automatic=True), 'consent required'),
                (dict(policy='unattended', opted_in=True, busy=True), 'busy'),
                (dict(confirmed=NEW, scope='machine'), 'unsupported')]:
            self.assertEqual(app.attempt(None, self.raw, self.signature, **args), result)
            self.assertEqual(snapshot(app.live), before)

    def test_inno_intents_only(self):
        for scope in ('user', 'machine'):
            app = self.install('inno', scope)
            before = snapshot(app.live)
            other = 'machine' if scope == 'user' else 'user'
            self.assertEqual(app.attempt(None, self.raw, self.signature, scope=other, confirmed=NEW),
                             'unsupported')
            for policy in ('manual', 'notify', 'unattended'):
                intent = app.attempt(self.source, self.raw, self.signature, policy=policy,
                                     opted_in=policy == 'unattended', scope=scope,
                                     confirmed=None if policy == 'unattended' else NEW)
                blocked = scope == 'machine' and policy == 'unattended'
                self.assertEqual(intent, 'elevation required' if blocked else f'Inno {scope} intent')
                self.assertEqual(snapshot(app.live), before)

    def test_interruption_and_staged_substitution(self):
        for kind in ('portable', 'native', 'appimage'):
            app = self.install(kind)
            before = snapshot(app.live)

            def fault(event, stage):
                if event == 'staged' and tamper:
                    next(stage.iterdir()).write_bytes(b'substituted')
                elif event == 'replaced':
                    raise InterruptedError('Injected after first replacement')

            for tamper in (True, False):
                with self.subTest(kind=kind, tamper=tamper):
                    with self.assertRaises(ValueError if tamper else InterruptedError):
                        app.attempt(self.source, self.raw, self.signature, confirmed=NEW, hook=fault)
                    self.assertEqual(snapshot(app.live), before)
                    self.assertEqual(app.version, '0.1.0')
                    self.assertEqual(list(app.live.parent.iterdir()), [app.live])

    def test_signature_key_time_and_downgrade(self):
        with update.test_signer() as (_, wrong_sign):
            for raw, sig in [(self.raw + b' ', self.signature), (self.raw, b''),
                             (self.raw, wrong_sign(self.raw))]:
                with self.assertRaisesRegex(ValueError, '[Ss]ignature'):
                    update.verify(raw, sig, self.key, NOW)
        for now in (NOW - 1, NOW + update.TTL):
            with self.assertRaisesRegex(ValueError, 'validity'):
                update.verify(self.raw, self.signature, self.key, now)
        with self.assertRaisesRegex(ValueError, 'downgrade'):
            update.verify(self.raw, self.signature, self.key, NOW, '0.10.0')
        for private in ('0.1.1','0.1.2'):
            with self.assertRaisesRegex(ValueError, 'Private'):
                update.verify(self.raw, self.signature, self.key, NOW, private)
        self.assertGreater(update.version_tuple('0.10.0'), update.version_tuple('0.9.9'))

    def test_signed_metadata_still_requires_exact_identity(self):
        for key, value in [('arch', 'arm64'), ('format', 'msi'), ('name', '../outside'),
                           ('platform', 'linux'), ('size', True), ('sha256', 'x' * 64),
                           ('publisher', 'production'), ('version', '0.3.0-beta'), ('schema', 1)]:
            with self.subTest(key=key):
                doc = json.loads(self.raw)
                (doc if key in doc else doc['artifacts'][0])[key] = value
                raw = json.dumps(doc).encode()
                with self.assertRaises(ValueError):
                    update.verify(raw, self.sign(raw), self.key, NOW)
        raw = b'{"version":"0.3.0",' + self.raw[1:]
        with self.assertRaisesRegex(ValueError, 'Duplicate'):
            update.verify(raw, self.sign(raw), self.key, NOW)

    def test_corrupt_missing_and_wrong_format(self):
        folder = self.root/'corrupt'
        names = make_release(folder, NEW)
        for kind, path in names.items():
            app = self.install(kind)
            before = snapshot(app.live)
            original = path.read_bytes()
            path.unlink()
            with self.assertRaises(FileNotFoundError):
                app.attempt(folder, self.raw, self.signature, confirmed=NEW)
            for replacement in (original[:-1], bytes(len(original))):
                path.write_bytes(replacement)
                with self.assertRaisesRegex(ValueError, 'digest'):
                    app.attempt(folder, self.raw, self.signature, confirmed=NEW)
            raw = json.dumps(update.catalog(folder, NEW, NOW)).encode()
            with self.assertRaises((ValueError, zipfile.BadZipFile, lzma.LZMAError)):
                app.attempt(folder, raw, self.sign(raw), confirmed=NEW)
            path.write_bytes(original)
            self.assertEqual(snapshot(app.live), before)

    def test_signed_wrong_machine_or_appimage_type(self):
        folder = self.root/'wrong-machine'
        names = make_release(folder, NEW)
        for kind, offset, changed in [('inno', 68, b'\x4c\x01'), ('appimage', 18, b'\xb7\x00'),
                                      ('appimage', 10, b'\x01')]:
            path = names[kind]
            original = path.read_bytes()
            path.write_bytes(original[:offset] + changed + original[offset + len(changed):])
            raw = json.dumps(update.catalog(folder, NEW, NOW)).encode()
            with self.assertRaisesRegex(ValueError, 'machine|AppImage'):
                self.install(kind).attempt(folder, raw, self.sign(raw), confirmed=NEW)
            path.write_bytes(original)

    def test_reject_signed_archives_with_links_or_traversal(self):
        for index, options in enumerate([dict(zip_link=True, tar_type=tarfile.SYMTYPE),
                                         dict(escape=True), dict(zip_link=True, tar_type=tarfile.LNKTYPE)]):
            folder = self.root/f'unsafe{index}'
            make_release(folder, NEW, **options)
            raw = json.dumps(update.catalog(folder, NEW, NOW)).encode()
            for kind in ('portable', 'native'):
                with self.subTest(kind=kind, options=options):
                    app = self.install(kind)
                    before = snapshot(app.live)
                    with self.assertRaisesRegex(ValueError, 'ZIP|tar'):
                        app.attempt(folder, raw, self.sign(raw), confirmed=NEW)
                    self.assertEqual(snapshot(app.live), before)


if __name__ == '__main__':
    unittest.main()
