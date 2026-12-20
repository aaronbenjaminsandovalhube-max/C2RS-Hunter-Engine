"""CI validates a release with the Rust it is built with, on `main` and pull requests."""
from pathlib import Path
import re
import unittest

WORKFLOWS = Path(__file__).resolve().parent.parent / '.github' / 'workflows'
# The workflows that validate or build what is released.
PINNED = ('ci.yml', 'windows.yml', 'release-bundles.yml')
# Jobs that deliberately use another Rust.
OTHERS = ('nightly', 'nightly-2026-12-18', '"1.95"')


def read(name):
    return (WORKFLOWS / name).read_text()


class ReleaseToolchainTests(unittest.TestCase):
    def test_one_exact_version(self):
        versions = {}
        for name in PINNED:
            found = re.findall(r'^\s*RELEASE_RUST:\s*"(\d+\.\d+\.\d+)"', read(name), re.M)
            self.assertEqual(len(found), 1, name)
            versions[name] = found[0]
        self.assertEqual(len(set(versions.values())), 1, versions)

    def test_every_toolchain_step_names_one(self):
        for name in PINNED:
            steps = read(name).split('\n      - ')
            used = [s for s in steps if 'uses: dtolnay/rust-toolchain@' in s]
            self.assertTrue(used, name)
            for step in used:
                chosen = re.findall(r'^\s*toolchain:\s*(.+)$', step, re.M)
                self.assertEqual(len(chosen), 1, f'{name}: {step}')
                self.assertIn(chosen[0], ('${{ env.RELEASE_RUST }}', *OTHERS), name)

    def test_no_command_asks_for_the_moving_stable(self):
        for name in PINNED:
            self.assertNotIn('+stable', read(name), name)

    def test_branches_other_than_main_run_through_a_pull_request(self):
        for name in ('ci.yml', 'windows.yml', 'audit.yml'):
            self.assertIn('on:\n  push:\n    branches: [main]\n  pull_request:\n', read(name), name)


if __name__ == '__main__':
    unittest.main()
