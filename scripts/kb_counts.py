#!/usr/bin/env python3
"""The work of the KB commands, counted against a budget file (#1373).

    python3 scripts/kb_counts.py BINARY [--write]

Each row of `scripts/kb_budget.json` is one command on the generated KB of
`scripts/kb_timing.py`. It runs under `strace`, which counts two things that
do not move with the load of the host:

- `processes`: programs the command started (for a KB read, Git);
- `pages`: 4 KiB pages it read from its derived index.

A row above its budget fails, and so does a row the budget does not name or
a budget row that was not measured. `--write` records the new budget from
what was measured: the processes as they are, the pages with 2% (and at least
2 pages) above, since a value stored in the index may take a byte more on
another day. Commit that change with the reason for it; a row whose processes
rise gets a line under `reasons` in the budget file, which `--write` keeps.
Nothing in the binary is changed or asked to report on itself.
"""
from __future__ import annotations

import collections
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

BUDGET = Path(__file__).resolve().parent / "kb_budget.json"
PAGE = 4096
# The index holds the paths of the KB, so the pages read move with their
# length: the generated KB is under one fixed folder, whatever TMPDIR says.
UNDER = "/tmp"
COUNTED = ("processes", "pages")
# The row whose command is the first of a new work tree (#1357): it takes the
# index of the tree beside it over, and reads of the copy only what a refresh and
# a brief ask.
FIRST = "brief, a new work tree"
# For that row alone the KB gets files that name record IDs, so that an index of
# SQLite over those names is larger than its page cache of 2 MiB: a check of the
# copy that looks each row up in it then reads a page for nearly every row, as
# `integrity_check` did before #1533.
NAMING_FILES, NAMES_EACH = 40, 7500
# `-ff` writes one file for each process, so no line is split between two.
STRACE = ["strace", "-ff", "--seccomp-bpf", "-y", "-qq", "-s", "64", "-e", "trace=execve,execveat,read,pread64",
          "-e", "signal=none"]
STARTED = re.compile(r"^execve(?:at)?\(.*?\[(.*)\].*\) += 0$")
READ = re.compile(r"^(?:read|pread64)\(\d+<[^>]*/(?:kb-index-[^/>]*\.sqlite(?:-wal)?|\.kb-tmp-sibling-[^/>]*\.tmp)>.* = (\d+)$")

RULE = """schema = "writfold-guard-rule/1"
id = "push"
event = "pre-tool-use"
commands = ["git push"]
require = ["run.current"]
action = "deny"
"""


def program(argv: str) -> str:
    """`git status` of an argument list as strace prints it; the program's name otherwise."""
    words = re.findall(r'"((?:[^"\\]|\\.)*)"', argv)
    if not words:
        return "?"
    if "--git-dir" not in words:
        return Path(words[0]).name
    rest = iter(words[1:])
    for word in rest:
        if word in ("--git-dir", "--work-tree", "-c", "-C"):
            next(rest, None)
        elif not word.startswith("-"):
            return f"git {word}"
    return "git"


def parse(traces: list[str]) -> dict:
    """The counts of one traced command: a text of `strace -ff` for each process."""
    started: list[str] = []
    pages = 0
    for trace in traces:
        for line in trace.splitlines():
            if found := STARTED.match(line):
                started.append(found[1])
            elif found := READ.match(line):
                pages += int(found[1]) // PAGE
    if not started:
        raise SystemExit("kb_counts: the trace shows no program started; is strace working here?")
    # One of them is the command itself: the first `execve` of the traced process.
    programs = collections.Counter(program(argv) for argv in started if '"--git-dir"' in argv)
    others = [program(argv) for argv in started if '"--git-dir"' not in argv]
    programs.update(others[1:])
    return {"processes": sum(programs.values()), "pages": pages, "programs": dict(sorted(programs.items()))}


def count(args: list[str], stdin: str | None, env: dict[str, str], cwd: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="kb-counts-") as scratch:
        done = subprocess.run([*STRACE, "-o", f"{scratch}/t", *args], input=stdin, text=True, env=env, cwd=cwd,
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, check=False)
        # 0 and 2 are answers; 2 is also a guard's refusal.
        if done.returncode not in (0, 2):
            raise SystemExit(f"kb_counts: {' '.join(args)} exited {done.returncode}: {done.stderr.strip()}")
        return parse([path.read_text(errors="replace") for path in Path(scratch).iterdir()])


