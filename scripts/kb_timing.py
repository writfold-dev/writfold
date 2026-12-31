#!/usr/bin/env python3
"""The speed check of a release: counted work, and the latency beside it.

    python3 scripts/kb_timing.py BINARY [--records N] [--calls N] [--json OUT]
    python3 scripts/kb_timing.py --self-test

What refuses a binary is the work of the KB commands, counted against
`scripts/kb_budget.json` (scripts/kb_counts.py, #1373): wall time moves with
the load of the host, the counts do not. The latency of `find` and session
start (#222) is measured and printed, and refuses nothing.

For the latency it generates a KB of N tickets (default 3,000; the shape of the v0.6.0-dev.4
measurement in docs/guide/validation.md: a title and three sections of 20
to 55 words each, plus one asset), commits it in a scratch repository, and
times the release binary with process start included:

- four `find --json` query shapes (exact ID, a short phrase with many hits,
  a long phrase only `text-any` answers, a miss with suggestions), each
  called CALLS times after one warm-up call;
- `kb hook session-start` warm (the index current) and cold (the index
  file deleted before each call, so the call rebuilds it).

It prints median and p95 per row and names each median past its mark
(BUDGET_MS). It exits 1 only when a count is past its budget. No real data;
the generator is seeded.

`--self-test` runs the measure-and-judge path of the latency against a
stand-in binary that sleeps, reads planted traces for the counts, and checks
which of the two can fail the command. The quality gate runs it.
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import random
import statistics
import subprocess
import sys
import tempfile
import time

import kb_counts

# Marks in milliseconds (median), printed when passed and refusing nothing.
# See docs/guide/validation.md for the measured numbers behind them.
BUDGET_MS = {
    "find exact-id": 150.0,
    "find short-phrase": 120.0,
    "find long-phrase": 150.0,
    "find miss": 180.0,
    "session-start warm": 150.0,
}
QUERIES = {
    "find exact-id": "SYN-1234",
    "find short-phrase": "ledger flush",
    "find long-phrase": "restore lost information after disaster",
    "find miss": "zzqx unmatched phrase",
}
WORDS = ("ledger flush tenant shard batch replica quorum index cursor stall restore "
         "lost information after disaster invoice queue latency month end store "
         "fsync write retry backoff region failover snapshot compaction").split()
GIT_ENV = {"GIT_CONFIG_GLOBAL": "/dev/null", "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@x.invalid",
           "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@x.invalid"}


def generate(root: Path, records: int) -> None:
    """A seeded KB of `records` tickets and one asset, committed."""
    rng = random.Random(7)
    (root / "inventory/assets").mkdir(parents=True)
    (root / "inventory/assets/synth-api.json").write_text(
        '{"id": "synth-api", "kind": "service", "name": "Synth API"}\n')
    (root / "synth").mkdir()
    (root / "synth/README.md").write_text("# Synth\n")
    tickets = root / "ktlo/2026"
    tickets.mkdir(parents=True)
    for i in range(records):
        def words() -> str:
            return " ".join(rng.choice(WORDS) for _ in range(rng.randint(20, 55)))
        title = " ".join(rng.choice(WORDS) for _ in range(4)).capitalize()
        (tickets / f"syn-{i}.md").write_text(
            f"---\nticket: SYN-{i}\ntitle: {title}\nassets: [synth-api]\n"
            f"status: {'in-progress' if i % 10 == 0 else 'done'}\npromoted_to: synth\n"
            f"created: 2026-01-01\nupdated: 2026-01-01\n---\n\n# SYN-{i}: {title}\n\n"
            f"## Symptom\n\n{words()}\n\n## Change\n\n{words()}\n\n## Outcome\n\n{words()}\n")
    env = dict(os.environ, **GIT_ENV)
    for args in (["init", "-q", "-b", "main"], ["add", "-A"], ["commit", "-q", "-m", "generated"]):
        subprocess.run(["git", "-C", str(root), *args], check=True, env=env)


def generate_runs(root: Path, files: int = 2240, bytes_per_file: int = 8192) -> int:
    """A seeded KB with `files` markdown files under `runs/` (#945), committed.
    Returns total text bytes written."""
    rng = random.Random(42)
    (root / "inventory/assets").mkdir(parents=True)
    (root / "inventory/assets/synth-api.json").write_text(
        '{"id": "synth-api", "kind": "service", "name": "Synth API"}\n')
    (root / "synth").mkdir()
    (root / "synth/README.md").write_text("# Synth\n")
    vocab = [
        "".join(rng.choice("abcdefghijklmnopqrstuvwxyz") for _ in range(7))
        + (f"-{i % 97}" if i % 10 == 0 else "")
        for i in range(3000)
    ]
    total = 0
    for i in range(files):
        run_dir = root / f"runs/run-{i // 56:04d}"
        run_dir.mkdir(parents=True, exist_ok=True)
        lines = [f"# Run note {i}", "", "## Summary", ""]
        size = sum(len(line) + 1 for line in lines)
        while size < bytes_per_file:
            line = " ".join(rng.choice(vocab) for _ in range(12))
            lines.append(line)
            size += len(line) + 1
        text = "\n".join(lines) + "\n"
        total += len(text)
        (run_dir / f"note-{i:04d}.md").write_text(text)
    env = dict(os.environ, **GIT_ENV)
    for args in (["init", "-q", "-b", "main"], ["add", "-A"], ["commit", "-q", "-m", "runs"]):
        subprocess.run(["git", "-C", str(root), *args], check=True, env=env)
    return total


def timed(args: list[str], stdin: str | None, env: dict[str, str], cwd: Path) -> float:
    """Milliseconds of one call, process start included. Exit 0 and 2 are answers."""
    start = time.perf_counter()
    done = subprocess.run(args, input=stdin, text=True, env=env, cwd=cwd,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, check=False)
    elapsed = (time.perf_counter() - start) * 1000.0
    if done.returncode not in (0, 2):
        raise SystemExit(f"kb_timing: {' '.join(args)} exited {done.returncode}: {done.stderr.strip()}")
    return elapsed


def summary(samples: list[float]) -> dict[str, float]:
    ordered = sorted(samples)
    p95 = ordered[min(len(ordered) - 1, round(0.95 * (len(ordered) - 1)))]
    return {"median": round(statistics.median(ordered), 1), "p95": round(p95, 1), "calls": len(ordered)}


def drop_index(root: Path) -> None:
    for index in (root / ".git/writfold").glob("kb-index-*.sqlite*"):
        index.unlink()


def measure(binary: str, root: Path, calls: int) -> dict[str, dict[str, float]]:
    env = dict(os.environ, WRITFOLD_KB=str(root), **GIT_ENV)
    env.pop("CLAUDE_ENV_FILE", None)
    rows: dict[str, dict[str, float]] = {}
    for name, query in QUERIES.items():
        args = [binary, "kb", "find", query, "--json"]
        timed(args, None, env, root)
        rows[name] = summary([timed(args, None, env, root) for _ in range(calls)])
    hook = [binary, "kb", "hook", "session-start"]
    # From inside the project's directory, so the brief is the project's.
    event = json.dumps({"cwd": str(root / "synth"), "source": "startup", "session_id": "kb-timing"})
    timed(hook, event, env, root)
    rows["session-start warm"] = summary([timed(hook, event, env, root) for _ in range(calls)])
    cold = []
    for _ in range(max(3, calls // 6)):
        drop_index(root)
        cold.append(timed(hook, event, env, root))
    rows["session-start cold"] = summary(cold)
    return rows


def measure_runs(binary: str, root: Path, calls: int = 3) -> dict[str, float]:
    """Measure full index rebuild on the #945 runs/ fixture."""
    env = dict(os.environ, WRITFOLD_KB=str(root), **GIT_ENV)
    env.pop("CLAUDE_ENV_FILE", None)
    args = [binary, "kb", "index", "rebuild"]
    samples = []
    for _ in range(max(1, calls)):
        drop_index(root)
        samples.append(timed(args, None, env, root))
    return summary(samples)


def judge(rows: dict[str, dict[str, float]], budget: dict[str, float]) -> list[str]:
    """One line per budgeted row past its budget; empty when all hold."""
    return [f"{name}: median {rows[name]['median']} ms is past the budget of {limit} ms"
            for name, limit in budget.items() if name in rows and rows[name]["median"] > limit]


def report(rows: dict[str, dict[str, float]], budget: dict[str, float]) -> None:
    for name, row in rows.items():
        limit = budget.get(name)
        said = f"mark {limit:g} ms" if limit is not None else "reported only"
        print(f"{name:<22} median {row['median']:>7} ms  p95 {row['p95']:>7} ms  "
              f"({row['calls']} calls; {said})")


def run(binary: str, records: int, calls: int, out: str | None) -> int:
    version = subprocess.run([binary, "--version"], text=True, capture_output=True, check=True).stdout.strip()
    with tempfile.TemporaryDirectory(prefix="kb-timing-") as scratch:
        root = Path(scratch) / "kb"
        generate(root, records)
        rows = measure(binary, root, calls)
        runs_root = Path(scratch) / "runs-kb"
        generate_runs(runs_root)
        rows["index-build runs"] = measure_runs(binary, runs_root, min(3, max(1, calls // 6)))
    print(f"{version}; {records} tickets; host {os.uname().nodename}")
    report(rows, BUDGET_MS)
    if out:
        Path(out).write_text(json.dumps({"version": version, "records": records, "rows": rows,
                                         "budget": BUDGET_MS}, indent=2) + "\n")
    return verdict(judge(rows, BUDGET_MS), kb_counts.check(binary, generate, GIT_ENV))


def verdict(slow: list[str], counted: int) -> int:
    """The exit of the command: a late median is said, a count past its budget fails."""
    for line in slow:
        print(f"kb_timing: note, not a failure: {line}", file=sys.stderr)
    return counted


def self_test() -> int:
    """A stand-in that sleeps S ms per call: a planted slow path is named and fails nothing;
    planted traces show what does fail."""
    kb_counts.self_test()
    if verdict(["slow"], 0) != 0 or verdict([], 1) != 1:
        print("kb_timing self-test: the exit does not follow the counts alone", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="kb-timing-self-") as scratch:
        root = Path(scratch) / "kb"
        generate(root, 5)
        fake = Path(scratch) / "fake"
        fake.write_text('#!/bin/sh\ncat >/dev/null 2>&1 <&0 & sleep "$KB_TIMING_SLEEP"\n'
                        'case "$1" in --version) echo "stand-in";; esac\nexit 0\n')
        fake.chmod(0o755)
        budget = {name: 120.0 for name in BUDGET_MS}
        verdicts = {}
        for sleep in ("0.01", "0.2"):
            os.environ["KB_TIMING_SLEEP"] = sleep
            verdicts[sleep] = judge(measure(str(fake), root, 3), budget)
    if verdicts["0.01"]:
        print(f"kb_timing self-test: a fast stand-in was named: {verdicts['0.01']}", file=sys.stderr)
        return 1
    if len(verdicts["0.2"]) != len(budget):
        print(f"kb_timing self-test: a slow stand-in was not named on every row: {verdicts['0.2']}",
              file=sys.stderr)
        return 1
    print("kb_timing self-test: a 200 ms stand-in is named on every marked row and fails nothing; a 10 ms one is not named")
    return 0


def main(argv: list[str]) -> int:
    if argv == ["--self-test"]:
        return self_test()
    if not argv or argv[0].startswith("-"):
        raise SystemExit(__doc__)
    binary, records, calls, out = argv[0], 3000, 30, None
    rest = argv[1:]
    while rest:
        flag, value, rest = rest[0], rest[1] if len(rest) > 1 else None, rest[2:]
        if value is None:
            raise SystemExit(__doc__)
        if flag == "--records":
            records = int(value)
        elif flag == "--calls":
            calls = int(value)
        elif flag == "--json":
            out = value
        else:
            raise SystemExit(__doc__)
    return run(binary, records, calls, out)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
