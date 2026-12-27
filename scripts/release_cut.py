"""`scripts/release cut VERSION`: the release in one resumable command, with a
timing table per step (#368; #366 preflight, #367 order).

Steps, in order (a lane of `side by side` runs in its own thread):

  preflight        every cheap refusal (scripts/release_preflight.py)
  prepare          bump Cargo.toml, Cargo.lock, README, install guide
  release-commit   "release: vX Refs ..."                              -> commit R
  side by side:
    claims         `scripts/release claims` in a detached worktree at R (the
                   gate binds the checkout, so the record is written outside it);
                   at the ship level it stops at a plan of more than 200 mutants,
                   naming the inputs that moved, unless the cut has --many-mutants
    build, then    the musl release build of R, then unit and replay side by
    unit || replay side (both consume that binary; unit leaves proofs/claims.json
                   out, replay checks 1,500 KBs against the model, #1670, #1890)
  timing           the latency budget, after the others end (load-sensitive)
  claims-commit    "proofs: claims for vX"                             -> commit C
  laws-page        regenerated and committed only if it moved
  quality          the quality gate on C, from main (runs rustfmt + tauten-check)
  kb-commit        the receipts committed in the KB repository
  gates-commit     an empty commit with the first lines of `writfold kb gate lines`
  publish          tag C, GitHub pre-release, download verified   (not with --no-push)
  push             `git push origin main`, never forced            (not with --no-push)
  site             with a python that imports PIL                  (not with --no-push)
  close            the milestone                                    (not with --no-push)

A failed lane stops the others (#386): each command a step runs is the
leader of its own process group, and every container a lane starts carries
the label `writfold.release.cut=<pid>.<lane>` (scripts/release build and
scripts/writfold_gate.py add WRITFOLD_RELEASE_LABEL to their `docker run`);
when a step of one lane fails, the commands of the other lanes get SIGINT,
then SIGTERM, then SIGKILL, as a group, their labelled containers are
removed, the interrupted steps are recorded `stopped`, and the cut exits 1.

The gates are run and read by the release build of the commit they gate
(#367): its own build, or that of an ancestor whose tree differs from it
only in proofs/claims.json (the same binary); a gate step with neither
builds it first. A build of another commit never judges a gate.

Resume: each step first asks whether its result is already there (a commit
with its subject, a build for R, a receipt the product's `gate status` calls
satisfied, a pushed ref); if so it is skipped and says why. Every result is
keyed by commit, so a fix commit in between repeats the steps whose inputs
moved. The table of every step (start, end, seconds, outcome, commit, log) is
kept in ~/.cache/writfold-release/cut-vX/steps.json; `scripts/release status`
prints it.
"""
from __future__ import annotations

import contextlib
from dataclasses import dataclass, field
import datetime
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import threading
import time
from typing import Callable

PREPARED = {"Cargo.toml", "Cargo.lock", "README.md", "docs/guide/install.md"}


def prepared(path: str) -> bool:
    """A file `release prepare` may change: the fixed set, or a guide page
    (every `docs/guide/*.md` but the release notes names the version)."""
    return path in PREPARED or (
        path.startswith("docs/guide/") and path.endswith(".md") and path.count("/") == 2
        and path != "docs/guide/changes.md")
GENERATED = ["docs/writfold/laws.md", "docs/writfold/entities.md", "docs/guide/assurance.md"]
KB = Path(os.environ.get("WRITFOLD_KB", str(Path.home() / ".local/share/writfold/kb")))
LABEL = "writfold.release.cut"  # on the containers a lane starts (#386)
LABEL_VAR = "WRITFOLD_RELEASE_LABEL"
BUILD_DEPTH = 5  # first-parent commits a build is looked for across the record


class StepFailed(Exception):
    pass


class StepStopped(StepFailed):
    """The step was stopped because another lane failed."""


@dataclass
class Step:
    name: str
    what: str
    run: Callable[["Cut"], str]
    done: Callable[["Cut"], str | None] = lambda cut: None
    pushes: bool = False  # left out with --no-push


@dataclass
class Lanes:
    """Lanes of steps run side by side; each lane runs its steps in order."""
    name: str
    lanes: list[list[Step]]


# The pure parts, tested in scripts/test_release.py.

def gate_states(status: str) -> dict[str, str]:
    """`gate <id> [<state>] ...` rows of `writfold kb gate status`."""
    return {m.group(1): m.group(2) for m in re.finditer(r"^gate (\S+) \[([\w-]+)\]", status, re.M)}


def unmet(states: dict[str, str], gates=("quality", "unit")) -> list[str]:
    """`<gate>: <state>` for each release gate that is not satisfied."""
    return [f"{g}: {states.get(g, 'absent')}" for g in gates if states.get(g) != "satisfied"]


def subject_commit(log: str, prefix: str) -> str | None:
    """The newest commit in `log` (`<sha> <subject>` lines, newest first) whose
    subject is `prefix` followed by a space, `(`, or the end."""
    for line in log.splitlines():
        sha, _, subject = line.partition(" ")
        if subject == prefix or subject.startswith(prefix + " ") or subject.startswith(prefix + "("):
            return sha
    return None


def gated_commit(message: str) -> str | None:
    """The 12-digit commit a gates commit's `Gates for writfold@<sha>` line names."""
    found = re.search(r"^Gates for \S+@([0-9a-f]{7,40})", message, re.M)
    return found.group(1) if found else None


def only_record_differs(changed: list[str]) -> bool:
    """Two trees whose only difference is the proof record build the same binary."""
    return set(changed) <= {"proofs/claims.json"}


def same_build(root: Path, out: Path, asset: str, commit: str, depth: int = BUILD_DEPTH,
               extras: tuple[str, ...] = ()) -> Path | None:
    """The build directory whose binary is `commit`'s (#367): its own, else
    that of the nearest ancestor (within `depth` first-parent commits) whose
    tree differs from `commit`'s only in proofs/claims.json. None when
    neither is built; a build of any other commit is not `commit`'s."""
    def git(*args: str) -> str:
        done = subprocess.run(["git", *args], cwd=root, capture_output=True, text=True, check=False)
        return done.stdout.strip() if done.returncode == 0 else ""

    def built(directory: Path) -> bool:
        return all((directory / name).is_file() and (directory / f"{name}.sha256").is_file()
                   for name in (asset, *extras))

    full = git("rev-parse", "-q", "--verify", f"{commit}^{{commit}}")
    if not full:
        return None
    if built(out / full[:12]):
        return out / full[:12]
    for back in range(1, depth + 1):
        older = git("rev-parse", "-q", "--verify", f"{full}~{back}")
        if not older:
            return None
        listed = subprocess.run(["git", "diff", "--name-only", older, full], cwd=root,
                                capture_output=True, text=True, check=False)
        if listed.returncode != 0 or not only_record_differs(listed.stdout.split()):
            return None
        if built(out / older[:12]):
            return out / older[:12]
    return None