def rows(binary: str, root: Path, env: dict[str, str]) -> list[tuple[str, list[str], str | None, Path]]:
    """What is measured: the name, the arguments, the standard input, the folder."""
    kb = [binary, "kb"]
    project = root / "synth"

    def event(name: str, **more: object) -> str:
        return json.dumps({"cwd": str(project), "session_id": "kb-counts", "hook_event_name": name, **more})

    def call(command: str) -> str:
        return event("PreToolUse", tool_name="Bash", tool_input={"command": command})

    return [
        ("find exact-id", [*kb, "find", "SYN-1234"], None, root),
        ("find found", [*kb, "find", "ledger flush"], None, root),
        ("find long-phrase", [*kb, "find", "restore lost information after disaster"], None, root),
        ("find miss", [*kb, "find", "zzqx unmatched phrase"], None, root),
        ("why", [*kb, "why", "synth-api"], None, root),
        ("brief", [*kb, "brief"], None, project),
        ("context", [*kb, "context", "SYN-1234"], None, root),
        ("plan status", [*kb, "plan", "status"], None, project),
        ("gate status", [*kb, "gate", "status"], None, project),
        ("guard status", [*kb, "guard", "status"], None, project),
        ("session-start", [*kb, "hook", "session-start"], event("SessionStart", source="startup"), project),
        ("guard hook, a rule matches", [*kb, "hook", "pre-tool-use"], call("git push"), project),
        ("guard hook, no rule matches", [*kb, "hook", "pre-tool-use"], call("ls"), project),
    ]


def prepare(binary: str, root: Path, env: dict[str, str]) -> None:
    """A guard rule and an open run, committed, so the status commands answer."""
    rule = root / ".writfold/guards/push.toml"
    rule.parent.mkdir(parents=True)
    rule.write_text(RULE)
    opened = subprocess.run([binary, "kb", "checkpoint", "--new-run", "--project", "synth", "--task", "counted",
                             "--note", "measured"], env=env, cwd=root / "synth", text=True,
                            capture_output=True, check=False)
    if opened.returncode != 0:
        raise SystemExit(f"kb_counts: no run was opened: {opened.stderr.strip()}")
    for args in (["add", "-A"], ["commit", "-q", "-m", "a run and a rule"]):
        subprocess.run(["git", "-C", str(root), *args], check=True, env=env)


def name_ids(root: Path, env: dict[str, str]) -> None:
    """Files of record IDs, no two alike and spread over the files, committed."""
    folder = root / "synth" / "names"
    folder.mkdir(parents=True)
    total = NAMING_FILES * NAMES_EACH
    for number in range(NAMING_FILES):
        # A step through all the names that shares no factor with their count.
        ids = (f"ZZ-{(number + NAMING_FILES * at) * 7919 % total + 100000}" for at in range(NAMES_EACH))
        (folder / f"{number:02}.md").write_text("# Names\n\n" + "".join(f"See {one}.\n" for one in ids))
    for args in (["add", "-A"], ["commit", "-q", "-m", "names"]):
        subprocess.run(["git", "-C", str(root), *args], check=True, env=env)


def writes(binary: str, root: Path, env: dict[str, str]) -> dict[str, dict]:
    """The writing verbs the harness's `kb` tool offers (#1713), each the second
    of its kind, so it pays one index refresh for one written record."""
    (root / "synth" / "report.md").write_text("A short report.\n")
    decision = ["--target-source", "synth/report.md", "--title"]
    lines = [
        ("record decision", lambda n: ["record", "decision", *decision, f"counted decision {n}"]),
        ("propose decision", lambda n: ["propose", "decision", *decision, f"counted proposal {n}"]),
        ("deliver prepare", lambda n: ["deliver", "prepare", "--mode", "pr-comment", "--from", "report.md"]),
    ]
    measured = {}
    for name, line in lines:
        count([binary, "kb", *line(1)], None, env, root / "synth")
        time.sleep(1.1)
        measured[name] = count([binary, "kb", *line(2)], None, env, root / "synth")
    # The same write in a KB that commits what it writes (#1724): what it
    # starts more is the commit.
    (root / ".writfold/kb.toml").write_text('schema = "writfold-kb/1"\ncommit = "each-write"\n')
    for args in (["add", "-A"], ["commit", "-q", "-m", "committing"]):
        subprocess.run(["git", "-C", str(root), *args], check=True, env=env)
    time.sleep(1.1)
    name, line = lines[0]
    count([binary, "kb", *line(3)], None, env, root / "synth")
    time.sleep(1.1)
    measured[f"{name}, committing"] = count([binary, "kb", *line(4)], None, env, root / "synth")
    return measured


