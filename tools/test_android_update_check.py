"""The Android update check script refuses a bad pair of APKs before it touches a phone.

The SDK's aapt2 and apksigner are stand-ins here that read a line from each fake APK
("package versionCode certificate"); only the --dry-run path runs, so adb is never called.
"""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parent / 'android_update_check.sh'

AAPT2 = """#!/usr/bin/env bash
read -r pkg code _ < "$3"
echo "package: name='$pkg' versionCode='$code' versionName='x' platformBuildVersionName='16'"
"""
APKSIGNER = """#!/usr/bin/env bash
read -r _ _ cert < "$3"
echo "Signer #1 certificate SHA-256 digest: $cert"
"""


@unittest.skipUnless(os.name == 'posix' and shutil.which('bash'), 'needs bash')
class AndroidUpdateCheck(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        bt = self.root / 'sdk' / 'build-tools' / '99.0.0'
        bt.mkdir(parents=True)
        for name, body in (('aapt2', AAPT2), ('apksigner', APKSIGNER)):
            (bt / name).write_text(body)
            (bt / name).chmod(0o755)

    def apk(self, name, line):
        p = self.root / name
        p.write_text(line + '\n')
        return str(p)

    def run_script(self, *args, sdk=True):
        env = dict(os.environ, ANDROID_HOME=str(self.root / ('sdk' if sdk else 'none')),
                   PATH='/usr/bin:/bin')
        return subprocess.run(['bash', str(SCRIPT), *args], env=env, capture_output=True, text=True)

    def test_help_and_wrong_use(self):
        out = self.run_script('--help')
        self.assertEqual(out.returncode, 0)
        self.assertIn('PREVIOUS.apk NEW.apk', out.stdout)
        self.assertEqual(self.run_script('one.apk').returncode, 2)
        self.assertEqual(self.run_script('--dry-run', 'no.apk', 'such.apk').returncode, 2)

    def test_a_good_pair_passes_the_dry_run_without_a_phone(self):
        old = self.apk('old.apk', 'io.github.c2rs 10000 aa11')
        new = self.apk('new.apk', 'io.github.c2rs 10100 aa11')
        out = self.run_script('--dry-run', old, new)
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertIn('10000 -> 10100', out.stdout)
        self.assertIn('same certificate', out.stdout)
        self.assertIn('dry run', out.stdout)
        self.assertNotIn('uninstall ', out.stdout.replace('no uninstall', ''))

    def test_each_mismatch_is_refused_before_the_phone(self):
        old = self.apk('old.apk', 'io.github.c2rs 10000 aa11')
        cases = {
            'not higher': 'io.github.c2rs 10000 aa11',
            'package names': 'com.example.other 10100 aa11',
            'different keys': 'io.github.c2rs 10100 bb22',
        }
        for why, line in cases.items():
            new = self.apk('new.apk', line)
            out = self.run_script('--dry-run', old, new)
            self.assertEqual(out.returncode, 1, why)
            self.assertIn(why, out.stderr)
            self.assertNotIn('dry run', out.stdout)

    @unittest.skipIf(any(shutil.which(t, path='/usr/bin:/bin') for t in ('aapt2', 'apksigner')),
                     'the SDK tools are on the system path')
    def test_without_the_sdk_the_checks_are_named_as_skipped(self):
        old = self.apk('old.apk', 'x')
        new = self.apk('new.apk', 'y')
        out = self.run_script('--dry-run', old, new, sdk=False)
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertIn('no aapt2', out.stdout)
        self.assertIn('no apksigner', out.stdout)


if __name__ == '__main__':
    unittest.main()
