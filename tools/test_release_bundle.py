import importlib.util
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest
import zipfile

spec = importlib.util.spec_from_file_location('release_bundle', Path(__file__).with_name('release_bundle.py'))
bundle = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bundle)

NOTES = 'docs/releases/v1.2.3.md'


class BundleTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        subprocess.run(['git', 'init', '-q', str(self.root)], check=True)
        for name in (*bundle.DOCS, NOTES, 'recipes/bases/c2-vanilla.toml', 'recipes/example.toml'):
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('synthetic fixture')
        (self.root / 'pc-ver').mkdir()
        (self.root / 'pc-ver/Cargo.toml').write_text(
            '[workspace]\nmembers = ["crates/*"]\n\n[workspace.package]\nedition = "2021"\n'
            'version = "1.2.3"\n\n[workspace.dependencies]\nother = { version = "9.9.9" }\n')
        subprocess.run(['git', '-C', str(self.root), 'add', '.'], check=True)
        subprocess.run(['git', '-C', str(self.root), '-c', 'user.name=Test', '-c',
                        'user.email=test@example.invalid', 'commit', '-qm', 'fixture'], check=True)
        for name in ('source/HUNTDAT/private.CAR', 'recipes/instances/private.toml', 'recipes/private.CAR'):
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('must not distribute')
        self.pc = self.root / 'bin'
        self.pc.mkdir()
        for name in (*bundle.TOOLS, 'c2-cook'):
            for suffix in ('', '.exe'):
                (self.pc / (name + suffix)).write_bytes(b'synthetic binary')

    def pack(self, platform):
        return bundle.package(self.root, self.pc, self.pc, platform, self.root / 'out',
                              b'synthetic notices')

    def test_archives_exclude_private_content_and_preserve_executables(self):
        for platform in ('linux', 'windows'):
            archive = self.pack(platform)
            if platform == 'windows':
                with zipfile.ZipFile(archive) as packed:
                    names = packed.namelist()
                    manifest = json.loads(packed.read('manifest.json'))
            else:
                with tarfile.open(archive) as packed:
                    names = packed.getnames()
                    manifest = json.load(packed.extractfile('manifest.json'))
                    self.assertEqual(packed.getmember('c2-launcher').mode, 0o755)
            self.assertEqual(set(manifest['sha256']), set(names) - {'manifest.json'})
            self.assertFalse(any('private' in name or 'source/' in name for name in names))
            self.assertIn('recipes/bases/c2-vanilla.toml', names)
            for name in ('README.md', 'LICENSE', 'docs/PLAYING.md', NOTES,
                         'THIRD-PARTY-NOTICES.txt'):
                self.assertIn(name, names)

    def test_missing_release_notes_fail(self):
        (self.root / NOTES).unlink()
        with self.assertRaisesRegex(ValueError, 'v1.2.3'):
            self.pack('linux')

    def test_missing_required_tool_fails(self):
        (self.pc / 'c2-cook').unlink()
        with self.assertRaisesRegex(ValueError, 'c2-cook'):
            self.pack('linux')

    def test_symlinked_input_fails(self):
        path = self.pc / 'c2-pc'
        path.unlink()
        try:
            path.symlink_to(self.pc / 'c2-cook')
        except OSError:
            self.skipTest('symlinks unavailable')
        with self.assertRaisesRegex(ValueError, 'symlinked'):
            bundle.collect(self.root, self.pc, self.pc, 'linux')


if __name__ == '__main__':
    unittest.main()
