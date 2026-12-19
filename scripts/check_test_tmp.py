#!/usr/bin/env python3
"""A test run leaves nothing behind in the temp directory (#532).

Tests that made scratch directories by hand and never removed them filled
/tmp's inodes. This runs the tests of the packages given (by default the
harness, the agent and the KB) with `TMPDIR` set to a new directory, so
every `std::env::temp_dir()` lands there, and fails if anything is left in
it afterwards. It also fails if a `writfold-*` entry appeared in the real
/tmp, for a test that wrote there by name. Existing entries are never
touched.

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


def leftovers(scratch: Path) -> list[str]:
    """The names left in `scratch`, sorted."""
    return sorted(
        entry.name
        for entry in scratch.iterdir()
        if not entry.name.startswith(PER_PROCESS)
    )


def named_in(real: Path) -> set[str]:
    return {entry.name for entry in real.iterdir() if entry.name.startswith("writfold-")}


def verdict(left: list[str], new_in_real: set[str]) -> list[str]:
    """The faults, in words; empty when the run left nothing."""
    faults = []
    if left:
        shown = ", ".join(left[:10])
        more = f" and {len(left) - 10} more" if len(left) > 10 else ""
        faults.append(f"{len(left)} entries left in the run's temp directory: {shown}{more}")
    if new_in_real:
        faults.append(f"{len(new_in_real)} new writfold-* entries in /tmp: {sorted(new_in_real)[:10]}")
    return faults


def self_test() -> int:
    with tempfile.TemporaryDirectory() as raw:
        scratch = Path(raw)
        assert verdict(leftovers(scratch), set()) == []
        (scratch / "writfold-seccomp-9").write_text("x")
        assert leftovers(scratch) == [], "a per-process file is known"
        (scratch / "writfold-x-1-0").mkdir()
        faults = verdict(leftovers(scratch), set())
        assert len(faults) == 1 and "writfold-x-1-0" in faults[0], faults
        assert verdict([], {"writfold-y"}) and "writfold-y" in verdict([], {"writfold-y"})[0]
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
    scratch = Path(tempfile.mkdtemp(prefix="check-test-tmp-"))
    env = dict(os.environ, TMPDIR=str(scratch))
    cmd = ["cargo", "test", "--locked", "--offline", "--no-fail-fast", *extra]
    for package in packages:
        cmd += ["-p", package]
    ran = subprocess.run(cmd, env=env, check=False)
    faults = verdict(leftovers(scratch), named_in(real) - before)
    if not faults:
        for known in scratch.iterdir():
            known.unlink()
        scratch.rmdir()
    for fault in faults:
        print(f"CHECK_TEST_TMP fault: {fault} (kept {scratch})")
    if ran.returncode != 0:
        print("CHECK_TEST_TMP: the tests themselves failed; leftovers are as above")
        return ran.returncode
    if faults:
        return 1
    print(f"CHECK_TEST_TMP ok: {', '.join(packages)} left nothing behind")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
