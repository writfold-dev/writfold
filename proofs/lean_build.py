"""What a calibration reads from a Lean build (#361): the declarations of a
theorem file, the theorems a failed `lake build` attributes errors to, and
the runner that calibrates mutants side by side, each worker on its own CPU
set (#363), new and changed mutants first (#364). Shared by
proofs/mutants.py (kernel mutants) and laws/core_mutants.py (the calculus's
core mutants); a non-Lean file under proofs/, so tauten binds every claim to
it, and scripts/release claims re-runs the core mutants when it changes.
"""
from pathlib import Path
from typing import Callable, Iterable, TypeVar
import concurrent.futures
import math
import os
import queue
import re
import subprocess
import threading
import time

# lake reports `error: <path>.lean:<line>:<col>: <message>`
ERROR = re.compile(r"^error:\s*(?P<file>[^\s:]+\.lean):(?P<line>\d+):(?P<col>\d+):", re.M)
DECLARATION = re.compile(r"^(?:@\[[^\]]*\]\s*)?(?:private\s+|protected\s+)?(?:theorem|lemma|def|abbrev|instance)\s+(?P<name>[^\s:(]+)", re.M)
NAMESPACE = re.compile(r"^namespace\s+(?P<name>\S+)", re.M)


def declarations(path: Path) -> list[tuple[int, str]]:
    """(line, fully qualified name) of every declaration in a theorem file."""
    stack: list[str] = []
    found = []
    # Lean reports a declaration's error at the start of its doc comment.
    doc: int | None = None
    for number, line in enumerate(path.read_text().splitlines(), start=1):
        if match := NAMESPACE.match(line):
            stack.append(match.group("name"))
            doc = None
            continue
        if line.startswith("end ") and stack:
            stack.pop()
            doc = None
            continue
        if line.startswith("/--") and doc is None:
            doc = number
        if match := DECLARATION.match(line):
            prefix = "".join(f"{n}." for n in stack)
            found.append((doc or number, prefix + match.group("name")))
            doc = None
        elif not line.strip():
            doc = None
    return found


def attribute(file: Path, line: int) -> str | None:
    enclosing = None
    for start, name in declarations(file):
        if start <= line:
            enclosing = name
    return enclosing


def failing_theorems(output: str, project: Path) -> tuple[set[str], list[str]]:
    failures: set[str] = set()
    unattributed: list[str] = []
    for match in ERROR.finditer(output):
        file = (project / match.group("file")).resolve()
        try:
            relative = file.relative_to(project)
        except ValueError:
            unattributed.append(match.group(0))
            continue
        if relative.parts[0] not in ("Writfold", "Calculus") or not file.exists():
            unattributed.append(str(relative))
            continue
        name = attribute(file, int(match.group("line")))
        if name is None:
            unattributed.append(str(relative))
        else:
            failures.add(name)
    return failures, unattributed


def failing_files(output: str, project: Path) -> set[str]:
    """The Lean files (relative to the project) a build reported errors in."""
    found = set()
    for match in ERROR.finditer(output):
        try:
            found.add((project / match.group("file")).resolve().relative_to(project).as_posix())
        except ValueError:
            continue
    return found


# Each worker's subprocesses (Charon, Aeneas, Lake and its `lean`
# processes) run on the worker's own CPU set (#363): the translator and Lean
# size their pools to the slice, and the workers no longer start one
# 64-thread translator each and unbounded Lean processes on every core.
# Scheduling only: no verdict depends on the CPU set or on order.
_worker = threading.local()


def run(command: list[str], cwd: Path, step: str = "build") -> subprocess.CompletedProcess:
    """Run one step of a calibration on the calling worker's CPU set. A
    timeout raises subprocess.TimeoutExpired, which `calibrate_all` reports
    as a failure, never as a mutant rejected."""
    cpus = getattr(_worker, "cpus", None)
    threads = dict(THREADS)
    if cpus:
        command = ["taskset", "-c", ",".join(map(str, cpus)), *command]
        if "LEAN_NUM_THREADS" not in os.environ:
            threads = {"LEAN_NUM_THREADS": str(len(cpus))}
    started = time.monotonic()
    try:
        return subprocess.run(command, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                              text=True, timeout=1800, env=dict(os.environ, **threads))
    finally:
        times = getattr(_worker, "times", None)
        if times is not None:
            times[step] = times.get(step, 0.0) + time.monotonic() - started


def usable_cpus() -> list[int]:
    """The CPUs this process may use: its affinity, cut to the cgroup's CPU
    quota (`docker run --cpus 6` leaves the affinity at every core)."""
    cpus = sorted(os.sched_getaffinity(0))
    try:
        quota, period = Path("/sys/fs/cgroup/cpu.max").read_text().split()
        if quota != "max":
            cpus = cpus[:max(1, math.ceil(int(quota) / int(period)))]
    except (OSError, ValueError):
        pass
    return cpus