def seconds(record: dict) -> str:
    s = record.get("seconds")
    if s is None:
        return "-"
    return f"{int(s) // 60}m{int(s) % 60:02d}s" if s >= 60 else f"{s:.0f}s"


def table(records: list[dict]) -> str:
    """The step table: the latest record of each step, in the order first seen."""
    latest: dict[str, dict] = {}
    for record in records:
        latest[record["name"]] = record
    rows = [("step", "outcome", "time", "commit", "started", "note")]
    for r in latest.values():
        rows.append((r["name"], r["outcome"], seconds(r), (r.get("commit") or "")[:12],
                     (r.get("started") or "")[11:19], (r.get("note") or "")[:70]))
    width = [max(len(row[i]) for row in rows) for i in range(5)]
    lines = ["  ".join(c.ljust(width[i]) for i, c in enumerate(row[:5])) + "  " + row[5] for row in rows]
    total = sum(r.get("seconds") or 0 for r in latest.values() if r["outcome"] in ("ran", "failed", "stopped"))
    lines.append(f"steps run: {sum(r['outcome'] == 'ran' for r in latest.values())}, "
                 f"skipped as done: {sum(r['outcome'] == 'skipped' for r in latest.values())}, "
                 f"failed: {sum(r['outcome'] == 'failed' for r in latest.values())}, "
                 f"stopped: {sum(r['outcome'] == 'stopped' for r in latest.values())}; time in steps run {total:.0f} s")
    return "\n".join(line.rstrip() for line in lines)


def markdown_table(records: list[dict]) -> str:
    """The same table for the release notes' footer."""
    latest: dict[str, dict] = {}
    for record in records:
        latest[record["name"]] = record
    out = ["| Step | Outcome | Time |", "|---|---|---|"]
    out += [f"| {r['name']} | {r['outcome']} | {seconds(r)} |" for r in latest.values()]
    return "\n".join(out)


# State and the engine.

def now() -> str:
    return datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds")


def state_dir(out: Path, version: str) -> Path:
    return out / f"cut-v{version}"


def group_alive(pgid: int) -> bool:
    """A process of group `pgid` that is not a zombie (a reaped leader's group
    may still hold an orphan; an unreaped leader is a zombie, not alive)."""
    try:
        os.killpg(pgid, 0)
    except (ProcessLookupError, PermissionError):
        return False
    try:
        entries = [e for e in os.listdir("/proc") if e.isdigit()]
    except OSError:
        return True
    for entry in entries:
        try:
            stat = Path(f"/proc/{entry}/stat").read_text()
        except OSError:
            continue
        fields = stat[stat.rfind(")") + 2:].split()  # state, ppid, pgrp, ...
        if len(fields) > 2 and fields[2] == str(pgid) and fields[0] != "Z":
            return True
    return False


def load(path: Path) -> list[dict]:
    try:
        return json.loads(path.read_text()).get("steps", [])
    except (OSError, ValueError):
        return []


