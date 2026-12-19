#!/usr/bin/env python3
"""A test run leaves nothing behind in the temp directory (#532).

Tests that made scratch directories by hand and never removed them filled
/tmp's inodes. This runs the tests of the packages given (by default the
harness, the agent and the KB) with `TMPDIR` set to a new, short directory,
so every `std::env::temp_dir()` lands there and no other session's
directories can look like a leak, and fails if anything is left in it
afterwards. It also fails if a `writfold-*` or `wf-*` entry appeared in the
real /tmp for a test that wrote there by name. Existing entries are never
touched. The directory is short because some output is cut to a token
budget and a path is part of it (the KB tests pad their world's path to
one length, so they hold up to a 30-character `TMPDIR`).

    python3 scripts/check_test_tmp.py [-p PACKAGE ...] [-- extra cargo args]
    python3 scripts/check_test_tmp.py --self-test
"""
from __future__ import annotations

import os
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
    """The scratch-looking names in `real`."""
    return {entry.name for entry in real.iterdir() if entry.name.startswith(("writfold-", "wf-"))}


def leftovers(scratch: Path) -> set[str]:
    return {entry.name for entry in scratch.iterdir()}


def verdict(new: set[str]) -> list[str]:
    """The faults, in words; empty when the run left nothing."""
    if not new:
        return []
    shown = ", ".join(sorted(new)[:10])
    more = f" and {len(new) - 10} more" if len(new) > 10 else ""
    return [f"{len(new)} entries left: {shown}{more}"]


def self_test() -> int:
    with tempfile.TemporaryDirectory() as raw:
        scratch = Path(raw)
        assert verdict(leftovers(scratch)) == []
        (scratch / "writfold-x-1-0").mkdir()
        faults = verdict(leftovers(scratch))
        assert len(faults) == 1 and "writfold-x-1-0" in faults[0], faults
        before = named_in(scratch)
        (scratch / "unrelated").mkdir()
        (scratch / "wf-mcp-y").mkdir()
        assert named_in(scratch) - before == {"wf-mcp-y"}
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
    scratch = Path(tempfile.mkdtemp(prefix="t", dir=real))
    cmd = ["cargo", "test", "--locked", "--offline", "--no-fail-fast", *extra]
    for package in packages:
        cmd += ["-p", package]
    ran = subprocess.run(cmd, env=dict(os.environ, TMPDIR=str(scratch)), check=False)
    faults = verdict(leftovers(scratch)) + verdict(named_in(real) - before)
    if not faults:
        scratch.rmdir()
    for fault in faults:
        print(f"CHECK_TEST_TMP fault: {fault} (kept {scratch})")
    if ran.returncode != 0:
        print("CHECK_TEST_TMP: the tests themselves failed")
        return ran.returncode
    if faults:
        return 1
    print(f"CHECK_TEST_TMP ok: {', '.join(packages)} left nothing behind")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
