"""The Steam Deck installer leaves SteamOS's read-only root as it found it."""
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parent.parent / 'steamdeck' / 'installscript.sh'
START = '# ---------- read-only root ----------'


def block():
    """The installer's read-only root functions, up to the next section."""
    text = SCRIPT.read_text()
    body = text[text.index(START):]
    return body[:body.index('\n# ----------', len(START))]


@unittest.skipUnless(os.name == 'posix' and shutil.which('bash'), 'needs bash')
class ReadOnlyRootTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.log = root / 'calls'
        for name, body in (('sudo', 'exec "$@"'),
                           ('steamos-readonly', f'echo "$1" >> "{self.log}"')):
            path = root / name
            path.write_text(f'#!/bin/sh\n{body}\n')
            path.chmod(0o755)
        self.env = {**os.environ, 'PATH': f'{root}{os.pathsep}{os.environ["PATH"]}'}

    def calls(self, script):
        source = f'set -Eeuo pipefail\ndie() {{ exit 1; }}\n{block()}\n{script}\n'
        subprocess.run(['bash', '-c', source], env=self.env, check=False, timeout=30)
        return self.log.read_text().split() if self.log.exists() else []

    def test_restored_once(self):
        self.assertEqual(self.calls('unlock_root\nlock_root'), ['disable', 'enable'])

    def test_restored_when_a_command_fails(self):
        self.assertEqual(self.calls('unlock_root\nfalse\nlock_root'), ['disable', 'enable'])

    def test_restored_when_the_script_dies(self):
        self.assertEqual(self.calls('unlock_root\ndie'), ['disable', 'enable'])

    def test_restored_when_interrupted(self):
        for signal in ('INT', 'TERM', 'HUP'):
            with self.subTest(signal):
                self.log.unlink(missing_ok=True)
                self.assertEqual(self.calls(f'unlock_root\nkill -{signal} $$\nsleep 1'),
                                 ['disable', 'enable'])

    def test_untouched_when_never_unlocked(self):
        self.assertEqual(self.calls('lock_root'), [])

    def test_the_installer_only_changes_it_through_these(self):
        rest = SCRIPT.read_text().replace(block(), '')
        commands = [line for line in rest.splitlines() if not line.lstrip().startswith('#')]
        for word in ('disable', 'enable'):
            self.assertFalse([line for line in commands if f'steamos-readonly {word}' in line])

    def test_builds_with_the_committed_lockfile(self):
        builds = [line for line in SCRIPT.read_text().splitlines()
                  if 'cargo build ' in line and not line.lstrip().startswith(('#', 'die', 'echo'))]
        self.assertTrue(builds)
        for line in builds:
            self.assertIn('--locked', line)


class PublishedChecksumTests(unittest.TestCase):
    def test_readme_checksum_matches_the_script(self):
        readme = (SCRIPT.parent / 'README.md').read_text()
        found = set(re.findall(r'\b([0-9a-f]{64})\s+installscript\.sh', readme))
        actual = hashlib.sha256(SCRIPT.read_bytes()).hexdigest()
        self.assertEqual(found, {actual},
                         'steamdeck/README.md checksum is stale: update it to ' + actual)

    def test_readme_does_not_pipe_to_a_shell(self):
        self.assertNotRegex((SCRIPT.parent / 'README.md').read_text(), r'\|\s*(ba)?sh\b')


if __name__ == '__main__':
    unittest.main()
