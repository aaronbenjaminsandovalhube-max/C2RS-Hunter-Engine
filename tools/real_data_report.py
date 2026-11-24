#!/usr/bin/env python3
"""Report how many asset-dependent `real_*` tests executed and how many skipped.

The `real_*` integration tests of c2-mods read local game installs under
`source/` (not in the repository). Without them a test prints a
`C2-REAL-SKIP` line and returns, which cargo counts as a pass. This script
runs those tests and separates real validation from skips.

    python tools/real_data_report.py            # report only
    python tools/real_data_report.py --require  # exit 1 if any test skipped

`--require` also sets C2_REQUIRE_REAL_DATA, so a skipping test fails itself.
Public CI runs without the assets and reports; a machine that has them
should use `--require`.
"""
import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

PC = Path(__file__).resolve().parent.parent / "pc-ver"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--require", action="store_true")
    args = ap.parse_args()
    env = dict(os.environ)
    if args.require:
        env["C2_REQUIRE_REAL_DATA"] = "1"
    tests = sorted(p.stem for p in (PC / "crates/c2-mods/tests").glob("real_*.rs"))
    cmd = ["cargo", "test", "--locked", "-p", "c2-mods"]
    for t in tests:
        cmd += ["--test", t]
    cmd += ["--", "--nocapture", "--test-threads=1"]
    out = subprocess.run(cmd, cwd=PC, env=env, capture_output=True, text=True)
    text = out.stdout + out.stderr
    ran = set(re.findall(r"^test (\S+) \.\.\. ", text, re.M))
    skipped = set(re.findall(r"C2-REAL-SKIP (\S+):", text))
    executed = ran - skipped
    print(f"real-data tests: {len(ran)} total, {len(executed)} executed, {len(skipped)} skipped")
    for name in sorted(skipped):
        print(f"  SKIPPED  {name}")
    if out.returncode != 0:
        print(text[-3000:])
        return out.returncode
    if args.require and skipped:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