@dataclass
class Cut:
    root: Path
    version: str
    out: Path            # ~/.cache/writfold-release
    asset: str
    site: Path
    extras: tuple[str, ...] = ()   # the other binaries a finished build holds (the crawler, the harness)
    level: str = "ship"
    refs: str = ""
    trailers: list[str] = field(default_factory=list)
    no_push: bool = False
    known: dict[str, str] = field(default_factory=dict)   # group that passed only alone -> its issue
    dry_run: bool = False
    many_mutants: bool = False   # a ship plan above scripts/release's limit of mutants is meant
    kb: Path = KB
    grace: float = 10.0   # seconds between SIGINT, SIGTERM and SIGKILL of a stopped lane
    docker: str = "docker"
    every: float = 60.0   # seconds between looks at the unit gate's progress
    records: list[dict] = field(default_factory=list)
    lock: threading.Lock = field(default_factory=threading.Lock)

    def __post_init__(self) -> None:
        self.dir = state_dir(self.out, self.version)
        self.records = load(self.dir / "steps.json")
        self.where = threading.local()           # .lane: the lane index of a lane thread
        self.running: dict[int, set[subprocess.Popen]] = {}
        self.lanes = 0
        self.halt = threading.Event()            # set when a lane failed
        self.halted_by: int | None = None        # that lane; -1 for an interrupt

    # Recording.

    def save(self) -> None:
        with self.lock:
            self.dir.mkdir(parents=True, exist_ok=True)
            tmp = self.dir / "steps.json.tmp"
            tmp.write_text(json.dumps({"version": self.version, "steps": self.records}, indent=2) + "\n")
            tmp.replace(self.dir / "steps.json")

    def record(self, entry: dict) -> None:
        with self.lock:
            self.records.append(entry)
        self.save()

    def say(self, text: str) -> None:
        print(f"release: cut: {text}", flush=True)

    # Commands.

    def log(self, step: str) -> Path:
        return self.dir / "logs" / f"{step}.log"

    def lane_index(self) -> int | None:
        return getattr(self.where, "lane", None)

    def label(self, lane: int) -> str:
        return f"{LABEL}={os.getpid()}.{lane}"

    def stopped(self) -> bool:
        """This lane thread is to stop: another lane failed, or the cut was interrupted."""
        lane = self.lane_index()
        return lane is not None and self.halt.is_set() and self.halted_by != lane

    def why_stopped(self) -> str:
        return "the cut was interrupted" if self.halted_by == -1 else "the other lane failed"

    def sh(self, step: str, *argv: str, cwd: Path | None = None, check: bool = True, env: dict | None = None) -> str:
        """Run `argv` as the leader of its own process group, its output
        appended to the step's log; StepFailed names the log. In a lane the
        command is tracked so a failing sibling lane can stop it (#386), and
        its containers are labelled through WRITFOLD_RELEASE_LABEL."""
        lane = self.lane_index()
        if self.stopped():
            raise StepStopped(f"not started: {self.why_stopped()}")
        if lane is not None:
            env = dict(env if env is not None else os.environ, **{LABEL_VAR: self.label(lane)})
        key = -2 if lane is None else lane
        log = self.log(step)
        log.parent.mkdir(parents=True, exist_ok=True)
        with log.open("a") as sink:
            sink.write(f"\n$ {' '.join(argv)}   # {now()}\n")
            sink.flush()
            proc = subprocess.Popen(argv, cwd=cwd or self.root, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                    text=True, env=env, start_new_session=True)
            with self.lock:
                self.running.setdefault(key, set()).add(proc)
                late = self.stopped()  # the sibling failed between the check above and now
            try:
                if late:
                    self.stop_group(proc.pid)
                output, _ = proc.communicate()
            except BaseException:
                # Ctrl-C of the cut: its own session no longer reaches the command.
                self.stop_group(proc.pid)
                raise
            finally:
                with self.lock:
                    self.running.get(key, set()).discard(proc)
            sink.write(output)
        if self.stopped():
            raise StepStopped(f"`{' '.join(argv)}` stopped (exit {proc.returncode}): {self.why_stopped()}; log {log}")
        if check and proc.returncode != 0:
            raise StepFailed(f"`{' '.join(argv)}` exited {proc.returncode}; log {log}")
        return output.strip()

    # Stopping a lane (#386).

    def stop_group(self, pgid: int) -> None:
        """SIGINT (a Python gate removes its container on it), then SIGTERM
        (which `docker run` and `docker compose run` hand on to the
        container), then SIGKILL, to the whole process group, each after
        `grace` seconds in which the group has not ended."""
        for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGKILL):
            try:
                os.killpg(pgid, sig)
            except (ProcessLookupError, PermissionError):
                return
            deadline = time.monotonic() + self.grace
            while time.monotonic() < deadline:
                if not group_alive(pgid):
                    return
                time.sleep(0.05)

    def stop_containers(self, lane: int) -> list[str]:
        """Remove the containers labelled with `lane`'s label; best effort."""
        try:
            listed = subprocess.run([self.docker, "ps", "-aq", "--filter", f"label={self.label(lane)}"],
                                    capture_output=True, text=True, check=False, timeout=60).stdout.split()
            if listed:
                subprocess.run([self.docker, "rm", "--force", *listed], capture_output=True, check=False, timeout=120)
            return listed
        except (OSError, subprocess.TimeoutExpired):
            return []

    def fail_lane(self, failed: int) -> None:
        """Stop every lane but `failed` (-1: every lane): their commands as
        process groups, then their labelled containers."""
        with self.lock:
            if self.halt.is_set():
                return
            self.halted_by = failed
            self.halt.set()
            groups = [p.pid for lane, procs in self.running.items() if lane not in (failed, -2) for p in procs]
        others = [lane for lane in range(self.lanes) if lane != failed]
        self.say(("interrupted" if failed == -1 else f"lane {failed + 1} failed") + f": stopping "
                 f"{len(groups)} command(s) of lane(s) {', '.join(str(o + 1) for o in others)}")
        for pgid in groups:
            self.stop_group(pgid)
        for lane in others:
            removed = self.stop_containers(lane)
            if removed:
                self.say(f"removed container(s) of lane {lane + 1}: {' '.join(c[:12] for c in removed)}")

    # Progress (#1101).

    def progress_line(self, lane: int) -> str | None:
        """The last `unit:` line the lane's container has printed, if any."""
        try:
            listed = subprocess.run([self.docker, "ps", "-q", "--filter", f"label={self.label(lane)}"],
                                    capture_output=True, text=True, check=False, timeout=60).stdout.split()
            for name in listed:
                logs = subprocess.run([self.docker, "logs", "--tail", "400", name], capture_output=True,
                                      text=True, errors="replace", check=False, timeout=60)
                said = [line for line in (logs.stdout + logs.stderr).splitlines() if line.startswith("unit: ")]
                if said:
                    return said[-1].removeprefix("unit: ")
        except (OSError, subprocess.TimeoutExpired):
            pass
        return None

    @contextlib.contextmanager
    def progress(self, gate: str):
        """While the unit gate runs, say how many test groups are done, so
        that slow and stuck can be told apart."""
        lane = self.lane_index()
        if gate != "unit" or lane is None:
            yield
            return
        ended = threading.Event()

        def watch() -> None:
            last, since = None, time.monotonic()
            while not ended.wait(self.every):
                line = self.progress_line(lane)
                if line is None:
                    continue
                if line != last:
                    last, since = line, time.monotonic()
                    self.say(f"unit gate: {line}")
                elif time.monotonic() - since >= 10 * self.every:
                    since = time.monotonic()
                    self.say(f"unit gate: still at {line}")

        watcher = threading.Thread(target=watch, daemon=True)
        watcher.start()
        try:
            yield
        finally:
            ended.set()
            watcher.join()

    def passed_alone(self) -> list[str] | None:
        """The test groups that passed only alone in any unit run from the
        release commit to HEAD; None when no run is on record."""
        import writfold_gate
        release = self.release_commit()
        if not release:
            return None
        commits = [release, *self.git("rev-list", f"{release}..HEAD").split()]
        return writfold_gate.alone_on(self.root, commits)

    def alone_summary(self) -> None:
        for name in self.passed_alone() or []:
            issue = self.known.get(name)
            self.say(f"unit: {name} passed only alone" + (f" ({issue})" if issue else "; no issue given"))

    def git(self, *args: str, cwd: Path | None = None) -> str:
        done = subprocess.run(["git", *args], cwd=cwd or self.root, capture_output=True, text=True, check=False)
        return done.stdout.strip() if done.returncode == 0 else ""

    # Facts the steps share.

    def find(self, prefix: str) -> str | None:
        return subject_commit(self.git("log", "-n", "60", "--format=%H %s", "HEAD"), prefix)

    def release_commit(self) -> str | None:
        return self.find(f"release: v{self.version}")

    def gates_commit(self) -> str | None:
        return self.find(f"gates: v{self.version}")

    def gated(self) -> str | None:
        """The commit the gates passed on, as the gates commit names it."""
        gates = self.gates_commit()
        if gates:
            short = gated_commit(self.git("log", "-1", "--format=%B", gates))
            return self.git("rev-parse", "-q", "--verify", f"{short}^{{commit}}") if short else None
        return None

    def same_tree(self, a: str, b: str = "HEAD") -> bool:
        return subprocess.run(["git", "diff", "--quiet", a, b], cwd=self.root, check=False).returncode == 0

    def fresh(self, recorded: str | None) -> bool:
        """A proof record made at `recorded` serves HEAD: it is at or after the
        release commit and before HEAD, and nothing it binds moved since
        (scripts/tauten_step.py's inputs, and Cargo.toml, which tauten's
        record hashes). A fix commit to the kernel makes it not fresh."""
        release = self.release_commit()
        if not (recorded and release):
            return False
        def ancestor(a: str, b: str) -> bool:
            return subprocess.run(["git", "merge-base", "--is-ancestor", a, b], cwd=self.root,
                                  capture_output=True, check=False).returncode == 0
        if not (ancestor(release, recorded) and ancestor(recorded, "HEAD")):
            return False
        import tauten_step
        return subprocess.run(["git", "diff", "--quiet", recorded, "HEAD", "--", *tauten_step.INPUTS, "Cargo.toml"],
                              cwd=self.root, check=False).returncode == 0

    def build_dir(self, commit: str) -> Path:
        return self.out / commit[:12]

    def head(self) -> str:
        return self.git("rev-parse", "HEAD")

    def binary(self) -> Path | None:
        """The writfold that runs and reads the gates (#367): the release build
        of HEAD, or of an ancestor whose tree differs from HEAD's only in
        proofs/claims.json (`same_build`). None when neither is built: never
        the build of the release commit or of any other commit."""
        found = same_build(self.root, self.out, self.asset, "HEAD", extras=self.extras)
        path = found / self.asset if found else None
        return path if path and os.access(path, os.X_OK) else None

    def gate_status(self) -> dict[str, str]:
        binary = self.binary()
        if binary is None:
            return {}
        done = subprocess.run([str(binary), "kb", "gate", "status", "--kb", str(self.kb)], cwd=self.root,
                              capture_output=True, text=True, check=False)
        return gate_states(done.stdout)

    def message(self, subject: str, body: str = "") -> str:
        refs = f" (Refs {self.refs})" if self.refs and "Refs" not in subject else ""
        parts = [subject + refs] + ([body] if body else []) + (["\n".join(self.trailers)] if self.trailers else [])
        return "\n\n".join(parts)

    # Running.

    def step(self, step: Step) -> bool:
        """Run one step unless it is done; record it. False when it failed."""
        head = self.git("rev-parse", "HEAD")
        try:
            reason = step.done(self)
        except Exception as error:  # a predicate that cannot answer means not done
            reason = None
            self.say(f"{step.name}: could not tell whether done ({error}); running it")
        if self.dry_run:
            self.say(f"{step.name}: " + (f"skip, done: {reason}" if reason else f"run: {step.what}"))
            return True
        entry = {"name": step.name, "commit": head, "started": now()}
        if reason:
            entry.update(ended=entry["started"], seconds=0, outcome="skipped", note=reason)
            self.say(f"{step.name}: done already: {reason}")
            self.record(entry)
            return True
        self.say(f"{step.name}: {step.what} (log {self.log(step.name)})")
        started = time.monotonic()
        try:
            note = step.run(self) or ""
            entry.update(outcome="ran", note=note)
        except (Exception, SystemExit) as error:  # any failure is recorded with its step
            stopped = isinstance(error, StepStopped) or self.stopped()
            entry.update(outcome="stopped" if stopped else "failed", note=str(error), log=str(self.log(step.name)))
        entry.update(ended=now(), seconds=round(time.monotonic() - started, 1))
        self.record(entry)
        if entry["outcome"] == "stopped":
            self.say(f"{step.name} stopped after {entry['seconds']:.0f} s: {entry['note']}")
            return False
        if entry["outcome"] == "failed":
            self.say(f"{step.name} FAILED after {entry['seconds']:.0f} s: {entry['note']}")
            lane = self.lane_index()
            if lane is not None:
                self.fail_lane(lane)
            return False
        self.say(f"{step.name}: {seconds(entry)}" + (f": {entry['note']}" if entry["note"] else ""))
        return True

    def run_lanes(self, group: Lanes) -> bool:
        if self.dry_run:
            self.say(f"side by side ({group.name}):")
            for lane in group.lanes:
                for item in lane:
                    if isinstance(item, Lanes):
                        self.run_lanes(item)
                    else:
                        self.step(item)
            return True
        results: list[bool] = []
        outer = getattr(self.where, "lane", None)
        if outer is None:
            self.lanes, self.halted_by, self.halt = len(group.lanes), None, threading.Event()
        threads = [
            threading.Thread(
                target=self.lane,
                args=(outer if outer is not None else i, lane, results),
            )
            for i, lane in enumerate(group.lanes)
        ]
        for thread in threads:
            thread.start()
        try:
            for thread in threads:
                thread.join()
        except KeyboardInterrupt:
            self.fail_lane(-1)
            for thread in threads:
                thread.join()
            raise
        return all(results) and len(results) == len(threads)

    def lane(self, index: int, steps: list, results: list[bool]) -> None:
        self.where.lane = index
        ok = True
        for item in steps:
            if isinstance(item, Lanes):
                ok = ok and self.run_lanes(item)
                continue
            if self.stopped():
                why = f"not started: {self.why_stopped()}"
                self.say(f"{item.name}: {why}")
                self.record({"name": item.name, "commit": self.head(), "started": now(), "ended": now(),
                             "seconds": 0, "outcome": "stopped", "note": why})
                ok = False
                continue
            ok = ok and self.step(item)
        results.append(ok)

    def run(self, plan: list) -> int:
        for item in plan:
            if isinstance(item, Lanes):
                if not self.run_lanes(item):
                    return self.stop()
            elif item.pushes and self.no_push:
                self.say(f"{item.name}: left out (--no-push); run `scripts/release cut {self.version}` again to finish")
            elif not self.step(item):
                return self.stop()
        if not self.dry_run:
            print(table(self.records))
            self.alone_summary()
        return 0

    def stop(self) -> int:
        print(table(self.records))
        self.alone_summary()
        self.say(f"stopped; fix the failure and run `scripts/release cut {self.version}` again: "
                 "finished steps are skipped")
        return 1