def measure(binary: str, records: int, generate, git_env: dict[str, str]) -> dict[str, dict]:
    if not shutil.which("strace"):
        raise SystemExit("kb_counts: strace is not installed, so nothing was counted")
    binary = str(Path(binary).resolve())
    with tempfile.TemporaryDirectory(prefix="kb-counted-", dir=UNDER) as scratch:
        root = Path(scratch).resolve() / "kb"
        generate(root, records)
        env = dict(os.environ, WRITFOLD_KB=str(root), **git_env)
        env.pop("CLAUDE_ENV_FILE", None)
        env.pop("WRITFOLD_SESSION", None)
        prepare(binary, root, env)
        # A file written in the same tick as the index is read again; let the tick pass.
        time.sleep(1.1)
        measured = {}
        for name, args, stdin, cwd in rows(binary, root, env):
            # Once unmeasured, so the index is current and what is cached is cached.
            count(args, stdin, env, cwd)
            measured[name] = count(args, stdin, env, cwd)
        # Once only: the next command of this tree has its index.
        name_ids(root, env)
        time.sleep(1.1)
        count([binary, "kb", "brief"], None, env, root / "synth")
        other = root.parent / "wt"
        subprocess.run(["git", "-C", str(root), "worktree", "add", "-q", "-b", "counted", str(other)],
                       check=True, env=env)
        here = dict(env, WRITFOLD_KB=str(other))
        measured[FIRST] = count([binary, "kb", "brief"], None, here, other / "synth")
        # Last: they change the KB the rows above read.
        measured.update(writes(binary, root, env))
    return measured


def judge(measured: dict[str, dict], budget: dict[str, dict]) -> list[str]:
    """One line for each way the counts are not within the budget; empty when they are."""
    past = [f"{name}: measured and not in the budget" for name in measured if name not in budget]
    past += [f"{name}: in the budget and not measured" for name in budget if name not in measured]
    for name, row in measured.items():
        for what in COUNTED:
            if name in budget and row[what] > budget[name][what]:
                past.append(f"{name}: {row[what]} {what} is past the budget of {budget[name][what]} "
                            f"(programs: {row['programs']})")
    return past


def report(measured: dict[str, dict], budget: dict[str, dict]) -> None:
    for name, row in measured.items():
        limit = budget.get(name, {})
        print(f"{name:<28} processes {row['processes']:>3} of {limit.get('processes', '-'):>3}  "
              f"pages {row['pages']:>7} of {limit.get('pages', '-'):>7}")


def allowed(row: dict) -> dict:
    """The budget recorded for a measured row."""
    return {"processes": row["processes"], "pages": row["pages"] + (row["pages"] and max(2, row["pages"] // 50))}


def check(binary: str, generate, git_env: dict[str, str], write: bool = False) -> int:
    held = json.loads(BUDGET.read_text()) if BUDGET.is_file() else {"records": 3000, "rows": {}}
    measured = measure(binary, held["records"], generate, git_env)
    if write:
        held["rows"] = {name: allowed(row) for name, row in measured.items()}
        BUDGET.write_text(json.dumps(held, indent=2) + "\n")
    report(measured, held["rows"])
    past = judge(measured, held["rows"])
    for line in past:
        print(f"kb_counts: {line}", file=sys.stderr)
    return 1 if past else 0


def self_test() -> None:
    """Planted traces: the counts are read from them, and a second `git status` fails its row."""
    git = 'execve("/proc/7/fd/4", ["/proc/7/fd/4", "--git-dir", "/k/.git", "-c", "a=b", "status", "-z"], 0x1 /* 3 vars */) = 0'
    index = "/k/.git/writfold/kb-index-0-1.sqlite"
    command = "\n".join([
        'execve("/x/writfold", ["/x/writfold", "kb", "brief"], 0x1 /* 9 vars */) = 0',
        f'pread64(5<{index}>, "SQLite"..., 8192, 0) = 8192',
        f'pread64(5<{index}>, "\\0\\0"..., 16, 24) = 16',
        'read(3</usr/bin/git>, "\\177ELF"..., 65536) = 65536',
    ])
    missed = 'execve("/bin/git", ["git", "gc"], 0x1 /* 3 vars */) = -1 ENOENT (No such file or directory)'
    once = parse([command, git, missed])
    if once != {"processes": 1, "pages": 2, "programs": {"git status": 1}}:
        raise SystemExit(f"kb_counts self-test: the planted trace was read as {once}")
    budget = {"brief": {"processes": once["processes"], "pages": once["pages"]}}
    if judge({"brief": once}, budget):
        raise SystemExit("kb_counts self-test: a row at its budget was refused")
    past = judge({"brief": parse([command, git, git])}, budget)
    if len(past) != 1 or not past[0].startswith("brief: 2 processes is past the budget of 1"):
        raise SystemExit(f"kb_counts self-test: a planted second git status gave {past}")
    if not judge({}, budget) or not judge({"brief": once}, {}):
        raise SystemExit("kb_counts self-test: a row missing on one side was accepted")
    if [allowed({"processes": 1, "pages": pages}) for pages in (0, 14, 1000)] != [
            {"processes": 1, "pages": held} for held in (0, 16, 1020)]:
        raise SystemExit("kb_counts self-test: the recorded budget is not the counts and the margin of the pages")
    print("kb_counts self-test: a planted second git status in brief is refused by name")


def main(argv: list[str]) -> int:
    import kb_timing

    write = "--write" in argv
    rest = [word for word in argv if word != "--write"]
    if len(rest) != 1 or rest[0].startswith("-"):
        raise SystemExit(__doc__)
    return check(rest[0], kb_timing.generate, kb_timing.GIT_ENV, write)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
