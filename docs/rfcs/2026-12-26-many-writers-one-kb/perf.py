#!/usr/bin/env python3
"""A baseline of the hot paths on generated KBs, counted first and timed second.

    python3 perf.py BINARY SIZE...      SIZE: small | 3000 | 20000 | 50000

small: 30 tickets. 3000: 3,000 tickets (the generator of scripts/kb_timing.py).
20000 and 50000: 3,000 tickets and as many closed runs of 30 files each as make
that many files. Throwaway repositories under BASE; no real data.
"""
import json
import os
import re
import shutil
import statistics
import tempfile
import subprocess
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, os.environ.get("WRITFOLD_SCRIPTS", str(Path(__file__).resolve().parents[3] / "scripts")))
import kb_timing  # noqa: E402

BASE = Path(os.environ.get("PERF_BASE") or tempfile.mkdtemp(prefix="writfold-perf-"))
CORES = os.environ.get("CORES", "0-3")
ENV = dict(os.environ, HOME=str(BASE / "home"), GIT_CONFIG_GLOBAL=str(BASE / "home/gitconfig"),
           GIT_CONFIG_NOSYSTEM="1", GIT_TERMINAL_PROMPT="0")
for k in ("WRITFOLD_KB", "WRITFOLD_SESSION", "CLAUDE_PROJECT_DIR", "CLAUDE_ENV_FILE"):
    ENV.pop(k, None)
GATE = ('schema = "writfold-gate/1"\nid = "ok"\nversion = 1\nclass = "mechanical"\nargv = ["true"]\n'
        'workdir = "."\ntimeout_seconds = 10\nscope = ["synth/**"]\ndescription = "always passes"\n')
PLAN = ('schema = "writfold-plan/1"\nname = "work"\ndescription = "implement, check, wrap"\n'
        'steps = [\n  "implement:",\n  "check: ok",\n  "wrap:",\n]\n')


def run(args, cwd, env=None, stdin=None, check=False):
    return subprocess.run(["taskset", "-c", CORES, "nice", *args], cwd=cwd, env=env or ENV, input=stdin,
                          capture_output=True, text=True, check=check)


def ms(args, cwd, env=None, stdin=None):
    t = time.perf_counter()
    p = run(args, cwd, env, stdin)
    return (time.perf_counter() - t) * 1000.0, p


def med(args, cwd, n=5, env=None, stdin=None, before=None):
    out = []
    for _ in range(n):
        if before:
            before()
        out.append(ms(args, cwd, env, stdin)[0])
    return statistics.median(out)


def counts(args, cwd, env=None, stdin=None):
    """Git starts, files opened, syncs of one call (strace)."""
    trace = BASE / "trace.txt"
    run(["strace", "-f", "-qq", "-e", "trace=execve,openat,fsync,fdatasync", "-o", str(trace), *args], cwd, env, stdin)
    ex = op = sy = 0
    for line in trace.read_text(errors="replace").splitlines():
        m = re.match(r"\d+\s+(\w+)\(.*\)\s+= (-?\d+)", line)
        if not m:
            continue
        c, r = m.group(1), int(m.group(2))
        ex += c == "execve" and r == 0
        op += c == "openat" and r >= 0
        sy += c in ("fsync", "fdatasync")
    return ex - 1, op, sy


def session(name):
    return dict(ENV, WRITFOLD_SESSION=name)


