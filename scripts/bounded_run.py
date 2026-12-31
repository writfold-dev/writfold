#!/usr/bin/env python3
"""The bounded checks, run and recorded (#1390): TLC over the models under
`spec/`, Kani over the declared harnesses, loom over the declared tests.

    scripts/bounded run [--slow | --all] [--again] [--only TEXT] [--tool T] [--jobs N]
    scripts/bounded plan [--slow | --all] [--again] [--only TEXT] [--tool T]
    scripts/bounded check
    scripts/bounded look MODEL --because "..."      (bounded_tie.py)

`run` runs what is stale: a run whose inputs are those of its record is
not run again (`--again` runs it all the same). Without `--slow` or
`--all` it leaves the slow set alone. A run is recorded only when it says
what `bounded.toml` declares; anything else, a time limit and a missing
tool included, is a failure and leaves no record. `check` is
`bounded_checks.py` and starts no tool.

These are checks up to a bound. A run that passed says that nothing was
found within the bounds of its configuration, and no more.
"""
from __future__ import annotations

import argparse
import concurrent.futures
import datetime
import fcntl
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

import bounded_reach
import bounded_tie
from bounded_checks import (NO_ERROR, ROOT, SECTIONS, TEMPORAL, TOOLS, Refused, Run, check, declared, named, pins,
                            read_record, seal, settings, source_faults, spec_faults, tool_identities, write_record)


def kept(scratch: Path, run: Run, output: str) -> str:
    """What the tool printed, in a file under `target/`, for a run that says something else than it must."""
    log = scratch / (re.sub(r"[^A-Za-z0-9_.-]+", "-", run.key) + ".log")
    log.write_text(output)
    return str(log)


def allowance() -> list[str]:
    """The CPU allowance every tool starts under."""
    cpus = os.environ.get("BOUNDED_CPUS")
    return ["nice", "-n", "19"] + (["taskset", "-c", cpus] if cpus else [])


def cache() -> Path:
    return Path(os.environ.get("BOUNDED_CACHE", str(Path.home() / ".cache/writfold-bounded")))


