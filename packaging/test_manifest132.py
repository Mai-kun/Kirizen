"""Run with python -B packaging/test_manifest132.py. No production signing."""
import json
from pathlib import Path
import subprocess
import tarfile
from tempfile import TemporaryDirectory
import time
import unittest
from unittest.mock import patch

import candidate
import manifest132 as release
import rehearse_update as recipes
from test_update import make_release, snapshot


VERSION = '0.3.0'
ALL = list(recipes.targets(VERSION))
NOTES = 'Test only.\nПроверка обновления.'


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(TemporaryDirectory()))
        self.out = self.root / 'Проверка release'
        self.files = make_release(self.out, VERSION)

    def signer(self):
        public, sign = self.enterContext(recipes.test_signer())
        (self.root / 'public.pem').write_bytes(public)
        recipes.openssl(self.root, 'pkey', '-pubin', '-in', 'public.pem',
                        '-outform', 'DER', '-out', 'public.der')
        self.enterContext(patch.object(release, 'KEY', self.root / 'public.der'))
        return sign

    def test_home_setup_is_manual_only(self):
        for version in ('0.1.6', '0.1.7', '0.2.0', '0.2.1', '0.2.2', '0.2.3', '0.3.0'):
            expected = recipes.targets(version)
            public = release.targets(version)
            for kind in ('portable', 'native', 'appimage'):
                self.assertEqual(public[kind], expected[kind])
            if version in ('0.1.7', '0.2.0', '0.2.1', '0.2.2', '0.2.3'):
                self.assertEqual(public['inno'][2], f'kirizen-{version}-windows-x64-manual-setup.exe')
                self.assertNotEqual(public['inno'], expected['inno'])
            else:
                self.assertEqual(public['inno'], expected['inno'])

    def test_stable_requires_explicit_channel(self):
        release.create(self.out, VERSION, ALL, NOTES, 'stable')
        sign = self.signer()
        (self.out / release.SIG).write_bytes(sign((self.out / release.JSON).read_bytes()))
        release.verify(self.out, VERSION, ALL, 'stable')
        with self.assertRaises(ValueError):
            release.verify(self.out, VERSION, ALL)

    def test_signed_inventory(self):
        release.create(self.out, VERSION, ALL, NOTES)
        path = self.out / release.JSON
        raw = path.read_bytes()
        doc = json.loads(raw)
        self.assertEqual(doc['notes'], NOTES)
        self.assertEqual(doc['expires'] - doc['issued'], 180 * 86400)
        for kind, members in [('native', recipes.NATIVE),
                              ('portable', set(candidate.FILES) | {candidate.MARKER}),
                              ('inno', set()), ('appimage', set())]:
            self.assertEqual(set(doc['assets'][self.files[kind].name]['files']), members)
        with self.assertRaises((ValueError, FileExistsError)):
            release.create(self.out, VERSION, ALL, 'other')
        self.assertEqual(raw, path.read_bytes())
        sig = self.out / release.SIG
        sign = self.signer()
        sig.write_bytes(sign(raw))
        before = snapshot(self.out)
        release.verify(self.out, VERSION, ALL)
        self.assertEqual(before, snapshot(self.out))
        for artifact in self.files.values():
            with self.subTest(artifact=artifact.name):
                artifact.write_bytes(before[artifact.name] + b'x')
                self.rejected()
                artifact.unlink()
                self.rejected()
                artifact.write_bytes(before[artifact.name])
        extra = self.out / 'other'
        extra.write_bytes(b'unknown')
        self.rejected()
        extra.unlink()
        self.rejected(version='0.3.1')
        self.rejected(formats=['inno'])
        sig.write_bytes(bytes(64))
        self.rejected(subprocess.CalledProcessError)
        sig.write_bytes(before[release.SIG])
        path.write_bytes(raw + b'\n')
        self.rejected(subprocess.CalledProcessError)
        for changes in [{'schema': True}, {'channel': 'stable'}, {'assets': {}},
                        {'issued': 1}, {'issued': int(time.time()) + 3600},
                        {'expires': doc['expires'] + 1}, {'extra': 1}]:
            modified = json.dumps(doc | changes, sort_keys=True, ensure_ascii=False, indent=2)
            path.write_bytes((modified + '\n').encode())
            sig.write_bytes(sign(path.read_bytes()))
            self.rejected()

    def rejected(self, error=ValueError, *, version=VERSION, formats=ALL):
        before = snapshot(self.out)
        with self.assertRaises(error):
            release.verify(self.out, version, formats)
        self.assertEqual(before, snapshot(self.out))

    def test_independent_format_clearance(self):
        for kind, path in self.files.items():
            if kind != 'portable':
                path.unlink()
        for version, formats in [('../0.2.0', ['portable']), (VERSION, ['portable'] * 2),
                                 (VERSION, ['unknown']), (VERSION, [])]:
            with self.assertRaises(ValueError):
                release.create(self.out, version, formats, NOTES)
        release.create(self.out, VERSION, ['portable'], NOTES)
        sign = self.signer()
        (self.out / release.SIG).write_bytes(sign((self.out / release.JSON).read_bytes()))
        release.verify(self.out, VERSION, ['portable'])

    def test_public_011_and_original_010_catalogs(self):
        sign = self.signer()
        for version, approved in [('0.1.0', ['portable', 'stills']),
                                  ('0.1.1', ['portable', 'inno', 'stills', 'appimage'])]:
            with self.subTest(version=version):
                directory = self.root / version
                with patch.object(recipes, 'NATIVE', recipes.NATIVE - {'kirizen-recorder'}):
                    packages = make_release(directory, version)
                if version == '0.1.0':
                    for kind in ('inno', 'appimage'):
                        packages.pop(kind).unlink()
                release.create(directory, version, approved, NOTES)
                raw = (directory / release.JSON).read_bytes()
                doc = json.loads(raw)
                self.assertEqual((doc['schema'], doc['project'], doc['channel'], doc['version']),
                                 (1, 'Mai-kun/Kirizen', 'early-access', version))
                self.assertEqual(set(doc['assets']), {p.name for p in packages.values()})
                (directory / release.SIG).write_bytes(sign(raw))
                before = snapshot(directory)
                release.verify(directory, version, approved)
                self.assertEqual(before, snapshot(directory))
                if version == '0.1.1':
                    # A different package using the same private version number
                    # and name must still match the public catalog byte for byte.
                    packages['portable'].write_bytes(b'private fixture')
                    with self.assertRaisesRegex(ValueError, 'Signed artifact mismatch'):
                        release.verify(directory, version, approved)

    def test_reserved_version_refused_even_with_matching_filenames(self):
        directory = self.root / 'reserved'
        make_release(directory, '0.1.2')
        with self.assertRaisesRegex(ValueError, 'Expected public version'):
            release.create(directory, '0.1.2', ALL, NOTES)
        self.assertFalse((directory / release.JSON).exists())

    def test_explicit_stills_variant(self):
        approved = ['stills' if kind == 'native' else kind for kind in ALL]
        for invalid in [approved, ALL + ['stills'], ['stills'] + ALL]:
            with self.assertRaises(ValueError):
                release.create(self.out, VERSION, invalid, NOTES)
        expected = recipes.NATIVE - {'kirizen-recorder'}
        with patch.object(recipes, 'NATIVE', expected):
            self.files = make_release(self.root / 'stills', VERSION)
        self.out = self.root / 'stills'
        with self.assertRaises(ValueError):
            release.create(self.out, VERSION, ALL, NOTES)
        release.create(self.out, VERSION, approved, NOTES)
        raw = (self.out / release.JSON).read_bytes()
        self.assertEqual(set(json.loads(raw)['assets'][self.files['native'].name]['files']), expected)
        (self.out / release.SIG).write_bytes(self.signer()(raw))
        release.verify(self.out, VERSION, approved)
        self.rejected(formats=ALL)
        self.rejected(formats=approved + ['native'])

    def migration_pair(self, *, payload_version=VERSION, tar_type=tarfile.REGTYPE):
        # Generate the old client's six-file contract and a full archive
        # independently. Both use the same release version in their paths.
        self.out = self.root / 'migration'
        with patch.object(recipes, 'NATIVE', recipes.NATIVE - {'kirizen-recorder'}):
            packages = make_release(self.out, VERSION)
        bridge = packages['native']
        self.assertEqual(bridge.name, f'kirizen-{VERSION}-experimental-linux-x86_64.tar.xz')
        targets = recipes.targets(VERSION)
        targets['native'] = release.targets(VERSION)['full']
        with patch.object(recipes, 'targets', return_value=targets):
            full = make_release(self.root / 'full', payload_version, tar_type=tar_type)['native']
        self.assertEqual(full.name, f'kirizen-{VERSION}-experimental-linux-x86_64-full.tar.xz')
        full = full.rename(self.out / full.name)
        return bridge, full, ['portable', 'inno', 'stills', 'full', 'appimage']

    def test_signed_migration_pair(self):
        bridge, full, approved = self.migration_pair()
        for invalid in [ALL + ['full'], ALL + ['stills', 'full'], approved + ['full']]:
            with self.assertRaises(ValueError):
                release.create(self.out, VERSION, invalid, NOTES)
        release.create(self.out, VERSION, approved, NOTES)
        raw = (self.out / release.JSON).read_bytes()
        assets = json.loads(raw)['assets']
        self.assertEqual(len(assets), 5)
        legacy = assets[bridge.name]['files']
        complete = assets[full.name]['files']
        self.assertEqual(set(legacy), recipes.NATIVE - {'kirizen-recorder'})
        self.assertEqual(set(complete), recipes.NATIVE)
        self.assertEqual(legacy, {name: complete[name] for name in legacy})
        (self.out / release.SIG).write_bytes(self.signer()(raw))
        release.verify(self.out, VERSION, approved)
        self.rejected(formats=[kind for kind in approved if kind != 'stills'])
        self.rejected(formats=[kind for kind in approved if kind != 'full'])
        full.write_bytes(bridge.read_bytes())
        self.rejected(formats=approved)

    def test_migration_pair_rejects_mismatched_shared_payload(self):
        _, _, approved = self.migration_pair(payload_version='0.2.1')
        with self.assertRaisesRegex(ValueError, 'differ on shared files'):
            release.create(self.out, VERSION, approved, NOTES)
        self.assertFalse((self.out / release.JSON).exists())

    def test_migration_pair_rejects_link_in_full_archive(self):
        _, _, approved = self.migration_pair(tar_type=tarfile.SYMTYPE)
        with self.assertRaises(ValueError):
            release.create(self.out, VERSION, approved, NOTES)
        self.assertFalse((self.out / release.JSON).exists())

    def test_reject_unsafe_members_before_signing(self):
        for i, options in enumerate([{'zip_link': True}, {'escape': True},
                                     {'tar_type': tarfile.SYMTYPE}, {'tar_type': tarfile.LNKTYPE}]):
            folder = self.root / str(i)
            paths = make_release(folder, VERSION, **options)
            with self.assertRaises(ValueError):
                release.create(folder, VERSION, ALL, NOTES)
            self.assertFalse((folder / release.JSON).exists())
            if 'escape' in options:
                root = paths['native'].name.removesuffix('.tar.xz')
                with self.assertRaises(ValueError):
                    release.native(paths['native'].read_bytes(), root)


if __name__ == '__main__':
    unittest.main()