def _setting(name: str, default: int) -> int:
    return max(1, int(os.environ.get(name, "") or default))


# Workers and slice width (#363): WRITFOLD_MUTANT_WIDTH CPUs per worker
# (default 2, the best measured: docs/writfold/aeneas.md), as many workers
# as the usable CPUs hold; WRITFOLD_MUTANT_JOBS overrides the count.
# WRITFOLD_MUTANT_PIN=0 runs the workers unpinned, the shape before #363,
# kept for measurement.
CPUS = usable_cpus()
WIDTH = _setting("WRITFOLD_MUTANT_WIDTH", 2)
JOBS = _setting("WRITFOLD_MUTANT_JOBS", max(1, len(CPUS) // WIDTH))
PIN = os.environ.get("WRITFOLD_MUTANT_PIN", "1") != "0"
THREADS = {} if "LEAN_NUM_THREADS" in os.environ else \
    {"LEAN_NUM_THREADS": str(max(1, len(CPUS) // JOBS))}


def slices() -> list[list[int] | None]:
    """One CPU set per worker, contiguous and disjoint: the usable CPUs
    shared out evenly (CPUs // JOBS each, so 32 CPUs at width 2 make 16 of 2,
    and 7 make 3 of 2); with more workers than CPUs, one each, wrapping
    round. Unpinned: no set."""
    if not PIN:
        return [None] * JOBS
    width = max(1, len(CPUS) // JOBS)
    return [[CPUS[(i * width + k) % len(CPUS)] for k in range(width)] for i in range(JOBS)]


T = TypeVar("T")


def calibrate_all(items: Iterable[T], label: Callable[[T], str], work: Callable[[T], None],
                  first: frozenset[str] | set[str] = frozenset()) -> tuple[list[str], list[str]]:
    """Calibrate every item (each has a `name`), JOBS at a time, each worker
    on its own CPU set. Returns the names (failed, not run).

    The items named in `first` (#364: the mutants new or changed since the
    committed record) run first. Once one of them fails, no item not yet
    started is started: those are printed `NOT-RUN` and returned as not run,
    and the caller fails the run (proofs/tauten_gate.py emits no result line
    for them). If they all pass, the rest run, every one even after a
    failure, so one run reports them all. `work` raises SystemExit (its
    message is printed) for a failure; a step past its timeout is a failure
    too. After each item a stamp gives the seconds since the start and the
    seconds of each step (`run(..., step=...)`).
    """
    items = list(items)
    lead = [item for item in items if item.name in first]
    rest = [item for item in items if item.name not in first]
    free: queue.Queue = queue.Queue()
    for cpus in slices():
        free.put(cpus)
    started = time.monotonic()
    stop = threading.Event()

    def one(item: T, stopping: bool) -> tuple[str, str]:
        if stopping and stop.is_set():
            return "not run", item.name
        cpus = free.get()
        _worker.cpus, _worker.times = cpus, {}
        begun = time.monotonic()
        outcome = "ok"
        try:
            work(item)
        except SystemExit as error:
            print(error, flush=True)
            outcome = "failed"
        except subprocess.TimeoutExpired as error:
            print(f"FAIL {label(item)}: a step ran past its {error.timeout} s limit", flush=True)
            outcome = "failed"
        finally:
            steps = ", ".join(f"{step} {seconds:.1f} s" for step, seconds in _worker.times.items())
            print(f"[{time.monotonic() - started:.0f}s] {label(item)}: {steps or 'no step'}, "
                  f"total {time.monotonic() - begun:.1f} s", flush=True)
            _worker.cpus, _worker.times = None, None
            free.put(cpus)
        if outcome == "failed" and stopping:
            stop.set()
        return outcome, item.name

    def phase(group: list[T], stopping: bool) -> list[tuple[str, str]]:
        with concurrent.futures.ThreadPoolExecutor(max_workers=JOBS) as pool:
            return list(pool.map(lambda item: one(item, stopping), group))

    results = phase(lead, True)
    if any(outcome == "failed" for outcome, _ in results):
        results += [("not run", item.name) for item in rest]
    else:
        results += phase(rest, False)
    failed = [name for outcome, name in results if outcome == "failed"]
    skipped = [name for outcome, name in results if outcome == "not run"]
    for name in skipped:
        print(f"NOT-RUN {name}: not started after a new or changed mutant failed (#364)", flush=True)
    return failed, skipped


def selection(argv: list[str]) -> tuple[bool, set[str] | None]:
    """`--check-sites` (only the pre-flight), `--only a,b` (those mutants;
    empty means none, as `cargo tauten proofs --level ship` asks when every
    claim's inputs are unchanged), or names as arguments; nothing selects all.
    """
    if argv == ["--check-sites"]:
        return True, set()
    if argv[:1] == ["--only"]:
        if len(argv) != 2:
            raise SystemExit("usage: --only NAME[,NAME...]")
        return False, {n for n in argv[1].split(",") if n}
    return False, set(argv) or None