def tlc_tool(root: Path) -> list[str]:
    """Java and the pinned jar, or a refusal that says what is missing."""
    java = os.environ.get("BOUNDED_JAVA") or shutil.which("java")
    if not java:
        raise Refused("tool missing: no java (set BOUNDED_JAVA, or run in the tools image)")
    pin = pins(root)["tlc"]
    image = Path("/opt/tla/tla2tools.jar")
    kept = image if image.is_file() else cache() / f"tla2tools-{pin['archive_sha256'][:12]}.jar"
    jar = Path(os.environ.get("BOUNDED_TLC_JAR") or kept)
    if not jar.exists():
        jar.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(["curl", "-fsSL", "-o", str(jar), pin["url"]], check=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != pin["archive_sha256"]:
        raise Refused(f"tool missing: {jar} is not the pinned tla2tools.jar")
    return [java, "-XX:+UseParallelGC", "-cp", str(jar), "tlc2.TLC"]


def floor() -> int:
    """The free bytes below which a run is stopped: TLC keeps its queue of states on the disk."""
    return int(os.environ.get("BOUNDED_DISK_FLOOR_GIB", "20")) << 30


def within(command: list[str], folder: Path, limit: int, scratch: Path) -> tuple[str, object]:
    """Run to the end, to the time limit, or until the disk is nearly full; what was printed, and how it ended."""
    printed = scratch / f"{folder.name}.out"
    try:
        with open(printed, "w") as out:
            process = subprocess.Popen(command, cwd=folder, stdout=out, stderr=subprocess.STDOUT)
            started, code = time.monotonic(), None
            while code is None:
                try:
                    code = process.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    if shutil.disk_usage(scratch).free < floor():
                        code = "disk"
                    elif time.monotonic() - started > limit:
                        code = "timeout"
            if isinstance(code, str):
                process.kill()
                process.wait()
        return printed.read_text(errors="replace"), code
    finally:
        printed.unlink(missing_ok=True)


def read_tlc(output: str, code: object) -> dict:
    """What a TLC run said: its result, and what it explored."""
    said: dict = {}
    counts = re.findall(r"([\d,]+) states generated, ([\d,]+) distinct states found, ([\d,]+) states left on queue", output)
    left = None
    if counts:
        said["generated"], said["distinct"], left = (int(n.replace(",", "")) for n in counts[-1])
    depth = re.search(r"The depth of the complete state graph search is (\d+)", output)
    if depth:
        said["depth"] = int(depth.group(1))
    errors = [line for line in output.splitlines() if line.startswith("Error:")]
    first = errors[0] if errors else ""
    violated = re.search(r"Error: (?:Invariant|Action property) (\w+) is violated", first)
    if code == "timeout":
        said["result"] = "incomplete: stopped at its time limit"
    elif code == "disk":
        said["result"] = f"incomplete: stopped, the disk had less than {floor() >> 30} GiB free"
    elif "Model checking completed. No error has been found." in output and code == 0 and left == 0:
        said["result"] = NO_ERROR
    elif violated:
        said["result"] = f"violates {violated.group(1)}"
    elif "Temporal properties were violated" in first:
        said["result"] = TEMPORAL
    elif "Deadlock reached" in first:
        said["result"] = "failed: deadlock"
    else:
        last = output.strip().splitlines()[-1] if output.strip() else "no output"
        said["result"] = "failed: " + (first or last)[:200]
    return said


def run_tlc(root: Path, run: Run, tool: list[str], workers: int, limit: int, scratch: Path) -> dict:
    """One configuration, in a folder that holds its model and itself and nothing else."""
    model = run.more["model"]
    folder = Path(tempfile.mkdtemp(prefix="tlc-", dir=scratch))
    try:
        for path in run.inputs:
            shutil.copy(root / path, folder)
        heap = os.environ.get("BOUNDED_HEAP", "-Xmx12g" if workers > 1 else "-Xmx3g")
        # TLC prints its coverage every so many minutes and at the end: only the end is read.
        coverage = ["-coverage", "20000"] if bounded_reach.wants(run) else []
        command = allowance() + tool[:1] + [heap] + tool[1:] + coverage + [
            "-workers", str(workers), "-metadir", str(folder / "states"), "-config", run.name, f"{model}.tla"]
        started = time.monotonic()
        output, code = within(command, folder, limit, scratch)
        said = read_tlc(output, code)
        said["log"] = kept(scratch, run, output)
        if said["result"] == TEMPORAL:
            properties = named((root / "spec" / run.name).read_text(), SECTIONS[2:])
            if len(properties) == 1:
                said["result"] = f"violates {properties[0]}"
        if said["result"] == NO_ERROR and coverage:
            try:
                reached = bounded_reach.read(output, {model: (root / f"spec/{model}.tla").read_text()}, model,
                                             (root / "spec" / run.name).read_text())
            except bounded_reach.Unread as why:
                reached, said["result"] = {}, str(why)
            if reached is None:
                said["result"] = "incomplete: TLC printed no coverage"
            else:
                said.update(reached)
        said["seconds"] = round(time.monotonic() - started, 1)
        said["workers"] = workers
        return said
    finally:
        shutil.rmtree(folder, ignore_errors=True)


KANI = r"""
set -e
export KANI_HOME=/kani/home RUSTUP_HOME=/kani/rustup HOME=/kh CARGO_NET_OFFLINE=true CARGO_HOME=/usr/local/cargo
mkdir -p /kh /kani/home /kani/rustup /kani/bin
k=/kani/kani-$KANI_VERSION/kani-$KANI_VERSION
ln -sfn "$k" /kani/home/kani-$KANI_VERSION
ln -sf "$k/bin/kani-driver" /kani/bin/cargo-kani
export PATH="$k/bin:/kani/bin:/usr/local/cargo/bin:$PATH"
full=$(cat "$k/rust-toolchain-version")
nightly=${full%-x86_64-unknown-linux-gnu}
[ -d /kani/rustup/toolchains/$full ] ||
    { rustup toolchain install "$nightly" --profile minimal -c rustc-dev -c rust-src -c llvm-tools; }
rustup toolchain link kani-$KANI_VERSION "/kani/rustup/toolchains/$full" 2>/dev/null || true
ln -sfn "/kani/rustup/toolchains/$full" "$k/toolchain"
# rust-toolchain.toml of the workspace must not pull its own toolchain in.
export RUSTUP_TOOLCHAIN=$full
cd /w
exec timeout "$LIMIT" cargo-kani kani -p "$PACKAGE" --harness "$HARNESS" --target-dir /kani/target
"""


def kani_home(root: Path) -> str:
    """The pinned Kani release, fetched and compared with its pin; its version."""
    pin = pins(root)["kani"]
    version = pin["version"].split()[0]
    home, tar = cache() / f"kani-{version}", cache() / f"kani-{version}.tar.gz"
    if not (home / f"kani-{version}").is_dir():
        cache().mkdir(parents=True, exist_ok=True)
        if not tar.exists():
            subprocess.run(["curl", "-fL", "-o", str(tar), pin["url"]], check=True)
        if hashlib.sha256(tar.read_bytes()).hexdigest() != pin["archive_sha256"]:
            raise Refused(f"tool missing: {tar} is not the pinned Kani release")
        home.mkdir(parents=True, exist_ok=True)
        subprocess.run(["tar", "-xzf", str(tar), "-C", str(home)], check=True)
    return version


def read_kani(output: str, code: int) -> dict:
    """What a Kani run said."""
    said: dict = {}
    if "VERIFICATION:- SUCCESSFUL" in output and code == 0:
        said["result"] = NO_ERROR
        checks = re.search(r"\*\* (\d+) of (\d+) failed", output)
        if checks:
            said["checks"] = int(checks.group(2))
    elif code == 124:
        said["result"] = "incomplete: stopped at its time limit"
    elif "VERIFICATION:- FAILED" in output:
        said["result"] = "failed: Kani found a failing check"
    else:
        last = output.strip().splitlines()[-1][:200] if output.strip() else "no output"
        said["result"] = "failed: " + last
    return said


def run_kani(root: Path, run: Run, version: str, limit: int) -> dict:
    """One harness, in the tools image against the tree; the container goes when it ends."""
    image = os.environ.get("BOUNDED_IMAGE", "ghcr.io/tauten-dev/tauten-cli:v2.11.1")
    command = ["docker", "run", "--rm", "--name", f"writfold-bounded-{run.more['harness']}-{os.getpid()}",
               "--cpus", "4", "--memory", "12g",
               "-v", f"{cache()}:/kani", "-v", f"{root}:/w",
               "-v", f"{Path.home()}/.cargo/registry:/usr/local/cargo/registry",
               "-v", f"{Path.home()}/.cargo/git:/usr/local/cargo/git",
               "-e", f"KANI_VERSION={version}", "-e", f"PACKAGE={run.more['package']}",
               "-e", f"HARNESS={run.more['harness']}", "-e", f"LIMIT={limit}", image, "sh", "-c", KANI]
    started = time.monotonic()
    done = subprocess.run(command, capture_output=True, text=True)
    said = read_kani(done.stdout + done.stderr, done.returncode)
    said["seconds"] = round(time.monotonic() - started, 1)
    said["log"] = kept(root / "target/bounded", run, done.stdout + done.stderr)
    return said


def read_loom(output: str, code: int, scenarios: int) -> dict:
    """What a loom test said: every declared scenario ran and none failed."""
    passed = re.search(r"test result: ok\. (\d+) passed; 0 failed", output)
    if code == 0 and passed and int(passed.group(1)) == scenarios:
        return {"result": NO_ERROR, "scenarios": scenarios}
    if code == 0 and passed:
        return {"result": f"failed: {passed.group(1)} scenarios ran, {scenarios} are declared"}
    last = [line for line in output.splitlines() if line.strip()]
    return {"result": "failed: " + (last[-1][:200] if last else "no output")}


def run_loom(root: Path, run: Run, limit: int) -> dict:
    """One loom test: every interleaving of its scenarios."""
    kind = ["--bin", run.more["package"]] if run.more["target"] == "bin" else ["--lib"]
    command = allowance() + ["cargo", "test", "-p", run.more["package"], *kind, "--release", "--offline",
                             "--target-dir", "target/loom", run.more["test"]]
    env = dict(os.environ, RUSTFLAGS="--cfg loom")
    started = time.monotonic()
    try:
        done = subprocess.run(command, cwd=root, env=env, capture_output=True, text=True, timeout=limit)
        said = read_loom(done.stdout + done.stderr, done.returncode, run.more["scenarios"])
        said["log"] = kept(root / "target/bounded", run, done.stdout + done.stderr)
    except subprocess.TimeoutExpired:
        said = {"result": "incomplete: stopped at its time limit"}
    said["seconds"] = round(time.monotonic() - started, 1)
    return said


def amend(root: Path, scratch: Path, entries: dict[str, dict | None], keys: set[str]) -> None:
    """These entries into the record on disk (None takes one out), and out of it what is not declared."""
    with open(scratch / "record.lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        record = read_record(root)
        for key, entry in entries.items():
            if entry is None:
                record["runs"].pop(key, None)
            else:
                record["runs"][key] = entry
        for key in set(record["runs"]) - keys:
            del record["runs"][key]
        write_record(root, record)


def chosen(root: Path, args: argparse.Namespace) -> tuple[list[Run], list[Run], dict, dict[str, str]]:
    """The runs asked for that are stale, and those left as they are."""
    runs, tools, record = declared(root), tool_identities(root), read_record(root)
    asked = [run for run in runs
             if (args.all or run.slow == args.slow)
             and (not args.tool or run.tool == args.tool)
             and (not args.only or args.only in run.key)]
    stale = []
    for run in asked:
        entry = record["runs"].get(run.key)
        current = entry and entry["inputs"] == run.digest(root, tools) and entry.get("seal") == seal(run.key, entry)
        if current and bounded_reach.wants(run) and not all(field in entry for field in bounded_reach.FIELDS):
            current = False  # recorded before coverage was (#1530)
        if args.again or not current:
            stale.append(run)
    return stale, [run for run in asked if run not in stale], record, tools


def plan(root: Path, args: argparse.Namespace) -> int:
    stale, kept, record, _ = chosen(root, args)
    known = 0.0
    for run in stale:
        entry = record["runs"].get(run.key)
        known += entry["seconds"] if entry else 0
        print(f"bounded: would run {run.key} ({'last time ' + str(entry['seconds']) + ' s' if entry else 'never recorded'})")
    print(f"bounded: {len(stale)} to run, {len(kept)} current; those recorded before took {round(known)} s in all, one after the other")
    return 0


def run(root: Path, args: argparse.Namespace) -> int:
    faults = spec_faults(root, declared(root), settings(root)) + source_faults(root, declared(root))
    if faults:
        for fault in faults:
            print(f"bounded: {fault}")
        return 1
    stale, kept, record, tools = chosen(root, args)
    limits = settings(root)["limits"]
    scratch = root / "target/bounded"
    scratch.mkdir(parents=True, exist_ok=True)
    started, today = time.monotonic(), datetime.date.today().isoformat()
    wrong: list[str] = []
    declared_keys = {one.key for one in declared(root)}

    def settle(one: Run, said: dict) -> None:
        """Into the record as it is on disk now: another `run` may have written since this one began."""
        entry, log = None, said.pop("log", None)
        if said["result"] == one.expect:
            entry = dict(said, inputs=one.digest(root, tools), on=today, set="slow" if one.slow else "fast",
                         tool=tools[one.tool].split(" sha256:")[0])
            if one.more.get("bound"):
                entry["bound"] = one.more["bound"]
            entry["seal"] = seal(one.key, entry)
            print(f"bounded: {one.key}: {said['result']}, as it must ({said['seconds']} s)", flush=True)
        else:
            wrong.append(one.key)
            print(f"bounded: {one.key}: {said['result']}; it must say {one.expect}"
                  + (f" (what the tool printed: {Path(log).relative_to(root)})" if log else ""), flush=True)
        if not args.no_write:
            amend(root, scratch, {one.key: entry}, declared_keys)

    tlc = [one for one in stale if one.tool == "tlc"]
    if tlc:
        tool = tlc_tool(root)
        with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
            jobs = {pool.submit(run_tlc, root, one, tool, 1, int(limits.get("fast", 300)), scratch): one
                    for one in tlc if not one.slow}
            for job in concurrent.futures.as_completed(jobs):
                settle(jobs[job], job.result())
        for one in tlc:
            if one.slow:
                settle(one, run_tlc(root, one, tool, args.jobs, int(limits.get("slow", 14400)), scratch))
    kani = [one for one in stale if one.tool == "kani"]
    if kani:
        if not shutil.which("docker"):
            raise Refused("tool missing: Kani runs in the tools image, and there is no docker")
        version = kani_home(root)
        for one in kani:
            settle(one, run_kani(root, one, version, int(limits.get("kani", 1800))))
    for one in stale:
        if one.tool == "loom":
            settle(one, run_loom(root, one, int(limits.get("loom", 3600))))
    if not args.no_write:
        amend(root, scratch, {}, declared_keys)
    spent = round(time.monotonic() - started)
    print(f"bounded: {len(stale) - len(wrong)} of {len(stale)} runs said what they must, "
          f"{len(kept)} were current and not run, {spent} s")
    return 1 if wrong else 0


def main() -> int:
    parser = argparse.ArgumentParser(prog="scripts/bounded", description="Run, record and check the bounded checks.")
    parser.add_argument("--root", type=Path, default=ROOT)
    sub = parser.add_subparsers(dest="command", required=True)
    for name in ("run", "plan"):
        one = sub.add_parser(name)
        one.add_argument("--slow", action="store_true", help="the slow set only")
        one.add_argument("--all", action="store_true", help="the fast and the slow set")
        one.add_argument("--again", action="store_true", help="also what is recorded for its current inputs")
        one.add_argument("--only", help="runs whose name contains this")
        one.add_argument("--tool", choices=TOOLS)
        one.add_argument("--jobs", type=int, default=8)
        one.add_argument("--no-write", action="store_true", help="leave the record as it is")
    sub.add_parser("check")
    one = sub.add_parser("look", help="record that a model's changed functions were read against it")
    one.add_argument("model")
    one.add_argument("--because", required=True, help="what changed, and why the model still stands for it")
    one = sub.add_parser("reach", help="what each passing configuration of a model never reaches")
    one.add_argument("model")
    args = parser.parse_args()
    try:
        if args.command == "check":
            root = args.root.resolve()
            return max(check(root), bounded_tie.check(root), bounded_reach.check(root))
        if args.command == "reach":
            return bounded_reach.reach(args.root.resolve(), args.model)
        if args.command == "look":
            return bounded_tie.look(args.root.resolve(), args.model, args.because)
        return (run if args.command == "run" else plan)(args.root.resolve(), args)
    except Refused as refused:
        print(f"bounded: {refused}")
        return 2


if __name__ == "__main__":
    sys.exit(main())
