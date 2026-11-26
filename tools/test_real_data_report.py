"""The real-data reporter over synthetic test runs: complete, absent and
partly available fixture sets, defects, and accounting."""
import contextlib
import importlib.util
import io
import os
from pathlib import Path
import subprocess
import unittest
from unittest import mock

spec = importlib.util.spec_from_file_location('real_data_report', Path(__file__).with_name('real_data_report.py'))
report = importlib.util.module_from_spec(spec)
spec.loader.exec_module(report)

OK = 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out'
IGNORED = 'test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 3 filtered out'
NONE = 'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out'
BAD = 'test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out'


def gate(name):
    return f"thread '{name}' panicked at tests/real_data/mod.rs:1:5:\nC2-REAL-REQUIRED {name}: unavailable\n"


# One fake test: what it prints, and whether it needs the gate to fail it.
def full():
    return lambda name, require: (0, f'== report\n{OK}\n', '')


def absent():
    def go(name, require):
        marker = f'C2-REAL-SKIP {name}: assets not present\n'
        return (101, BAD, marker + gate(name)) if require else (0, OK, marker)
    return go


def partly():
    def go(name, require):
        marker = (f'C2-REAL-PARTIAL {name} [base + ME]: no overlay\n'
                  f'C2-REAL-PARTIAL {name} [Tany]: add-on not present\n')
        return (101, BAD, marker + gate(name)) if require else (0, OK, marker)
    return go


def defect():
    return lambda name, require: (101, BAD, f"thread '{name}' panicked:\nassertion failed\n")


def partly_then_defect():
    return lambda name, require: (101, BAD, f'C2-REAL-PARTIAL {name} [x]: gone\nassertion failed\n')


class Cargo:
    """`subprocess.run` for the reporter's cargo calls over `suite`:
    `{binary: {test: behaviour}}`."""

    def __init__(self, suite, build=0):
        self.suite, self.build, self.envs = suite, build, []

    def __call__(self, cmd, cwd=None, env=None, **_):
        self.envs.append(env)
        binaries = [cmd[i + 1] for i, a in enumerate(cmd) if a == '--test']
        if '--no-run' in cmd:
            return subprocess.CompletedProcess(cmd, self.build, '', 'build log')
        tests = self.suite[binaries[0]]
        if '--list' in cmd:
            return subprocess.CompletedProcess(cmd, 0, ''.join(f'{t}: test\n' for t in tests), '')
        name = cmd[cmd.index('--exact') + 1]
        code, out, err = tests[name](name, report.REQUIRE_ENV in env)
        return subprocess.CompletedProcess(cmd, code, out, err)


def run(suite, *argv, env=None, build=0):
    cargo = Cargo(suite, build)
    out = io.StringIO()
    with mock.patch.dict(os.environ, env or {}, clear=True), contextlib.redirect_stdout(out):
        code = report.main(list(argv), run=cargo, binaries=sorted(suite))
    return code, out.getvalue(), cargo


class ReportTests(unittest.TestCase):
    def test_complete_assets_pass_either_way(self):
        suite = {'real_a': {'one': full(), 'two': full()}}
        for argv in ((), ('--require',)):
            code, text, _ = run(suite, *argv)
            self.assertEqual(code, 0, text)
            self.assertIn('2 total: 2 executed in full, 0 partial, 0 skipped, 0 failed', text)

    def test_absent_assets_are_reported_and_refused_when_required(self):
        suite = {'real_a': {'one': absent(), 'two': absent()}}
        code, text, _ = run(suite)
        self.assertEqual(code, 0, text)
        self.assertIn('0 executed in full, 0 partial, 2 skipped, 0 failed', text)
        self.assertIn('assets not present', text)
        code, text, _ = run(suite, '--require')
        self.assertEqual(code, 1, text)
        # The gate's failure is still a skip, not a defect.
        self.assertIn('2 skipped, 0 failed', text)

    def test_a_partial_test_is_not_counted_as_executed(self):
        suite = {'real_a': {'one': full(), 'two': partly()}}
        code, text, _ = run(suite)
        self.assertEqual(code, 0, text)
        self.assertIn('2 total: 1 executed in full, 1 partial, 0 skipped, 0 failed', text)
        self.assertIn('PARTIAL  real_a::two', text)
        self.assertIn('base + ME: no overlay', text)
        self.assertIn('Tany: add-on not present', text)
        code, text, _ = run(suite, '--require')
        self.assertEqual(code, 1, text)
        self.assertIn('1 partial, 0 skipped, 0 failed', text)

    def test_a_partly_available_set_counts_each_test_once(self):
        suite = {'real_a': {'one': full(), 'two': partly(), 'three': absent()},
                 'real_b': {'one': absent()}}
        code, text, _ = run(suite)
        self.assertEqual(code, 0, text)
        # `one` in two binaries is two tests.
        self.assertIn('4 total: 1 executed in full, 1 partial, 2 skipped, 0 failed', text)
        self.assertIn('SKIPPED  real_b::one', text)
        self.assertEqual(run(suite, '--require')[0], 1)

    def test_a_defect_fails_with_or_without_require(self):
        for behaviour in (defect(), partly_then_defect()):
            suite = {'real_a': {'one': behaviour, 'two': full()}}
            for argv in ((), ('--require',)):
                code, text, _ = run(suite, *argv)
                self.assertEqual(code, 1, text)
                self.assertIn('1 executed in full, 0 partial, 0 skipped, 1 failed', text)
                self.assertIn('assertion failed', text)

    def test_an_ignored_or_unrun_test_is_not_validation(self):
        suite = {'real_a': {'one': lambda n, r: (0, IGNORED, '')}}
        code, text, _ = run(suite)
        self.assertEqual(code, 0, text)
        self.assertIn('0 executed in full, 0 partial, 1 skipped', text)
        self.assertEqual(run(suite, '--require')[0], 1)
        suite = {'real_a': {'one': lambda n, r: (0, NONE, '')}}
        code, text, _ = run(suite)
        self.assertEqual(code, 1, text)
        self.assertIn('the test did not run', text)

    def test_no_tests_is_a_failure(self):
        self.assertEqual(run({})[0], 1)
        code, text, _ = run({'real_a': {}})
        self.assertEqual(code, 1, text)
        self.assertIn('no test could be listed', text)

    def test_a_build_failure_is_returned(self):
        code, text, _ = run({'real_a': {'one': full()}}, build=101)
        self.assertEqual(code, 101)
        self.assertIn('build log', text)

    def test_the_environment_decides_require_and_report_only_is_dropped(self):
        suite = {'real_a': {'one': absent()}}
        code, _, cargo = run(suite, env={report.REQUIRE_ENV: '1'})
        self.assertEqual(code, 1)
        code, text, cargo = run(suite, env={'C2_PROBE_REPORT_ONLY': '1', 'C2_CTX_BASELINE': '1'})
        self.assertEqual(code, 0)
        self.assertIn('C2_PROBE_REPORT_ONLY is ignored', text)
        for env in cargo.envs:
            self.assertNotIn('C2_PROBE_REPORT_ONLY', env)
            self.assertNotIn('C2_CTX_BASELINE', env)
            self.assertNotIn(report.REQUIRE_ENV, env)


if __name__ == '__main__':
    unittest.main()
