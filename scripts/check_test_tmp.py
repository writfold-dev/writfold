#!/usr/bin/env python3
"""A test run leaves nothing behind in the temp directory (#532).

Tests that made scratch directories by hand and never removed them filled
/tmp's inodes. This runs the tests of the packages given (by default the
harness, the agent and the KB) and fails if a `writfold-*` or `wf-*` entry
is in the temp directory afterwards that was not there before. Entries
that were already there are never touched. Run it where no other test run
is in progress, or another run's scratch looks like a leak.

A fresh `TMPDIR` for the run would be cleaner, but a KB test measures its
packet in tokens and the length of the world's path moves it, so the run
keeps the usual temp directory.

    python3 scripts/check_test_tmp.py [-p PACKAGE ...] [-- extra cargo args]
    python3 scripts/check_test_tmp.py --self-test
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

DEFAULT = ["writfold-harness", "writfold-agent", "writfold-kb"]

# Files production code writes once per process (the sandbox's empty file
# and its seccomp filter, writfold-runtime/src/contain): a test that runs a
# contained command triggers them, so each test process leaves these two.
# They are not test scratch; they are named here so a new leak is not
# hidden among them.
PER_PROCESS = ("writfold-empty-", "writfold-seccomp-")


def named_in(real: Path) -> set[str]:
    """The scratch-looking names in `real`, but for the known per-process files."""
    return {
        entry.name
        for entry in real.iterdir()
        if entry.name.startswith(("writfold-", "wf-")) and not entry.name.startswith(PER_PROCESS)
    }


def verdict(new_in_real: set[str]) -> list[str]:
    """The faults, in words; empty when the run left nothing."""
    if not new_in_real:
        return []
    shown = ", ".join(sorted(new_in_real)[:10])
    more = f" and {len(new_in_real) - 10} more" if len(new_in_real) > 10 else ""
    return [f"{len(new_in_real)} new entries in the temp directory: {shown}{more}"]


def self_test() -> int:
    with tempfile.TemporaryDirectory() as raw:
        scratch = Path(raw)
        before = named_in(scratch)
        (scratch / "writfold-seccomp-9").write_text("x")
        (scratch / "unrelated").mkdir()
        assert verdict(named_in(scratch) - before) == [], "per-process and foreign names pass"
        (scratch / "writfold-x-1-0").mkdir()
        (scratch / "wf-mcp-y").mkdir()
        faults = verdict(named_in(scratch) - before)
        assert len(faults) == 1 and "writfold-x-1-0" in faults[0] and "wf-mcp-y" in faults[0], faults
    print("CHECK_TEST_TMP self-test ok")
    return 0


def main(argv: list[str]) -> int:
    if argv[:1] == ["--self-test"]:
        return self_test()
    extra: list[str] = []
    if "--" in argv:
        at = argv.index("--")
        argv, extra = argv[:at], argv[at + 1 :]
    packages = [argv[i + 1] for i, word in enumerate(argv) if word == "-p" and i + 1 < len(argv)]
    packages = packages or DEFAULT
    real = Path(tempfile.gettempdir())
    before = named_in(real)
    cmd = ["cargo", "test", "--locked", "--offline", "--no-fail-fast", *extra]
    for package in packages:
        cmd += ["-p", package]
    ran = subprocess.run(cmd, check=False)
    faults = verdict(named_in(real) - before)
    for fault in faults:
        print(f"CHECK_TEST_TMP fault: {fault}")
    if ran.returncode != 0:
        print("CHECK_TEST_TMP: the tests themselves failed")
        return ran.returncode
    if faults:
        return 1
    print(f"CHECK_TEST_TMP ok: {', '.join(packages)} left nothing behind")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