def template_run(binary, root):
    """One closed run of 30 files, made by the binary."""
    e = session("gen")
    kb = [binary, "kb"]
    p = run(kb + ["checkpoint", "--new-run", "--project", "synth", "--task", "a generated run", "--note", "start"],
            root, e, check=True)
    rid = re.search(r"runs/(run-[0-9TZ]+-[0-9a-f]+)", p.stdout).group(1)
    run(kb + ["plan", "set", "work"], root, e, check=True)
    for i in range(9):
        run(kb + ["checkpoint", "--note", f"note {i} " + "ledger flush " * 20], root, e, check=True)
    for i in range(13):
        run(kb + ["gate", "run", "ok"], root, e)
    for i in range(9):
        run(kb + ["observe", "--source", "web", "--locator", f"https://example.invalid/{i}", "--status", "ok",
                  "--note", "seen"], root, e, check=True)
    run(kb + ["plan", "advance"], root, e)
    run(kb + ["plan", "advance"], root, e)
    run(kb + ["status", rid, "--set", "closed", "--incomplete", "--note", "generated"], root, e, check=True)
    return rid


def build(binary, size):
    root = BASE / f"kb-{size}"
    if root.exists():
        shutil.rmtree(root)
    root.mkdir(parents=True)
    tickets = 30 if size == "small" else 3000
    kb_timing.generate(root, tickets)
    (root / ".writfold/gates").mkdir(parents=True)
    (root / ".writfold/plans").mkdir(parents=True)
    (root / ".writfold/gates/ok.toml").write_text(GATE)
    (root / ".writfold/plans/work.toml").write_text(PLAN)
    run(["git", "add", "-A"], root, check=True)
    run(["git", "commit", "-qm", "definitions"], root, check=True)
    rid = template_run(binary, root)
    src = root / "runs" / rid
    per = sum(1 for _ in src.rglob("*") if _.is_file())
    total = int(size) if size.isdigit() else 0
    copies = max(0, (total - tickets) // per - 1) if total > tickets else 0
    texts = {p: p.read_bytes() for p in src.rglob("*") if p.is_file()}
    for i in range(copies):
        nid = f"run-2026{1 + i % 12:02d}{1 + i % 28:02d}T{i % 24:02d}{i % 60:02d}00Z-{i:06x}"
        for p, data in texts.items():
            q = root / "runs" / nid / p.relative_to(src)
            q.parent.mkdir(parents=True, exist_ok=True)
            q.write_bytes(data.replace(rid.encode(), nid.encode()))
    run(["git", "add", "-A"], root, check=True)
    run(["git", "commit", "-qm", "runs"], root, check=True)
    files = int(run(["sh", "-c", "git ls-files | wc -l"], root).stdout)
    return root, files, per, copies + 1


def drop_index(root):
    for index in (root / ".git/writfold").glob("kb-index-*"):
        if index.is_file():
            index.unlink()


def measure(binary, size):
    root, files, per, runs = build(binary, size)
    kb = [binary, "kb"]
    e = session("perf")
    rows = {}
    event = json.dumps({"cwd": str(root / "synth"), "source": "startup", "session_id": "perf"})
    tool = json.dumps({"cwd": str(root / "synth"), "session_id": "perf", "hook_event_name": "PreToolUse",
                       "tool_name": "Bash", "tool_input": {"command": "ls"}})
    stop = json.dumps({"cwd": str(root / "synth"), "session_id": "perf", "hook_event_name": "Stop"})
    p = run(kb + ["checkpoint", "--new-run", "--project", "synth", "--task", "perf", "--note", "start"], root, e, check=True)
    run(kb + ["plan", "set", "work"], root, e)
    run(["git", "add", "-A"], root)
    run(["git", "commit", "-qm", "perf run"], root)
    n = [0]

    def note():
        n[0] += 1
        return kb + ["checkpoint", "--note", f"perf note {n[0]}"]

    cases = [
        ("index cold (brief after the index is deleted)", kb + ["brief"], None, lambda: drop_index(root), 3),
        ("brief, index warm", kb + ["brief"], None, None, 5),
        ("find, a short phrase", kb + ["find", "ledger flush", "--json"], None, None, 5),
        ("plan status", kb + ["plan", "status"], None, None, 5),
        ("hook session-start", kb + ["hook", "session-start"], event, None, 5),
        ("hook pre-tool-use, no rule", kb + ["hook", "pre-tool-use"], tool, None, 5),
        ("hook stop", kb + ["hook", "stop"], stop, None, 5),
        ("gate run (a receipt written)", kb + ["gate", "run", "ok"], None, None, 5),
        ("git status", ["git", "status", "--porcelain"], None, None, 5),
    ]
    for name, args, stdin, before, calls in cases:
        if before is None:
            ms(args, root, e, stdin)
        t = med(args, root, calls, e, stdin, before)
        if before:
            before()
        c = counts(args, root, e, stdin)
        rows[name] = (t, c)
    # a checkpoint: every call a new note
    ms(note(), root, e)
    t = statistics.median([ms(note(), root, e)[0] for _ in range(5)])
    rows["checkpoint (an entry written)"] = (t, counts(note(), root, e))
    # what slice one adds: a commit of exactly the paths written
    def commit():
        run(note(), root, e)
        st = run(["git", "status", "--porcelain", "-uall", "-z"], root).stdout
        paths = [x[3:] for x in st.split("\0") if x]
        t0 = time.perf_counter()
        run(["git", "add", "--", *paths], root)
        run(["git", "-c", "core.hooksPath=/dev/null", "commit", "-q", "--only", "-m", "kb: checkpoint", "--", *paths], root)
        return (time.perf_counter() - t0) * 1000.0
    commit()
    rows["git add and commit of a write's paths"] = (statistics.median([commit() for _ in range(5)]), (2, 0, 0))
    # a clone and its checkout
    clone = BASE / f"clone-{size}"
    shutil.rmtree(clone, ignore_errors=True)
    t, _ = ms(["git", "clone", "-q", f"file://{root}", str(clone)], BASE)
    rows["git clone (local) with checkout"] = (t, (1, 0, 0))
    pack = run(["sh", "-c", "git count-objects -v | grep -E 'count|size-pack|in-pack' | tr '\\n' ' '"], root).stdout
    shutil.rmtree(clone, ignore_errors=True)
    # writers side by side: a checkpoint and a gate run each, four rounds
    side = {}
    for w in (1, 5, 10):
        got = {"checkpoint": [], "gate run": []}
        lock = threading.Lock()

        def work(i):
            env = session(f"w{i}")
            p = run(kb + ["checkpoint", "--new-run", "--project", "synth", "--task", f"w{i}", "--note", "start"], root, env)
            for r in range(4):
                a, _ = ms(kb + ["checkpoint", "--note", f"w{i} round {r}"], root, env)
                b, _ = ms(kb + ["gate", "run", "ok"], root, env)
                with lock:
                    got["checkpoint"].append(a)
                    got["gate run"].append(b)
        ts = [threading.Thread(target=work, args=(i,)) for i in range(w)]
        [t.start() for t in ts]
        [t.join() for t in ts]
        side[w] = {k: (statistics.median(v), max(v)) for k, v in got.items()}
    print(f"\n=== {size}: {files} files in Git, {runs} runs of {per} files; {pack.strip()}")
    print(f"{'':46} {'ms':>8} {'git':>4} {'opens':>6} {'syncs':>5}")
    for name, (t, c) in rows.items():
        print(f"{name:46} {t:8.0f} {c[0]:4} {c[1]:6} {c[2]:5}")
    for w, d in side.items():
        print(f"{w:2} writers: checkpoint median {d['checkpoint'][0]:.0f} max {d['checkpoint'][1]:.0f} ms; "
              f"gate run median {d['gate run'][0]:.0f} max {d['gate run'][1]:.0f} ms")
    shutil.rmtree(root, ignore_errors=True)


def main():
    binary = sys.argv[1]
    (BASE / "home").mkdir(parents=True, exist_ok=True)
    for a in (["user.name", "agent"], ["user.email", "agent@example.invalid"], ["init.defaultBranch", "main"]):
        run(["git", "config", "--global", *a], BASE)
    for size in sys.argv[2:]:
        measure(binary, size)


if __name__ == "__main__":
    main()
