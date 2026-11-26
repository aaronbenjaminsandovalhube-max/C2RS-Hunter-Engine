#!/usr/bin/env python3
"""Report how much of the asset-dependent `real_*` validation actually ran.

The `real_*` integration tests of c2-mods read local game installs under
`source/` (not in the repository). Without them a test prints a marker line
and returns, which cargo counts as a pass. This script runs each test on its
own and puts it in one of four groups:

    executed  every case ran its checks
    partial   some cases ran; others lacked assets (`C2-REAL-PARTIAL`)
    skipped   nothing ran (`C2-REAL-SKIP`, or an ignored test)
    failed    a check failed, or the test could not be run

    python tools/real_data_report.py            # report
    python tools/real_data_report.py --require  # also fail on partial or skipped

`--require` sets C2_REQUIRE_REAL_DATA, so such a test fails itself too. A
failed test always gives a non-zero exit. Public CI runs without the assets
and reports; a machine that has them should use `--require`.
"""
import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

PC = Path(__file__).resolve().parent.parent / "pc-ver"
REQUIRE_ENV = "C2_REQUIRE_REAL_DATA"
# Variables that make a test print its findings without checking them.
REPORT_ONLY_ENV = ("C2_PROBE_REPORT_ONLY", "C2_CTX_BASELINE")

EXECUTED, PARTIAL, SKIPPED, FAILED = "executed", "partial", "skipped", "failed"


def classify(output: str, returncode: int) -> tuple[str, list[str]]:
    """One test's status and the lines that explain it, from its own run."""
    skips = re.findall(r"C2-REAL-SKIP \S+: (.*)$", output, re.M)
    partials = re.findall(r"C2-REAL-PARTIAL \S+ \[(.*?)\]: (.*)$", output, re.M)
    # A failure the requirement gate raised is a missing asset, not a defect.
    gated = "C2-REAL-REQUIRED" in output
    if returncode != 0 and not (gated and (skips or partials)):
        return FAILED, []
    if skips:
        return SKIPPED, skips
    if partials:
        return PARTIAL, [f"{case}: {why}" for case, why in partials]
    if re.search(r"^test result: ok\. 0 passed; 0 failed; 1 ignored", output, re.M):
        return SKIPPED, ["ignored"]
    if not re.search(r"^test result: ok\. 1 passed", output, re.M):
        return FAILED, ["the test did not run"]
    return EXECUTED, []


def summarize(results: list[tuple[str, str, list[str]]], require: bool) -> tuple[str, int]:
    """The report text and exit code for `(test, status, details)` results."""
    count = {s: sum(r[1] == s for r in results) for s in (EXECUTED, PARTIAL, SKIPPED, FAILED)}
    lines = [
        f"real-data tests: {len(results)} total: {count[EXECUTED]} executed in full, "
        f"{count[PARTIAL]} partial, {count[SKIPPED]} skipped, {count[FAILED]} failed"
    ]
    for status in (FAILED, PARTIAL, SKIPPED):
        for name, got, details in sorted(results):
            if got != status:
                continue
            lines.append(f"  {status.upper():8} {name}")
            lines.extend(f"             {d}" for d in details)
    incomplete = count[PARTIAL] + count[SKIPPED]
    code = 0
    if not results:
        lines.append("no real-data test was found")
        code = 1
    elif count[FAILED]:
        code = 1
    elif require and incomplete:
        lines.append(f"required: {incomplete} test(s) did not run in full")
        code = 1
    return "\n".join(lines), code


def cargo(run, env: dict, binaries: list[str], args: list[str]):
    cmd = ["cargo", "test", "--locked", "-p", "c2-mods"]
    for b in binaries:
        cmd += ["--test", b]
    return run(cmd + args, cwd=PC, env=env, capture_output=True, text=True)


def main(argv=None, run=subprocess.run, binaries=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--require", action="store_true")
    args = ap.parse_args(argv)
    env = dict(os.environ)
    require = args.require or REQUIRE_ENV in env
    if require:
        env[REQUIRE_ENV] = "1"
    for name in REPORT_ONLY_ENV:
        if env.pop(name, None) is not None:
            print(f"{name} is ignored: this run checks")
    if binaries is None:
        binaries = sorted(p.stem for p in (PC / "crates/c2-mods/tests").glob("real_*.rs"))
    if not binaries:
        text, code = summarize([], require)
        print(text)
        return code

    build = cargo(run, env, binaries, ["--no-run"])
    if build.returncode != 0:
        print((build.stdout + build.stderr)[-3000:])
        return build.returncode

    results, failures = [], []
    for binary in binaries:
        listed = cargo(run, env, [binary], ["--", "--list", "--format", "terse"])
        names = re.findall(r"^(\S+): test$", listed.stdout, re.M)
        if listed.returncode != 0 or not names:
            results.append((binary, FAILED, ["no test could be listed"]))
            failures.append((binary, listed.stdout + listed.stderr))
            continue
        for name in names:
            out = cargo(run, env, [binary], ["--", "--exact", name, "--nocapture"])
            output = out.stdout + "\n" + out.stderr
            status, details = classify(output, out.returncode)
            results.append((f"{binary}::{name}", status, details))
            if status == FAILED:
                failures.append((f"{binary}::{name}", output))

    text, code = summarize(results, require)
    print(text)
    for name, output in failures:
        print(f"\n--- {name} ---\n{output[-3000:]}")
    return code


if __name__ == "__main__":
    sys.exit(main())