# The steps. Each `done` is read-only; each `run` does one thing.

def release_script(cut: Cut, root: Path | None = None) -> list[str]:
    return [sys.executable, str((root or cut.root) / "scripts/release")]


def touch_tracked(root: Path) -> int:
    """`git ls-files -z | xargs -0 touch` (AGENTS.md, before the gates): cargo
    trusts mtimes, and the checkout's target volume outlives the branch it
    last built. Read-only fixtures are left as they are."""
    listed = subprocess.run(["git", "ls-files", "-z"], cwd=root, capture_output=True, check=True).stdout
    touched = 0
    for name in filter(None, listed.decode().split("\0")):
        try:
            os.utime(root / name)
            touched += 1
        except OSError:
            pass
    return touched


def changed_files(root: Path) -> set[str]:
    """Tracked files that differ from HEAD, and untracked files not ignored."""
    def listed(*args: str) -> set[str]:
        out = subprocess.run(["git", *args, "-z"], cwd=root, capture_output=True, check=True).stdout
        return set(filter(None, out.decode().split("\0")))
    return listed("diff", "--name-only", "HEAD") | listed("ls-files", "--others", "--exclude-standard")


# The full set of mutants (#365, docs/rfcs/2026-12-24-ship-level-mutants.md). A
# ship-level run carries the kills a change cannot have moved; every mutant is
# run again, exactness included, at least this often.
FULL_EVERY = 10
# Two marks in the release output directory, removed only by a full claims run
# that passes. FULL_OWED: one was started and has not passed (stopped, or broke
# for an outside reason); a cut says so and goes on. FULL_FAILED: a mutant
# survived or was inexact; only a full release is possible.
FULL_OWED = "full-run-owed"
FULL_FAILED = "full-run-failed"
# The lines of proofs/mutants.py and laws/core_mutants.py that are a verdict on a
# mutant. A build that broke with no failing theorem ("got []"), errors outside
# the theorem files, a timeout or a killed run are not one.
VERDICT = re.compile(r"^FAIL (?:core )?[\w-]+: (?:the (?:proofs|calculus) still builds? |unexpected failing theorems "
                     r"|expected \[.*\] to fail, got \[.+\])")


