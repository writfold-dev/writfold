#!/usr/bin/env python3
"""The unit gate's test run (#93): the workspace tests, built once and run
several test executables at a time.

`cargo test --workspace` builds every test executable and then runs them one
after another; the gate's time went to that serial run (174 executables,
about 1050 of 1115 seconds). This builds the same executables with
`cargo test --no-run`, runs them WRITFOLD_TEST_JOBS at a time (default 4),
each in its package directory with the variables cargo sets, then runs the
doctests as `cargo test --doc` does. Each executable's output is printed
whole, in build order, so the `test result:` lines the gate counts are the
ones `cargo test` prints. Each runs with WRITFOLD_REQUIRE_VALE=1, so the
real-Vale conformance test fails rather than skips when the pinned Vale is
missing. The exit status is 101 when any test failed, as
cargo's is; a failed build exits with cargo's status.

A group (a test executable, or the doctests) that fails is run once more,
alone, after all the others (#1101). Both outputs are printed; the first
one's `test result:` lines are reworded so that only the second run is
counted. A group that fails twice fails the run. One that passes alone is
named in a `unit: passed alone:` line, which the gate puts in its receipt.
This does let an intermittent fault through that one failing run would
have stopped, so such a line is a fault to file, not noise.

While it runs, `unit: N/M test groups done` lines go to stderr.

Extra arguments are passed to cargo (the gate passes none).
"""
from __future__ import annotations

import concurrent.futures
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import threading

CARGO = os.environ.get("CARGO", "cargo")
BASE = ["--workspace", "--locked", "--offline"]


def executables(extra: list[str]) -> list[tuple[str, Path, Path]]:
    """(name, executable, package directory) of every test target, in order."""
    build = subprocess.run(
        [CARGO, "test", *BASE, *extra, "--no-run", "--message-format=json-render-diagnostics"],
        stdout=subprocess.PIPE, text=True, check=False)
    if build.returncode != 0:
        raise SystemExit(build.returncode)
    found = []
    for line in build.stdout.splitlines():
        try:
            record = json.loads(line)
        except json.JSONDecodeError:
            continue
        if record.get("reason") != "compiler-artifact" or not record.get("profile", {}).get("test"):
            continue
        if record.get("executable"):
            target = record["target"]
            name = f"{record['package_id'].split('#')[0].rsplit('/', 1)[-1]}::{target['name']} ({target['kind'][0]})"
            found.append((name, Path(record["executable"]), Path(record["manifest_path"]).parent))
    if not found:
        raise SystemExit("no test executables were built")
    return found


def run(entry: tuple[str, Path, Path]) -> tuple[str, int, str]:
    name, executable, package = entry
    # The tools image carries the pinned Vale, so its conformance test must
    # run rather than skip (#133).
    env = dict(os.environ, CARGO_MANIFEST_DIR=str(package), WRITFOLD_REQUIRE_VALE="1")
    result = subprocess.run([str(executable)], cwd=package, env=env, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, text=True, errors="replace", check=False)
    return name, result.returncode, result.stdout


def doctests(extra: list[str]) -> tuple[str, int, str]:
    result = subprocess.run([CARGO, "test", *BASE, *extra, "--doc"], stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, text=True, errors="replace", check=False)
    return "doctests", result.returncode, result.stdout


def show(name: str, output: str) -> None:
    print(f"     Running {name}", flush=True)
    sys.stdout.write(output)
    sys.stdout.flush()


def first_run(output: str) -> str:
    """A failed first run's output, its counts left out of the gate's count."""
    return output.replace("test result: ", "test result (first run): ")


def say(text: str) -> None:
    print(f"unit: {text}", file=sys.stderr, flush=True)


def main() -> int:
    extra = sys.argv[1:]
    found = executables(extra)
    jobs = max(1, int(os.environ.get("WRITFOLD_TEST_JOBS", "4") or "4"))
    total = len(found) + 1  # the doctests are a group of their own
    lock, done = threading.Lock(), [0]

    def finished(_: object = None) -> None:
        with lock:
            done[0] += 1
            say(f"{done[0]}/{total} test groups done")

    failed: list[tuple[str, int, str, object]] = []

    def judge(result: tuple[str, int, str], again: object) -> None:
        name, code, output = result
        show(name, first_run(output) if code != 0 else output)
        if code != 0:
            failed.append((name, code, output, again))

    with concurrent.futures.ThreadPoolExecutor(max_workers=jobs) as pool:
        futures = [pool.submit(run, entry) for entry in found]
        for future in futures:
            future.add_done_callback(finished)
        for entry, future in zip(found, futures):
            judge(future.result(), lambda entry=entry: run(entry))
    judge(doctests(extra), lambda: doctests(extra))
    finished()

    twice, alone = [], []
    for name, code, output, again in failed:
        say(f"running {name} once more, alone")
        _, second, repeat = again()
        show(f"{name}, alone, after it failed", repeat)
        # A first failure with no output is not on record: it does not pass.
        if second != 0 or not output.strip():
            twice.append(name)
            continue
        tests = ", ".join(re.findall(r"^---- (\S+) stdout ----$", output, re.M)) or "none named"
        alone.append(name)
        print(f"unit: passed alone: {name}; first run exit {code}, failing tests: {tests}", flush=True)
    if twice:
        print(f"error: {len(twice)} test target(s) failed twice: {', '.join(twice)}", file=sys.stderr)
        return 101
    also = f"; {len(alone)} passed only alone: {', '.join(alone)}" if alone else ""
    print(f"unit tests: {len(found)} executables and the doctests passed ({jobs} at a time){also}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