def full_run(argv: list[str], root: Path, out: Path, env: dict) -> int:
    """Run the full claims command `argv`, passing its output through and
    keeping the two marks."""
    head = subprocess.run(["git", "rev-parse", "HEAD"], cwd=root, capture_output=True, text=True,
                          check=True).stdout.strip()
    out.mkdir(parents=True, exist_ok=True)
    owed, failed = out / FULL_OWED, out / FULL_FAILED
    if not owed.exists():  # the oldest run that never passed says since when
        owed.write_text(f"{datetime.datetime.now(datetime.timezone.utc):%Y-%m-%dT%H:%MZ} {head}\n")
    sys.stdout.flush()
    with subprocess.Popen(argv, cwd=root, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as process:
        for line in process.stdout:
            sys.stdout.buffer.write(line)
            sys.stdout.buffer.flush()
            text = line.decode(errors="replace").rstrip()
            if VERDICT.match(text):  # written at once: the run may not end
                with failed.open("a") as mark:
                    mark.write(f"{head[:12]} {text}\n")
    if process.returncode == 0:
        owed.unlink(missing_ok=True)
        failed.unlink(missing_ok=True)
    return process.returncode


def full_note(root: Path, out: Path) -> str | None:
    """What a ship-level cut says while a full run is owed."""
    try:
        since, commit = (out / FULL_OWED).read_text().split()
    except (OSError, ValueError):
        return None
    count = releases_since_full(root)
    return (f"a full claims run is owed since {since} (started at {commit[:12]}, not finished); "
            f"{count} of {FULL_EVERY} ship-level releases since the last full record")


def is_full(record: str | None) -> bool:
    """Whether the text of a proofs/claims.json is a record of the full set: at
    the full level, and every result observed at the commit it records (a run
    that resumed an interrupted one says `carried`, naming that same commit)."""
    try:
        data = json.loads(record or "")
        return data.get("level") == "full" and all(
            result.get("source") != "carried" or result.get("observed_at") == data.get("commit")
            for claim in data["claims"] for result in claim.get("mutant_results", []))
    except (ValueError, KeyError, AttributeError, TypeError):
        return False


def releases_since_full(root: Path) -> int | None:
    """How many releases behind HEAD were recorded at ship level since the last
    full record in HEAD's history, when kernel or proof inputs moved since that
    full record; 0 when no kernel/proof input changed since the last full
    record (#1890); None when there is no full record."""
    import tauten_step

    def git(*args: str) -> str | None:
        done = subprocess.run(["git", *args], cwd=root, capture_output=True, text=True, check=False)
        return done.stdout if done.returncode == 0 else None

    for commit in (git("log", "--format=%H", "HEAD", "--", "proofs/claims.json") or "").split():
        if is_full(git("show", f"{commit}:proofs/claims.json")):
            # If zero kernel/proof/mutant bytes changed since the last full
            # record, re-running all 1,250+ mutants proves nothing new (#1890).
            unchanged = subprocess.run(
                ["git", "diff", "--quiet", commit, "HEAD", "--", *tauten_step.INPUTS],
                cwd=root, capture_output=True, check=False,
            ).returncode == 0
            if unchanged:
                return 0
            tags = (git("tag", "--list", "v*", "--contains", commit, "--merged", "HEAD") or "").split()
            return sum(not is_full(git("show", f"{tag}:proofs/claims.json")) for tag in tags)
    return None


def full_owed(root: Path, out: Path, version: str, full: bool, milestone_end: bool) -> str | None:
    """Why this release cannot be cut at ship level, or None."""
    if full:
        return None
    if "-" not in version:
        return f"v{version} is a stable tag: cut it with --full"
    if milestone_end:
        return "the last release of a milestone takes the full set: cut it with --full"
    if (out / FULL_FAILED).exists():
        return (f"a full claims run found a mutant surviving or inexact ({out / FULL_FAILED}): fix it and "
                "cut with --full")
    since = releases_since_full(root)
    if since is None:
        return "no full claims record is in HEAD's history: cut with --full"
    if since >= FULL_EVERY:
        return f"{since} releases since the last full claims record (limit {FULL_EVERY}): cut with --full"
    return None


def record_commit(path: Path) -> str | None:
    try:
        return json.loads(path.read_text()).get("commit")
    except (OSError, ValueError):
        return None


def do_preflight(cut: Cut) -> str:
    import release_preflight
    import tauten_step
    dirty = changed_files(cut.root)
    # A cut stopped between `prepare` and its commit leaves exactly those files.
    on_main = cut.git("symbolic-ref", "--short", "-q", "HEAD") == "main"
    skip = {"tree"} if dirty and all(prepared(path) for path in dirty) and on_main else set()
    # Whole-workspace tauten takes ~15 min and runs inside `quality` right
    # after. Only run it up front in preflight when a long claims run is
    # owed (stale kernel/proof inputs or `--full`), so non-kernel cuts do
    # not pay for it twice (#1890).
    deferred_tauten = False
    if cut.level != "full" and tauten_step.stale_record(cut.root, cut.root / ".git") is None:
        skip |= {"tauten-check", "claim-subsumes"}
        deferred_tauten = True
    results = release_preflight.preflight(cut.root, cut.version, cut.site, skip)
    lines = release_preflight.report(results)
    cut.log("preflight").parent.mkdir(parents=True, exist_ok=True)
    cut.log("preflight").write_text("\n".join(lines) + "\n")
    for line in lines:
        print(line, flush=True)
    failed = [r.name for r in results if not r.ok]
    if failed:
        raise StepFailed("refused: " + ", ".join(failed))
    notes = []
    if "tree" in skip:
        notes.append("tree: only the prepared files differ")
    if deferred_tauten:
        notes.append("tauten deferred to quality: claims fresh")
    return f"{len(results)} checks passed" + (f" ({'; '.join(notes)})" if notes else "")


def preflight_done(cut: Cut) -> str | None:
    gates = gates_done(cut)
    if gates:
        return f"the gates are recorded: {gates}"
    if not changed_files(cut.root):
        head = cut.head()
        for rec in reversed(cut.records):
            if (rec.get("name") == "preflight"
                    and rec.get("outcome") == "ran"
                    and rec.get("commit") == head):
                return f"passed on {head[:12]}"
    return None


def do_prepare(cut: Cut) -> str:
    cut.sh("prepare", *release_script(cut), "prepare", cut.version)
    return "version bumped"


def prepare_done(cut: Cut) -> str | None:
    release = cut.release_commit()
    return f"release commit {release[:12]}" if release else None


def do_release_commit(cut: Cut) -> str:
    dirty = changed_files(cut.root)
    if cut.release_commit():
        raise StepFailed(f"a release commit for v{cut.version} exists: {cut.release_commit()[:12]}")
    other = sorted(path for path in dirty if not prepared(path))
    if other:
        raise StepFailed(f"files other than the prepared ones differ: {', '.join(other)}")
    if dirty:
        cut.sh("release-commit", "git", "add", "--", *sorted(dirty))
    cut.sh("release-commit", "git", "commit", "-q", "--allow-empty", "-m",
           cut.message(f"release: v{cut.version}" + (f" Refs {cut.refs}" if cut.refs else "")))
    return cut.git("rev-parse", "HEAD")[:12]


def claims_done(cut: Cut) -> str | None:
    def serves(path: Path) -> bool:
        # A full cut is not served by a ship record of the same tree.
        return cut.level != "full" or (path.is_file() and is_full(path.read_text()))

    committed = record_commit(cut.root / "proofs/claims.json")
    if cut.fresh(committed) and serves(cut.root / "proofs/claims.json"):
        return f"proofs/claims.json is recorded at {committed[:12]}, and nothing it binds moved since"
    kept = record_commit(cut.dir / "claims.json")
    if cut.fresh(kept) and serves(cut.dir / "claims.json"):
        return f"recorded at {kept[:12]}, kept in {cut.dir / 'claims.json'}"
    return None


def claims_args(cut: Cut) -> list[str]:
    """The arguments of `scripts/release claims` for this cut: its level, and
    whether a ship plan of many mutants is meant (the step stops at such a
    plan otherwise, before the gate)."""
    return (["claims", "--no-preflight"] + (["--full"] if cut.level == "full" else [])
            + (["--many-mutants"] if cut.many_mutants else []))


def do_claims(cut: Cut) -> str:
    """`scripts/release claims` in a detached worktree at HEAD (the release
    commit, or a fix commit after it); the record is kept beside the step
    table until the unit gate has ended, since the gate binds the checkout."""
    release = cut.head()
    tree = cut.dir / "claims-tree"
    if tree.exists() and cut.git("rev-parse", "HEAD", cwd=tree) != release:
        cut.sh("claims", "git", "-C", str(tree), "checkout", "-q", "--", "proofs/claims.json", check=False)
        cut.sh("claims", "git", "worktree", "remove", str(tree))
    if not tree.exists():
        cut.sh("claims", "git", "worktree", "add", "-q", "--detach", str(tree), release)
    cut.sh("claims", "git", "-C", str(tree), "checkout", "-q", "--", "proofs/claims.json")
    cut.sh("claims", *release_script(cut, tree), *claims_args(cut), cwd=tree)
    if record_commit(tree / "proofs/claims.json") != release:
        raise StepFailed(f"the record in {tree} does not name {release[:12]}")
    shutil.copy2(tree / "proofs/claims.json", cut.dir / "claims.json")
    cut.sh("claims", "git", "-C", str(tree), "checkout", "-q", "--", "proofs/claims.json")
    removed = subprocess.run(["git", "worktree", "remove", str(tree)], cwd=cut.root,
                             capture_output=True, check=False).returncode == 0
    return f"recorded at {release[:12]}" + ("" if removed else f"; {tree} left in place (not clean)")


def build_done(cut: Cut) -> str | None:
    out = cut.build_dir(cut.head())
    built = all((out / name).is_file() and (out / f"{name}.sha256").is_file()
                for name in (cut.asset, *cut.extras))
    return f"{out / cut.asset} built" if built else None


def do_build(cut: Cut) -> str:
    head = cut.head()
    cut.sh("build", *release_script(cut), "build", head)
    return str(cut.build_dir(head) / cut.asset)


def replay_passed(cut: Cut) -> Path:
    return cut.build_dir(cut.head()) / "replay" / "passed"


def replay_done(cut: Cut) -> str | None:
    marker = replay_passed(cut)
    return f"{marker} held" if marker.is_file() else None


def do_replay(cut: Cut) -> str:
    """The program against `proofs/Calculus` over 1,500 generated KBs
    (#1670): passes when the differences are exactly the recorded ones."""
    marker = replay_passed(cut)
    cut.sh("replay", sys.executable, "scripts/instance-replay", "run",
           "--writfold", str(cut.build_dir(cut.head()) / cut.asset),
           "--image", os.environ.get("WRITFOLD_PROOFS_IMAGE", "writfold-proofs:tauten"),
           "--jobs", "4", "--out", str(marker.parent),
           "--known", "fixtures/instance-replay/known.json")
    marker.write_text("passed\n")
    return "the differences are the recorded ones"


def gate_done(gate: str):
    def done(cut: Cut) -> str | None:
        state = cut.gate_status().get(gate)
        return f"`writfold kb gate status`: {gate} satisfied" if state == "satisfied" else None
    return done


def gate_binary(cut: Cut, step: str) -> Path:
    """The release build of the commit about to be gated (#367), built (or
    copied from an ancestor across proofs/claims.json) when missing."""
    binary = cut.binary()
    if binary is None:
        cut.sh(step, *release_script(cut), "build", cut.head())
        binary = cut.binary()
    if binary is None:
        raise StepFailed(f"no release build of {cut.head()[:12]} after `scripts/release build`")
    return binary


def do_gate(gate: str):
    def run(cut: Cut) -> str:
        binary = gate_binary(cut, gate)
        if cut.gate_status().get(gate) == "satisfied":
            return f"satisfied already, read by {binary}"
        touched = touch_tracked(cut.root)
        with cut.progress(gate):
            cut.sh(gate, str(binary), "kb", "gate", "run", gate, "--kb", str(cut.kb))
        state = cut.gate_status().get(gate, "absent")
        if state != "satisfied":
            raise StepFailed(f"{gate} ran but `gate status` says {state}")
        return f"satisfied (run by {binary}; {touched} files touched)"
    return run


def timing_done(cut: Cut) -> str | None:
    record = cut.build_dir(cut.head()) / "timing.json"
    return f"{record} held" if record.is_file() else None


def do_timing(cut: Cut) -> str:
    cut.sh("timing", *release_script(cut), "timing", cut.head())
    return "latency budget held"


def claims_commit_done(cut: Cut) -> str | None:
    committed = cut.git("show", "HEAD:proofs/claims.json")
    try:
        recorded = json.loads(committed).get("commit") if committed else None
    except ValueError:
        recorded = None
    if cut.fresh(recorded) and (cut.level != "full" or is_full(committed)) \
            and not cut.git("status", "--porcelain", "--", "proofs/claims.json"):
        return f"HEAD's proofs/claims.json is recorded at {recorded[:12]}, and nothing it binds moved since"
    return None


def do_claims_commit(cut: Cut) -> str:
    kept = cut.dir / "claims.json"
    if not cut.fresh(record_commit(kept)):
        raise StepFailed(f"no fresh record kept at {kept}; run the claims step")
    shutil.copy2(kept, cut.root / "proofs/claims.json")
    cut.sh("claims-commit", "git", "add", "--", "proofs/claims.json")
    cut.sh("claims-commit", "git", "commit", "-q", "-m", cut.message(f"proofs: claims for v{cut.version}"))
    return cut.git("rev-parse", "HEAD")[:12]


def laws_done(cut: Cut) -> str | None:
    code = subprocess.run([sys.executable, "laws/laws_page.py"], cwd=cut.root,
                          capture_output=True, check=False).returncode
    return "the laws page, entities page and assurance table are current" if code == 0 else None


def do_laws(cut: Cut) -> str:
    cut.sh("laws-page", sys.executable, "laws/laws_page.py", "--write")
    if not cut.git("status", "--porcelain", "--", *GENERATED):
        return "unchanged"
    cut.sh("laws-page", "git", "add", "--", *GENERATED)
    cut.sh("laws-page", "git", "commit", "-q", "-m", cut.message(f"docs: laws page for v{cut.version}"))
    return f"regenerated in {cut.git('rev-parse', 'HEAD')[:12]}"


def quality_covers(cut: Cut) -> str | None:
    """rustfmt and tauten-check are quality-gate steps: a satisfied quality
    receipt on this content has run them."""
    return "the quality gate is satisfied on this content" if gate_done("quality")(cut) else None


def do_check(name: str, argv: list[str]):
    def run(cut: Cut) -> str:
        cut.sh(name, *argv)
        return "passed"
    return run


def kb_done(cut: Cut) -> str | None:
    if not (cut.kb / ".git").exists():
        return f"{cut.kb} is not a Git repository"
    return None if cut.git("status", "--porcelain", cwd=cut.kb) else "nothing to commit in the KB"


def do_kb(cut: Cut) -> str:
    cut.sh("kb-commit", "git", "add", "-A", cwd=cut.kb)
    cut.sh("kb-commit", "git", "commit", "-q", "-m", f"gates: writfold v{cut.version} quality and unit", cwd=cut.kb)
    return cut.git("rev-parse", "HEAD", cwd=cut.kb)[:12]


def gates_done(cut: Cut) -> str | None:
    """Done when a gates commit names a gated commit whose tree is HEAD's:
    a fix commit after it repeats the steps whose inputs moved."""
    gated = cut.gated()
    if gated and cut.same_tree(gated):
        return f"{cut.gates_commit()[:12]} records the gates of {gated[:12]}"
    return None


def after_gates(done):
    """Everything before the gates commit is done once it is."""
    def either(cut: Cut) -> str | None:
        return gates_done(cut) or done(cut)
    return either


def do_gates_commit(cut: Cut) -> str:
    binary = cut.binary()
    if binary is None:
        raise StepFailed("no writfold binary")
    if cut.git("status", "--porcelain", "--untracked-files=no"):
        raise StepFailed("the tree changed after the gates")
    left = unmet(cut.gate_status())
    if left:
        raise StepFailed("not every release gate is satisfied: " + "; ".join(left))
    # `gate lines` exits 2 while the KB holds any invalid receipt or definition,
    # even unrelated ones; satisfaction is judged by gate_status above, so the
    # lines are only the message.
    lines = cut.sh("gates-commit", str(binary), "kb", "gate", "lines", "--kb", str(cut.kb),
                   check=False).splitlines()[:3]
    gated = cut.git("rev-parse", "HEAD")
    cut.sh("gates-commit", "git", "commit", "-q", "--allow-empty", "-m",
           cut.message(f"gates: v{cut.version} quality and unit satisfied", "\n".join(lines)))
    return f"gated {gated[:12]}"


def publish_done(cut: Cut) -> str | None:
    tag = f"v{cut.version}"
    remote = cut.git("ls-remote", "--tags", "origin", f"refs/tags/{tag}^{{}}").split()
    gated = cut.gated()
    if not (remote and gated and remote[0] == gated):
        return None
    viewed = subprocess.run(["gh", "release", "view", tag, "-R", "writfold-dev/writfold"],
                            capture_output=True, check=False).returncode == 0
    return f"{tag} is pushed at {gated[:12]} and released" if viewed else None


def do_known(cut: Cut) -> str:
    """No group that failed once is released without someone having looked (#1101)."""
    names = cut.passed_alone()
    if names is None:
        raise StepFailed("no unit run since the release commit is on record, so whether a group "
                         "passed only alone cannot be told; run the unit gate again")
    left = [name for name in names if name not in cut.known]
    if left:
        asked = " ".join(f"--known '{name}=#N'" for name in left)
        raise StepFailed(f"{len(left)} test group(s) passed only alone; read the first failure in the unit "
                         f"gate's log, file it, and run the cut again with {asked}")
    return ", ".join(f"{name} {cut.known[name]}" for name in names) or "no group passed only alone"


def do_publish(cut: Cut) -> str:
    gated = cut.gated()
    if not gated:
        raise StepFailed("no gates commit names the gated commit")
    cut.sh("publish", *release_script(cut), "publish", gated)
    return f"v{cut.version} from {gated[:12]}"


def push_done(cut: Cut) -> str | None:
    remote = cut.git("ls-remote", "origin", "refs/heads/main").split()
    if not remote:
        return None
    contained = subprocess.run(["git", "merge-base", "--is-ancestor", "HEAD", remote[0]], cwd=cut.root,
                               capture_output=True, check=False).returncode == 0
    return f"origin/main ({remote[0][:12]}) holds HEAD" if contained else None


def do_push(cut: Cut) -> str:
    cut.sh("push", "git", "push", "origin", "main")  # never forced
    return cut.git("rev-parse", "HEAD")[:12]


def site_done(cut: Cut) -> str | None:
    """The live installer pins this version (`release site` verifies the
    install itself as its last act), or a run of the step finished."""
    ran = [r for r in cut.records if r["name"] == "site" and r["outcome"] == "ran"]
    if ran:
        return f"deployed at {ran[-1]['ended']}"
    done = subprocess.run(["curl", "-fsSL", "--max-time", "20", "https://writfold.dev/install.sh"],
                          capture_output=True, text=True, check=False)
    pinned = f'WRITFOLD_DEFAULT_VERSION="{cut.version}"'
    return f"https://writfold.dev/install.sh pins {cut.version}" if pinned in done.stdout.splitlines() else None


def do_site(cut: Cut) -> str:
    import release_preflight
    python = release_preflight.pil_python([sys.executable, *release_preflight.PYTHONS],
                                          release_preflight.imports_pil)
    if not python:
        raise StepFailed("no python3 that imports PIL")
    cut.sh("site", python, str(cut.root / "scripts/release"), "site", str(cut.site))
    return f"run with {python}"


def do_close(cut: Cut) -> str:
    return cut.sh("close", *release_script(cut), "close").splitlines()[-1].removeprefix("release: ")


def plan() -> list:
    def step(name, what, run, done=lambda cut: None, gated_before=True, **kw):
        return Step(name, what, run, after_gates(done) if gated_before else done, **kw)
    return [
        step("preflight", "every cheap refusal", do_preflight, preflight_done),
        step("prepare", "bump the version", do_prepare, prepare_done),
        step("release-commit", "commit the bump", do_release_commit, prepare_done),
        Lanes("claims beside build, then unit beside replay", [
            [step("claims", "the proofs gate in a worktree at this commit", do_claims, claims_done)],
            [step("build", "the musl release build of this commit", do_build, build_done),
             Lanes("unit beside replay", [
                 [step("unit", "the unit gate, run by that build, from main", do_gate("unit"), gate_done("unit"))],
                 [step("replay", "that build against the model over 1,500 KBs", do_replay, replay_done)],
             ])],
        ]),
        step("timing", "the latency budget, on a host the others have left", do_timing, timing_done),
        step("claims-commit", "commit proofs/claims.json", do_claims_commit, claims_commit_done),
        step("laws-page", "regenerate the laws page if it moved", do_laws, laws_done),
        step("quality", "the quality gate on the claims commit, from main", do_gate("quality"), gate_done("quality")),
        step("kb-commit", "commit the receipts in the KB", do_kb, kb_done),
        step("gates-commit", "the empty commit naming the receipts", do_gates_commit, gates_done),
        step("passed-alone", "every test group that passed only alone has an issue", do_known, publish_done,
             gated_before=False),
        step("publish", "tag, GitHub pre-release, download verified", do_publish, publish_done,
             gated_before=False, pushes=True),
        step("push", "git push origin main", do_push, push_done, gated_before=False, pushes=True),
        step("site", "installer pins, og-image, deploy, live installer verified", do_site, site_done,
             gated_before=False, pushes=True),
        step("close", "close the milestone", do_close, gated_before=False, pushes=True),
    ]


def default_refs(root: Path, version: str) -> str:
    """`#a #b`: the issues of the version's milestone."""
    done = subprocess.run(["gh", "issue", "list", "-R", "writfold-dev/writfold", "--milestone", f"v{version}",
                           "--state", "all", "--limit", "200", "--json", "number"], cwd=root,
                          capture_output=True, text=True, check=False)
    try:
        return " ".join(f"#{i['number']}" for i in sorted(json.loads(done.stdout), key=lambda i: i["number"]))
    except ValueError:
        return ""


if __name__ == "__main__":
    # Run as a program it would do nothing and exit 0, which reads as a pass (#1141).
    raise SystemExit("scripts/release_cut.py is a module: run scripts/release")
