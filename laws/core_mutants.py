#!/usr/bin/env python3
"""Core mutants of the calculus (#205), the `core mutants` stage of the
`proofs` gate (docs/writfold/aeneas.md).

Each mutates one definition under proofs/Calculus, builds the Calculus
library alone against it, and requires exactly the named theorems to fail.
Kept here, outside proofs/, since #361: tauten binds every kernel mutant to
the text of proofs/mutants.py around its own `Mutant(...)` entry, so a core
mutant added there changed the inputs of every kernel mutant. No claim of
proofs/claims.toml names a core mutant; tauten does not record them.

    python3 laws/core_mutants.py                  every core mutant
    python3 laws/core_mutants.py --only a,b       those (empty: none)
    python3 laws/core_mutants.py --check-sites    the static checks only
    python3 laws/core_mutants.py --stale COMMIT   which a ship run re-runs: all, none or a,b
    python3 laws/core_mutants.py --self-test

The static checks run every time: each calculus claim is named by a core
mutant or listed in DERIVED, the calculus imports only itself, every site
matches once, and no name is shared with a kernel mutant. Which mutants
calibrate is decided by proofs/gate.sh (WRITFOLD_CORE_MUTANTS) and
scripts/release claims (#390): on a full run all of them; on a ship run each
core mutant whose entry or calculus cone changed since the commit the proof
record was made at (`--stale`), or all of them when what every one reads
changed (SHARED_INPUTS, or this file outside CORE_MUTANTS and DERIVED).
"""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Iterable, TypeVar
import ast
import concurrent.futures
import math
import os
import queue
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
PROOFS = ROOT / "proofs"

ERROR = re.compile(r"^error:\s*(?P<file>[^\s:]+\.lean):(?P<line>\d+):(?P<col>\d+):", re.M)
DECLARATION = re.compile(
    r"^(?:@\[[^\]]*\]\s*)?(?:private\s+|protected\s+)?(?:theorem|lemma|def|abbrev|instance)\s+(?P<name>[^\s:(]+)",
    re.M,
)
NAMESPACE = re.compile(r"^namespace\s+(?P<name>\S+)", re.M)
IMPORT = re.compile(r"^(?:(?:public|private|meta)\s+)*import\s+(?:all\s+)?([\w.]+)", re.M)
HEADER = {"import", "module", "prelude"}
_worker = threading.local()


def _declarations(path: Path) -> list[tuple[int, str]]:
    stack: list[str] = []
    found = []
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
        enclosing = None
        line_no = int(match.group("line"))
        for start, name in _declarations(file):
            if start <= line_no:
                enclosing = name
        if enclosing is None:
            unattributed.append(str(relative))
        else:
            failures.add(enclosing)
    return failures, unattributed


def _usable_cpus() -> list[int]:
    cpus = sorted(os.sched_getaffinity(0))
    try:
        quota, period = Path("/sys/fs/cgroup/cpu.max").read_text().split()
        if quota != "max":
            cpus = cpus[: max(1, math.ceil(int(quota) / int(period)))]
    except (OSError, ValueError):
        pass
    return cpus


_CPUS = _usable_cpus()
_WIDTH = max(1, int(os.environ.get("WRITFOLD_MUTANT_WIDTH", "") or 2))
_JOBS = max(1, int(os.environ.get("WRITFOLD_MUTANT_JOBS", "") or max(1, len(_CPUS) // _WIDTH)))
_PIN = os.environ.get("WRITFOLD_MUTANT_PIN", "1") != "0"
_THREADS = (
    {}
    if "LEAN_NUM_THREADS" in os.environ
    else {"LEAN_NUM_THREADS": str(max(1, len(_CPUS) // _JOBS))}
)


def run(command: list[str], cwd: Path, step: str = "build") -> subprocess.CompletedProcess:
    cpus = getattr(_worker, "cpus", None)
    threads = dict(_THREADS)
    if cpus:
        command = ["taskset", "-c", ",".join(map(str, cpus)), *command]
        if "LEAN_NUM_THREADS" not in os.environ:
            threads = {"LEAN_NUM_THREADS": str(len(cpus))}
    started = time.monotonic()
    try:
        return subprocess.run(
            command,
            cwd=cwd,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            timeout=1800,
            env=dict(os.environ, **threads),
        )
    finally:
        times = getattr(_worker, "times", None)
        if times is not None:
            times[step] = times.get(step, 0.0) + time.monotonic() - started


T = TypeVar("T")


def calibrate_all(
    items: Iterable[T],
    label: Callable[[T], str],
    work: Callable[[T], None],
) -> tuple[list[str], list[str]]:
    items = list(items)
    free: queue.Queue = queue.Queue()
    if _PIN:
        width = max(1, len(_CPUS) // _JOBS)
        slices = [[_CPUS[(i * width + k) % len(_CPUS)] for k in range(width)] for i in range(_JOBS)]
    else:
        slices = [None] * _JOBS
    for cpus in slices:
        free.put(cpus)
    started = time.monotonic()

    def one(item: T) -> tuple[str, str]:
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
            steps = ", ".join(f"{step} {sec:.1f} s" for step, sec in _worker.times.items())
            print(
                f"[{time.monotonic() - started:.0f}s] {label(item)}: {steps or 'no step'}, "
                f"total {time.monotonic() - begun:.1f} s",
                flush=True,
            )
            _worker.cpus, _worker.times = None, None
            free.put(cpus)
        return outcome, item.name

    with concurrent.futures.ThreadPoolExecutor(max_workers=_JOBS) as pool:
        results = list(pool.map(one, items))
    failed = [name for outcome, name in results if outcome == "failed"]
    return failed, []


def selection(argv: list[str]) -> tuple[bool, set[str] | None]:
    if argv == ["--check-sites"]:
        return True, set()
    if argv[:1] == ["--only"]:
        if len(argv) != 2:
            raise SystemExit("usage: --only NAME[,NAME...]")
        return False, {n for n in argv[1].split(",") if n}
    return False, set(argv) or None


class _ImportGraph:
    def __init__(self, files: dict[str, str], roots: list[str]):
        def code(text: str) -> str:
            return re.sub(r"--.*", "", re.sub(r"/-.*?-/", "", text, flags=re.S))

        def only_imports(text: str) -> bool:
            for line in code(text).splitlines():
                words = line.split()
                if not words:
                    continue
                if words[0] in HEADER or (
                    words[0] in ("public", "private", "meta") and words[1:2] == ["import"]
                ):
                    continue
                return False
            return True

        self.imports = {p: IMPORT.findall(code(t)) for p, t in files.items()}
        self.only = {p: only_imports(t) for p, t in files.items()}
        self.roots = roots

    def edges(self, path: str) -> list[str]:
        return [
            f
            for mod in self.imports.get(path, [])
            if (f := mod.replace(".", "/") + ".lean") in self.imports
        ]

    def closure(self, start: list[str]) -> set[str]:
        seen: set[str] = set()
        todo = list(start)
        while todo:
            path = todo.pop()
            if path not in seen:
                seen.add(path)
                todo.extend(self.edges(path))
        return seen

    def importers(self, changed: list[str]) -> set[str]:
        built = self.closure(self.roots) if self.roots else set(self.imports)
        importers = set(changed)
        grew = True
        while grew:
            grew = False
            for path in built | set(changed):
                if path not in importers and any(i in importers for i in self.edges(path)):
                    importers.add(path)
                    grew = True
        return importers

    def cone(self, changed: list[str]) -> set[str] | None:
        if not changed or any(p not in self.imports for p in changed):
            return None
        starts = [p for p in self.importers(changed) if p in changed or not self.only[p]]
        return self.closure(starts) | set(changed)

@dataclass(frozen=True)
class CoreMutant:
    """A mutation of a definition under proofs/Calculus (#205): no
    translation step; the Calculus library is built against it."""
    name: str
    file: str
    before: str
    after: str
    fails: tuple[str, ...]


CALCULUS = PROOFS / "Calculus"

CORE_MUTANTS = (
    CoreMutant("read-law-drop-reply", "Read.lean", "c.subject, c.request, c.reply, c.inputShape",
               "c.subject, c.request, c.inputShape",
               ("Calculus.Native.contract_iff", "Calculus.Native.contract_mismatch")),
    CoreMutant("read-law-length-alone", "Read.lean",
               "(source.drop w.first).take (w.last - w.first) = text)",
               "text.length = w.last - w.first)", ("Calculus.Native.extent_iff",)),
    CoreMutant("read-law-any-answer", "Read.lean", "approval = some k then",
               "approval ≠ none then", ("Calculus.Native.admit_exact", "Calculus.Native.approval_narrows")),
    CoreMutant("native-grant-is-a-witness", "Native.lean",
               "(decide (.started k ∈ xs))", "(decide (.grant ∈ xs))",
               ("Calculus.Native.called_iff", "Calculus.Native.absent_needs_closed")),
    CoreMutant("native-pending-is-complete", "Native.lean",
               "decide (.pending ∉ xs ∧ .gap ∉ xs)", "decide (.gap ∉ xs)",
               ("Calculus.Native.absent_needs_closed",)),
    CoreMutant("native-unresolved-means-no", "Native.lean",
               "| none => .unknown", "| none => .no",
               ("Calculus.Native.unresolved_unknown",)),
    # Effect kernels (#455, #456, #468, #478)
    CoreMutant("splice-law-create-overwrites", "Splice.lean",
               "  if present then .exists_ else .created after", "  .created after",
               ("Calculus.Splice.create_needs_absent", "Calculus.Splice.create_exact")),
    CoreMutant("splice-law-batch-skips", "Splice.lean",
               "    | .balked why => .refused why n", "    | .balked _ => run bound es (n + 1) text known",
               ("Calculus.Splice.run_applied", "Calculus.Splice.order_is_written",
                "Calculus.Splice.outside_refused")),
    CoreMutant("splice-law-ignore-read", "Splice.lean",
               "      if AllKnown known i before.length then\n        .done", "      if True then\n        .done",
               ("Calculus.Splice.stepOne_done", "Calculus.Splice.outside_refused_step")),
    CoreMutant("search-law-cut-complete", "Cover.lean",
               "ignored = 0 ∧ cut = 0\n  then .sound", "ignored = 0\n  then .sound",
               ("Calculus.Cover.search_complete_iff",)),
    CoreMutant("search-law-saw", "Cover.lean", "def searchSaw (_ : Found) (_ _ : Bool) : Bool := false",
               "def searchSaw (_ : Found) (r _ : Bool) : Bool := r", ("Calculus.Cover.search_never_saw",)),
    CoreMutant("report-law-interrupted-complete", "Cover.lean",
               "  | .settled => .complete\n  | _ => .unknown", "  | .settled => .complete\n  | .interrupted => .complete\n  | _ => .unknown",
               ("Calculus.Cover.report_complete_iff_settled",)),
    CoreMutant("report-law-cut-whole", "Cover.lean",
               "if total ≤ fit then .whole else .part (total - fit)", "if total ≤ fit + 1 then .whole else .part (total - fit)",
               ("Calculus.Cover.report_cut_is_partial",)),
    CoreMutant("report-law-cut-off-by-one", "Cover.lean",
               ".part (total - fit)\n\n/--", ".part (total - fit - 1)\n\n/--",
               ("Calculus.Cover.report_cut_is_partial",)),
    # Several providers (#1118).
    CoreMutant("provider-law-anywhere", "Provider.lean", 'if host ∈ own then .attach else .bare',
               'if host ∈ own then .attach else .attach',
               ("Calculus.Provider.key_goes_home", "Calculus.Provider.others_host_bare", "Calculus.Provider.unknown_host_bare",)),
    CoreMutant("provider-law-outside-sends", "Provider.lean", 'else if operator then .ask else .refuse',
               'else .send',
               ("Calculus.Provider.allowed_goes", "Calculus.Provider.outside_asks_or_refuses",)),
    CoreMutant("provider-law-asks-nobody", "Provider.lean", 'else if operator then .ask else .refuse',
               'else if operator then .ask else .ask',
               ("Calculus.Provider.outside_asks_or_refuses",)),
    CoreMutant("provider-law-split-last", "Provider.lean", '  match text.dropWhile (· != slash) with\n  | [] => (session, text)\n  | _ :: after =>\n    match known.findIdx? (· == text.takeWhile (· != slash)) with\n    | some provider => (provider, after)',
               '  match text.reverse.dropWhile (· != slash) with\n  | [] => (session, text)\n  | _ :: before =>\n    match known.findIdx? (· == before.reverse) with\n    | some provider => (provider, (text.reverse.takeWhile (· != slash)).reverse)',
               ("Calculus.Provider.bare_is_session", "Calculus.Provider.named_round_trip",)),
    CoreMutant("provider-law-bare-first", "Provider.lean", '  | [] => (session, text)',
               '  | [] => (0, text)',
               ("Calculus.Provider.bare_is_session",)),
    CoreMutant("provider-law-short-drops", "Provider.lean", 'if own && !prefixed id known then',
               'if own then',
               ("Calculus.Provider.short_round_trip",)),
    # A sitting with no operator (#1071).
    CoreMutant('absent-law-silence-continues', "Absent.lean", '| .unsaid, _ => .person',
               '| .unsaid, _ => .program',
               ('Calculus.Absent.program_only_when_said',)),
    CoreMutant('absent-law-person-forgotten', "Absent.lean", '| .person, _ => .person',
               '| .person, _ => .program',
               ('Calculus.Absent.fold_person',)),
    CoreMutant('absent-law-continues-any', "Absent.lean", 'if asked.resume && found.hadOperator then',
               'if asked.resume && found.hadOperator && false then',
               ('Calculus.Absent.continues_only_its_own', 'Calculus.Absent.first_reason_stable', 'Calculus.Absent.a_person_stays')),
    CoreMutant('absent-law-nested-starts', "Absent.lean", 'else if found.nested then',
               'else if found.nested && false then',
               ('Calculus.Absent.never_nested', 'Calculus.Absent.first_reason_stable')),
    CoreMutant('absent-law-writes-beside', "Absent.lean", 'else if asked.write && found.othersOpen then',
               'else if asked.write && found.othersOpen && false then',
               ('Calculus.Absent.write_needs_alone', 'Calculus.Absent.first_reason_stable')),
    CoreMutant('absent-law-plan-unasked', "Absent.lean", 'else if found.plan && !found.planAllowed then',
               'else if found.plan && !found.planAllowed && false then',
               ('Calculus.Absent.plan_needs_word', 'Calculus.Absent.first_reason_stable')),
    CoreMutant('absent-law-never-starts', "Absent.lean", '  else .go',
               '  else .refuse .nested',
               ('Calculus.Absent.plain_start_passes', 'Calculus.Absent.first_reason_stable')),
    CoreMutant('absent-law-giver-forgotten', "Absent.lean", '  | .program => false\n',
               '  | .program => operator\n',
               ('Calculus.Absent.programs_yes_never_counts', 'Calculus.Absent.approval_counts_iff')),
    CoreMutant('absent-law-picks-the-other-side', "Absent.lean", 'operator == hadOperator sat',
               'operator != hadOperator sat',
               ('Calculus.Absent.bare_resume_stays_on_its_side',)),
    CoreMutant('absent-law-handed-is-put', "Absent.lean", 'else if driven then .hand',
               'else if driven then .put',
               ('Calculus.Absent.hand_raises_nothing', 'Calculus.Absent.handed_is_never_taken')),
    CoreMutant('absent-law-hand-with-operator', "Absent.lean", 'if operator then .put else',
               'if operator && !driven then .put else',
               ('Calculus.Absent.hand_needs_absence', 'Calculus.Absent.operator_is_asked')),
    CoreMutant('absent-law-hand-without-a-caller', "Absent.lean", 'else if driven then .hand else .unanswered',
               'else if driven then .hand else .hand',
               ('Calculus.Absent.hand_needs_absence',)),
    CoreMutant('absent-law-counts-for-nobody', "Absent.lean", '  | _ => operator\n',
               '  | _ => true\n',
               ('Calculus.Absent.no_operator_no_allowance', 'Calculus.Absent.approval_counts_iff')),
    CoreMutant('authority-law-answer-over-no', "Authority.lean", '| .hold, .answer _ => 3',
               '| .hold, .answer _ => 5', ("Calculus.Authority.strength_le", "Calculus.Authority.wordAt_strength",)),
    CoreMutant('authority-law-open-yields', "Authority.lean", '| .hold, .mode .open => 3',
               '| .hold, .mode .open => 1', ("Calculus.Authority.open_refuses_only_by_no", "Calculus.Authority.top_mode", "Calculus.Authority.open_runs_free")),
    CoreMutant('authority-law-project-holds', "Authority.lean", '  | .hold => none\n  | _ => some ⟨w, .project, s⟩',
               '  | _ => some ⟨w, .project, s⟩', ("Calculus.Authority.guarded_needs_answer_or_open", "Calculus.Authority.made_hold", "Calculus.Authority.project_only_narrows",)),
    CoreMutant('authority-law-child-lacks-less', "Authority.lean", 'def lack (a : Act) : Said := ⟨.no, .parent, across (some a) .within .reserved⟩',
               'def lack (a : Act) : Said := ⟨.no, .parent, across (some a) .within .commit⟩', ('Calculus.Authority.child_free_needs_all', 'Calculus.Authority.lacking_is_denied', 'Calculus.Authority.attenuate_is_within',)),
    # child_free_needs_all and lent_is_asked stay true under this one: only their proofs break.
    CoreMutant('authority-law-lend-in-open', "Authority.lean", 'if m ≠ .open ∧ a ∈ askable then',
               'if a ∈ askable then', ('Calculus.Authority.attenuate_mem', 'Calculus.Authority.child_free_needs_all', 'Calculus.Authority.lacking_is_denied', 'Calculus.Authority.lent_is_asked', 'Calculus.Authority.lent_only_by_answer',)),
    # child_free_needs_all, lent_is_asked and lent_only_by_answer stay true under this one: only their proofs break.
    CoreMutant('authority-law-lend-any-act', "Authority.lean", 'if m ≠ .open ∧ a ∈ askable then',
               'if m ≠ .open then', ('Calculus.Authority.attenuate_mem', 'Calculus.Authority.attenuate_none', 'Calculus.Authority.child_free_needs_all', 'Calculus.Authority.lacking_is_denied', 'Calculus.Authority.lent_is_asked', 'Calculus.Authority.lent_only_by_answer',)),
    # attenuate_mem stays true under this one: only its proof breaks.
    CoreMutant('authority-law-lend-unbarred', "Authority.lean", 'asked a :: (if impliedAct a = true then [unfree] else [])',
               'asked a :: []', ('Calculus.Authority.attenuate_mem', 'Calculus.Authority.child_free_needs_all',)),
    # attenuate_mem stays true under this one: only its proof breaks.
    CoreMutant('authority-law-lend-unsaid', "Authority.lean", 'asked a :: (if impliedAct a = true then [unfree] else [])',
               '[]', ('Calculus.Authority.attenuate_mem', 'Calculus.Authority.child_free_needs_all', 'Calculus.Authority.lent_is_asked', 'Calculus.Authority.lent_only_by_answer',)),
    # child_free_needs_all and lent_only_by_answer stay true under this one: only their proofs break.
    CoreMutant('authority-law-lend-never-asks', "Authority.lean", 'asked a :: (if impliedAct a = true then [unfree] else [])',
               '[lack a]', ('Calculus.Authority.attenuate_mem', 'Calculus.Authority.child_free_needs_all', 'Calculus.Authority.lent_is_asked', 'Calculus.Authority.lent_only_by_answer',)),
    CoreMutant('authority-law-lend-holds', "Authority.lean", 'def asked (a : Act) : Said := ⟨.ask,',
               'def asked (a : Act) : Said := ⟨.hold,', ('Calculus.Authority.attenuate_never_holds', 'Calculus.Authority.lent_is_asked', 'Calculus.Authority.lent_only_by_answer',)),
    # guarded_needs_answer_or_open stays true under this one: only its proof breaks.
    CoreMutant('authority-law-confirm-skips-beyond', "Authority.lean", ',\n        ⟨.ask, .mode m, across (some .write) .beyond .beyond⟩]',
               ']', ('Calculus.Authority.guarded_needs_answer_or_open', 'Calculus.Authority.top_mode',)),
    CoreMutant('authority-law-confirm-asks-all-beyond', "Authority.lean", '⟨.ask, .mode m, across (some .write) .beyond .beyond⟩',
               '⟨.ask, .mode m, across none .beyond .beyond⟩', ('Calculus.Authority.top_mode',)),
    # open_refuses_only_by_no stays true under this one: only its proof breaks.
    CoreMutant('authority-law-free-run-unbarred', "Authority.lean", '| some b => ⟨.deny, b⟩',
               '| some _ => d', ("Calculus.Authority.held_names_its_grant", "Calculus.Authority.found_word", "Calculus.Authority.open_refuses_only_by_no")),
    # open_refuses_only_by_no and held_names_its_grant stay true under this one: only their proofs break.
    CoreMutant('authority-law-bar-only-a-pass', "Authority.lean", 'if d.word ≠ .deny ∧ freeRun',
               'if d.word = .pass ∧ freeRun', ("Calculus.Authority.held_names_its_grant", "Calculus.Authority.found_word", "Calculus.Authority.open_refuses_only_by_no")),
    CoreMutant('authority-law-reserved-implied', "Authority.lean", '[At.tree, .beyond, .guarded].map fun t => (a, t)',
               '[At.tree, .beyond, .guarded, .reserved].map fun t => (a, t)', ("Calculus.Authority.reserved_never_contains", "Calculus.Authority.open_runs_free",)),
    CoreMutant('authority-law-send-guarded', "Authority.lean", '| .send, _ => .beyond',
               '| .send, _ => .guarded', ("Calculus.Authority.top_sends",)),
    CoreMutant('authority-law-answer-every-rung', "Authority.lean", '⟨some e.act, e.far, e.far, beginning e.name, some e.call⟩⟩',
               '⟨some e.act, .within, e.far, beginning e.name, some e.call⟩⟩', ("Calculus.Authority.answer_is_exact", "Calculus.Authority.guarded_needs_answer_or_open")),
    CoreMutant('authority-law-implied-left-out', "Authority.lean", '[Act.read, .write, .reach, .commit, .push, .publish, .deliver, .gate, .plan].flatMap',
               '[Act.read, .write, .commit, .push, .publish, .deliver, .gate, .plan].flatMap', ("Calculus.Authority.off_bars_free",)),
    CoreMutant('authority-law-implied-too-much', "Authority.lean", '.publish, .deliver, .gate, .plan].flatMap',
               '.publish, .deliver, .gate, .plan, .fetch].flatMap', ("Calculus.Authority.others_never_contain",)),
    CoreMutant('authority-law-asked-is-held', "Authority.lean", '  | .ask => p\n',
               '  | .ask => { p with held := p.held ++ [n] }\n', ("Calculus.Authority.would_holds",)),
    CoreMutant('authority-law-dropped-is-held', "Authority.lean", '  | .deny => { p with dropped := p.dropped ++ [n] }',
               '  | .deny => { p with held := p.held ++ [n] }', ("Calculus.Authority.would_holds",)),
    CoreMutant('authority-law-asked-is-dropped', "Authority.lean", '  | .ask => p\n',
               '  | .ask => { p with dropped := p.dropped ++ [n] }\n', ("Calculus.Authority.would_holds",)),
    CoreMutant('authority-law-answer-any-call', "Authority.lean", 'beginning e.name, some e.call⟩⟩',
               'beginning e.name, none⟩⟩', ("Calculus.Authority.answer_is_exact", "Calculus.Authority.guarded_needs_answer_or_open",)),
    CoreMutant('authority-law-answer-any-name', "Authority.lean", 'beginning e.name, some e.call⟩⟩',
               '.any, some e.call⟩⟩', ("Calculus.Authority.answer_is_exact",)),
    CoreMutant('authority-law-session-any-name', "Authority.lean", 'beginning (e.name.take n), none⟩⟩',
               '.any, none⟩⟩', ("Calculus.Authority.answer_is_exact",)),
    CoreMutant('authority-law-answer-session-guarded', "Authority.lean", 'if Far.beyond.rank < e.far.rank then none',
               'if Far.reserved.rank < e.far.rank then none', ("Calculus.Authority.answer_is_exact", "Calculus.Authority.guarded_needs_answer_or_open",)),
    CoreMutant('authority-law-answer-every-act', "Authority.lean", '⟨some e.act, e.far, e.far, beginning e.name, some e.call⟩⟩',
               '⟨none, e.far, e.far, beginning e.name, some e.call⟩⟩', ("Calculus.Authority.answer_is_exact", "Calculus.Authority.guarded_needs_answer_or_open",)),
    CoreMutant('authority-law-nobody-said-it', "Authority.lean", '(strength s, ⟨wordOf s.word, s.by_⟩) else b',
               '(strength s, ⟨wordOf s.word, .nobody⟩) else b', ("Calculus.Authority.fold_spec",)),
    CoreMutant('authority-law-confirm-beyond', "Authority.lean", '⟨.ask, .mode m, across none .change .commit⟩',
               '⟨.ask, .mode m, across none .change .beyond⟩', ("Calculus.Authority.top_mode",)),
    CoreMutant('authority-law-flow-stops', "Authority.lean", '  | .flow => .commit\n',
               '  | .flow => .change\n', ("Calculus.Authority.top_mode",)),
    CoreMutant('authority-law-file-unclipped', "Authority.lean", 'if w = .hold then clip s .beyond else s',
               's', ("Calculus.Authority.guarded_needs_answer_or_open", "Calculus.Authority.own_file_stops_short", "Calculus.Authority.top_filed",)),
    CoreMutant('authority-law-would-asks', "Authority.lean", '  | .ask => p\n',
               '  | .ask => { p with asks := p.asks ++ [x.2] }\n', ("Calculus.Authority.would_keeps",)),
    CoreMutant('authority-law-absent-asks', "Authority.lean", 'else if d.word = .ask ∧ present = false then ⟨.deny, .noOperator⟩',
               'else if d.word = .pass ∧ present = false then ⟨.deny, .noOperator⟩', ("Calculus.Authority.decide_word", "Calculus.Authority.held_names_its_grant", "Calculus.Authority.open_refuses_only_by_no")),
    CoreMutant("web-law-widens", "Web.lean", "| some held => inOperator && held", "| some held => inOperator || held",
               ("Calculus.Web.allowed_iff", "Calculus.Web.allowed_never_widens",
                "Calculus.Web.no_operator_no_web", "Calculus.Web.project_only_narrows")),
    CoreMutant("web-law-no-operator", "Web.lean", "  | none => inOperator", "  | none => true",
               ("Calculus.Web.allowed_iff", "Calculus.Web.allowed_never_widens",
                "Calculus.Web.no_operator_no_web")),
    CoreMutant("web-law-cover-any", "Web.lean", "def covers (held call : Nat) : Bool := held == call",
               "def covers (held call : Nat) : Bool := true",
               ("Calculus.Web.covers_iff", "Calculus.Web.covers_other_origin")),
    CoreMutant("web-law-saw", "Web.lean", "def saw (_ _ : Bool) : Bool := false",
               "def saw (r _ : Bool) : Bool := r", ("Calculus.Web.web_never_saw",)),
    CoreMutant("commit-law-no-write", "Commit.lean", "if held .write = false ∨ held .commit = false then",
               "if held .commit = false then", ("Calculus.Commit.admit_inv",)),
    CoreMutant("commit-law-no-grant", "Commit.lean", "if held .write = false ∨ held .commit = false then",
               "if held .write = false then", ("Calculus.Commit.admit_inv",)),
    CoreMutant("commit-law-reserved", "Commit.lean", "  | .reserved => some .reserved",
               "  | .reserved => none", ("Calculus.Commit.pathsFlaw_none",)),
    CoreMutant("commit-law-empty", "Commit.lean", "if paths = [] then some .empty else",
               "if paths = [] then none else", ("Calculus.Commit.pathsFlaw_none",)),
    CoreMutant("commit-law-moves-a-branch", "Commit.lean", "else if f.exists' then some .exists' else none",
               "else none", ("Calculus.Commit.branchFlaw_none",)),
    CoreMutant("report-law-off-asks", "Report.lean", "if s = .off then .refuse .off",
               "if s = .off then .ask", ("Calculus.Report.report_off_never_sends", "Calculus.Report.report_sending_refuses",
                                        "Calculus.Report.report_asks_only_unanswered")),
    CoreMutant("report-law-ask-sends", "Report.lean", "then .ask else .send", "then .send else .send", ("Calculus.Report.report_send_iff",)),
    CoreMutant("report-law-denied", "Report.lean", "  else if f.denied then .refuse .denied\n", "",
               ("Calculus.Report.report_send_iff",)),
    CoreMutant("report-law-not-ours", "Report.lean", "if f.ours = false then .refuse .notOurs",
               "if f.ours = false ∧ s ≠ .held then .refuse .notOurs", ("Calculus.Report.report_send_iff",)),
    CoreMutant("report-law-sending", "Report.lean", "    | .sending => .refuse .unresolved\n",
               "    | .sending => .send\n", ("Calculus.Report.report_send_iff", "Calculus.Report.report_sending_refuses")),
    CoreMutant("report-law-twice", "Report.lean", "    | .sent | .known | .dropped => .refuse .closed",
               "    | .sent | .known | .dropped => .send", ("Calculus.Report.report_send_iff",)),
    CoreMutant("report-law-opened-unrecorded", "Life.lean", "  | .opened, .sending => .clean\n", "",
               ("Calculus.Report.report_send_is_a_move",)),
    CoreMutant("report-law-opened-unknown", "Life.lean", "  | .opened, .known => .clean\n", "",
               ("Calculus.Life.report_known_only_unsent",)),
    CoreMutant("report-law-sending-known", "Life.lean", "  | .opened, .known => .clean\n",
               "  | .opened, .known => .clean\n  | .sending, .known => .clean\n",
               ("Calculus.Life.report_known_only_unsent",)),
    CoreMutant("report-law-secret-held", "Report.lean", "if (s = .ask ∨ f.secret = true) ∧", "if s = .ask ∧",
               ("Calculus.Report.report_send_iff",)),
    CoreMutant("commit-law-other-digest", "Commit.lean", "  | some (.once d) => d == c.digest",
               "  | some (.once _) => true", ("Calculus.Commit.commit_exactly_approved",)),
    CoreMutant("commit-law-once-ignored", "Commit.lean", "  | some (.once d) => d == c.digest",
               "  | some (.once _) => false", ("Calculus.Commit.asked_then_admitted", "Calculus.Commit.commit_exactly_approved")),
    CoreMutant("commit-law-session-answers-rule", "Commit.lean", "decide (site = .pass) && covers b",
               "covers b", ("Calculus.Commit.commit_exactly_approved",)),
    CoreMutant("commit-law-session-any-branch", "Commit.lean", "  | .commit, some on => held == on",
               "  | .commit, some _ => true", ("Calculus.Commit.commit_cover_iff",)),
    CoreMutant("commit-law-push-by-commit", "Commit.lean", "  | .push, _, publish => publish",
               "  | .push, commit, _ => commit", ("Calculus.Commit.commit_never_publishes",)),
    CoreMutant("commit-law-commit-by-publish", "Commit.lean", "  | .commit, commit, _ => commit",
               "  | .commit, _, publish => publish", ("Calculus.Commit.commit_governs_commit",)),
    CoreMutant("commit-law-deny-lifted", "Commit.lean", "  if site = .deny then .refuse .rule\n  else if standing = .off then .refuse .off",
               "  if standing = .off then .refuse .off", ("Calculus.Commit.asked_then_admitted", "Calculus.Commit.commit_deny_stays", "Calculus.Commit.commit_exactly_approved", "Calculus.Commit.commit_no_operator_never_asks", "Calculus.Commit.commit_off_stays")),
    CoreMutant("commit-law-off-asks", "Commit.lean", "  else if standing = .off then .refuse .off\n",
               "", ("Calculus.Commit.asked_then_admitted", "Calculus.Commit.commit_exactly_approved", "Calculus.Commit.commit_no_operator_never_asks", "Calculus.Commit.commit_off_stays")),
    CoreMutant("commit-law-asks-nobody", "Commit.lean", "  else if present then .ask\n  else .refuse .operator",
               "  else .ask", ("Calculus.Commit.commit_exactly_approved", "Calculus.Commit.commit_no_operator_never_asks")),
    CoreMutant("commit-law-ask-is-held", "Commit.lean", "site = .pass ∧ standing = .held then .commit",
               "site = .pass ∧ standing = .ask then .commit", ("Calculus.Commit.commit_exactly_approved", "Calculus.Commit.project_never_admits_more")),
    CoreMutant("approval-law-confirm-holds-commit", "Approval.lean", "  | .change, .auto => .held",
               "  | .change, .auto => .held\n  | .commit, .confirm => .held", ("Calculus.Approval.confirm_asks_commit", "Calculus.Approval.mode_monotone",)),
    CoreMutant('model-law-profile-name-widens', "Model.lean", '  else (row allowed m).bind fun e => if opens e then some e else none',
               '  else some ((row allowed m).getD s.takes)',
               ("Calculus.Model.effort_within", "Calculus.Model.never_outside_allowed", "Calculus.Model.others_exact", "Calculus.Model.project_never_widens", "Calculus.Model.project_only_keeps_named", "Calculus.Model.usable_unlisted",)),
    CoreMutant('model-law-project-joins', "Model.lean", '⟨a.unset && b.unset, fun e => a.has e && b.has e⟩',
               '⟨a.unset || b.unset, fun e => a.has e || b.has e⟩',
               ("Calculus.Model.both_exact", "Calculus.Model.project_only_keeps_named",)),
    CoreMutant('model-law-project-omission-keeps', "Model.lean", '| none => if mine.model = keep then some mine.efforts else none',
               '| none => some mine.efforts',
               ("Calculus.Model.kept_within", "Calculus.Model.project_never_widens", "Calculus.Model.project_only_keeps_named", "Calculus.Model.row_narrow",)),
    CoreMutant('model-law-spawn-replaced', "Model.lean", '    | none => .refused .spawnModel',
               '    | none => .use s.model (own s allowed) .session false',
               ("Calculus.Model.pickModel_usable", "Calculus.Model.spawn_outside_refused", "Calculus.Model.spawn_over_profile_over_session",)),
    CoreMutant('model-law-profile-over-spawn', "Model.lean", 'match pickModel spawn.model profile.model s allowed strict with',
               'match pickModel profile.model spawn.model s allowed strict with',
               ("Calculus.Model.choose_use", "Calculus.Model.profile_outside_falls_back", "Calculus.Model.spawn_effort_refused", "Calculus.Model.spawn_outside_refused", "Calculus.Model.spawn_over_profile_over_session", "Calculus.Model.strict_refuses_a_profile",)),
    CoreMutant('model-law-effort-unchecked', "Model.lean", '      if takes set w then .use m (sent w) source dropped false\n      else refusal .spawnEffort s allowed',
               '      .use m (sent w) source dropped false',
               ("Calculus.Model.choose_use", "Calculus.Model.refusal_names_the_set", "Calculus.Model.spawn_effort_refused", "Calculus.Model.spawn_over_profile_over_session",)),
    CoreMutant('model-law-strict-inverted', "Model.lean", '        if strict then .refused .profileModel',
               '        if !strict then .refused .profileModel',
               ("Calculus.Model.profile_outside_falls_back", "Calculus.Model.strict_refuses_a_profile",)),
    CoreMutant('model-law-unnamed-states-none', "Model.lean", '  if m = s.model then .session\n  else if takes set s.effort',
               '  if m = s.model then .unset\n  else if takes set s.effort',
               ("Calculus.Model.effort_within", "Calculus.Model.inherit_when_unnamed", "Calculus.Model.inherited_keeps_the_session", "Calculus.Model.profile_outside_falls_back",)),
    CoreMutant('model-law-refusal-empty', "Model.lean", '.refused why (own s allowed) (others s allowed)',
               '.refused why (own s allowed) []',
               ("Calculus.Model.refusal_names_the_set",)),
    CoreMutant('model-law-names-only-the-session', "Model.lean", '  if r.model = s.model then none\n  else (usable',
               '  if r.model ≠ s.model then none\n  else (usable',
               ("Calculus.Model.others_exact",)),
    CoreMutant('model-law-open-forgets-unset', "Model.lean", 'def opens (set : Efforts) : Bool := set.unset || efforts.any set.has',
               'def opens (set : Efforts) : Bool := efforts.any set.has',
               ("Calculus.Model.opens_iff",)),
    CoreMutant('model-law-least-ignores-the-set', "Model.lean", '  match efforts.find? set.has with',
               '  match efforts.find? (fun _ => true) with',
               ("Calculus.Model.takes_least",)),
    CoreMutant('model-law-row-takes-all', "Model.lean", '  | r :: rest, m => if r.model = m then some r.efforts else row rest m',
               '  | r :: rest, m => if r.model = m then some ⟨true, fun _ => true⟩ else row rest m',
               ("Calculus.Model.row_mem", "Calculus.Model.row_narrow",)),
    CoreMutant('model-law-kept-takes-all', "Model.lean", '    | none => if mine.model = keep then some mine.efforts else none',
               '    | none => if mine.model = keep then some ⟨true, fun _ => true⟩ else none',
               ("Calculus.Model.kept_within",)),
    CoreMutant('model-law-own-ignores-the-row', "Model.lean", '  if m = s.model then some (own s allowed)',
               '  if m = s.model then some s.takes',
               ("Calculus.Model.own_is_usable", "Calculus.Model.pickModel_usable", "Calculus.Model.project_never_widens", "Calculus.Model.refusal_names_the_set",)),
    CoreMutant('model-law-picks-other-efforts', "Model.lean", '    | some e => .use m e .spawn false',
               '    | some _ => .use m s.takes .spawn false',
               ("Calculus.Model.pickModel_usable",)),
    CoreMutant('model-law-profile-effort-strays', "Model.lean", '  | some named => if named = m then profile.effort else none',
               '  | some _ => profile.effort',
               ("Calculus.Model.profile_outside_falls_back", "Calculus.Model.profiles_only_its_model",)),
    CoreMutant('model-law-sent-drops-the-word', "Model.lean", '  | .word e => .word e\n  | .unset => .unset\n  | .other => .unset',
               '  | .word _ => .unset\n  | .unset => .unset\n  | .other => .unset',
               ("Calculus.Model.takes_sent",)),
    CoreMutant("grants-law-join", "Grants.lean", "fun e => asked e && parent e", "fun e => asked e || parent e",
               ("Calculus.Grants.meet_exact", "Calculus.Grants.lend_narrow", "Calculus.Grants.lend_then_give_back",
                "Calculus.Grants.plan_needs_ask_and_parent")),
    CoreMutant("grants-law-any-parent", "Grants.lean",
               "if parent .spawn then some (meet asked parent) else none", "some (meet asked parent)",
               ("Calculus.Grants.grants_narrow", "Calculus.Grants.never_more_than_asked",
                "Calculus.Grants.spawn_needs_spawn")),
    CoreMutant('grants-law-plan-copied', "Grants.lean", 'if e = .plan then false else parent e', 'if e = .plan then true else parent e',
               ('Calculus.Grants.lend_narrow', 'Calculus.Grants.one_plan_writer')),
    CoreMutant('grants-law-give-back-forgets', "Grants.lean", 'if e = .plan then kept .plan || kid .plan else kept e', 'if e = .plan then kept .plan else kept e',
               ('Calculus.Grants.lend_then_give_back',)),
    CoreMutant('grants-law-within-ignores', "Grants.lean", 'if held e then site else .deny', 'if held e then site else site',
               ('Calculus.Grants.call_within_grants', 'Calculus.Grants.pass_needs_grant',
                'Calculus.Grants.request_outside_denied', 'Calculus.Grants.request_within_askable')),
    CoreMutant('grants-law-kb-gate-is-read', "Grants.lean", '| .kb, .gate => .gate', '| .kb, .gate => .kb',
               ('Calculus.Grants.kb_is_three_effects',)),
    CoreMutant('grants-law-ask-ignored', "Grants.lean", 'let kid := meet asked parent', 'let kid := meet (fun _ => true) parent',
               ('Calculus.Grants.lend_narrow', 'Calculus.Grants.lend_then_give_back', 'Calculus.Grants.plan_needs_ask_and_parent')),
    CoreMutant('grants-law-skill-is-plan', "Grants.lean", '| .skill, _ => .skill', '| .skill, _ => .plan',
               ('Calculus.Grants.plan_effect_is_a_plan_verb',)),
    CoreMutant('grants-law-askable-copied', "Grants.lean", 'then some (meet asked parentAskable) else none', 'then some parentAskable else none',
               ('Calculus.Grants.askable_narrow',)),
    CoreMutant('grants-law-request-ignores', "Grants.lean", 'def requestWithin (site : Decision) (askable : Grants) (e : Effect) : Decision :=\n  within site askable e', 'def requestWithin (site : Decision) (askable : Grants) (e : Effect) : Decision :=\n  site',
               ('Calculus.Grants.request_within_askable', 'Calculus.Grants.request_outside_denied')),
    CoreMutant('grants-law-lend-any-parent', "Grants.lean", 'if parent .spawn then\n    let kid := meet asked parent', 'if True then\n    let kid := meet asked parent',
               ('Calculus.Grants.lend_needs_spawn',)),
    CoreMutant('fleet-law-lend-over-other', "Fleet.lean", '    | .other => .refuse', '    | .other => .lend',
               ('Calculus.Fleet.one_writer', 'Calculus.Fleet.shared_taken_refuses',)),
    CoreMutant('fleet-law-own-no-may', "Fleet.lean", 'else if may = false then .refuse', 'else if false then .refuse',
               ('Calculus.Fleet.own_needs_ask_and_may',)),
    CoreMutant('fleet-law-fresh-repeats', "Fleet.lean", 'else some (last + 1)', 'else some last',
               ('Calculus.Fleet.own_tree_is_fresh',)),
    CoreMutant('fleet-law-adopt-moved', "Fleet.lean", 'else if baseAncestor = false then .baseMoved', 'else if false then .baseMoved',
               ('Calculus.Fleet.adopt_needs_base', 'Calculus.Fleet.taking_needs_all',)),
    CoreMutant('fleet-law-adopt-twice', "Fleet.lean", 'if done = true then .again', 'if false then .again',
               ('Calculus.Fleet.adopt_needs_base', 'Calculus.Fleet.adopt_once', 'Calculus.Fleet.taking_needs_all',)),
    CoreMutant('fleet-law-adopt-never-applies', "Fleet.lean", '  else .apply', '  else .conflict',
               ('Calculus.Fleet.adopt_refusal_is_not_apply',)),
    CoreMutant('load-law-stale-meets', "Load.lean", '| .declared, .load d => decide (d = .same)', '| .declared, .load d => decide (d ≠ .absent)',
               ('Calculus.Load.stale_load_never_meets',)),
    CoreMutant('load-law-nameonly-meets', "Load.lean", '| .declared, .load d => decide (d = .same)', '| .declared, .load d => true',
               ('Calculus.Load.stale_load_never_meets', 'Calculus.Load.load_needs_bytes',)),
    CoreMutant('load-law-partial-read-meets', "Load.lean", '| .declared, .read d whole => decide (d = .same) && whole', '| .declared, .read d whole => decide (d = .same)',
               ('Calculus.Load.partial_read_never_meets',)),
    CoreMutant('load-law-whole-read-misses', "Load.lean", '| .declared, .read d whole => decide (d = .same) && whole', '| .declared, .read d whole => false',
               ('Calculus.Load.whole_read_meets',)),
    CoreMutant('load-law-unreadable-meets', "Load.lean", '| .unreadable, _, _ => .unknown', '| .unreadable, _, c => search true c',
               ('Calculus.Load.unreadable_declaration_unknown',)),
    CoreMutant('load-law-undeclared-reads', "Load.lean", '| .undeclared, _ => false', '| .undeclared, .read _ _ => true\n  | .undeclared, _ => false',
               ('Calculus.Load.undeclared_unchanged',)),
    CoreMutant('attempt-law-found-ignores-rivals', "Attempt.lean", 'else if candidates = 1 ∧ rivals = 0 then .one', 'else if candidates = 1 then .one',
               ('Calculus.Attempt.found_exact', 'Calculus.Attempt.found_never_guesses',)),
    CoreMutant('attempt-law-close-any', "Attempt.lean", 'if candidates = 1 ∧ rivals = 0 then .filed else .refused', 'if candidates = 1 ∧ rivals = 0 then .filed else .filed',
               ('Calculus.Attempt.reconcile_needs_one', 'Calculus.Attempt.reconcile_is_found',)),
    CoreMutant('attempt-law-abandon-files', "Attempt.lean", '| .abandon => .failed', '| .abandon => .filed',
               ('Calculus.Attempt.reconcile_needs_one', 'Calculus.Attempt.abandon_never_files',)),
    CoreMutant('attempt-law-open-ok', "Attempt.lean", 'if open_ > 0 then false', 'if open_ > 99 then false',
               ('Calculus.Attempt.open_blocks', 'Calculus.Attempt.continue_needs_all',)),
    CoreMutant('attempt-law-missing-ok', "Attempt.lean", 'else if present = false then decide (intents = 0)', 'else if present = false then true',
               ('Calculus.Attempt.missing_is_a_gap_only_with_intent', 'Calculus.Attempt.continue_needs_all',)),
    CoreMutant('audit-end-law-outlives', "AuditEnd.lean", 'if day ≤ last then .audit else .enforce', 'if day ≤ last then .audit else .audit',
               ('Calculus.AuditEnd.audit_lapses',)),
    CoreMutant('audit-end-law-off-by-one', "AuditEnd.lean", 'if day ≤ last then .audit else .enforce', 'if day < last then .audit else .enforce',
               ('Calculus.AuditEnd.audit_lapses', 'Calculus.AuditEnd.audit_within_unchanged',)),
    CoreMutant('audit-end-law-unknown-audits', "AuditEnd.lean", '| .audit, _, _ => .enforce', '| .audit, _, _ => .audit',
               ('Calculus.AuditEnd.unknown_day_enforces',)),
    CoreMutant('audit-end-law-enforce-audits', "AuditEnd.lean", '| .enforce, _, _ => .enforce', '| .enforce, _, _ => .audit',
               ('Calculus.AuditEnd.enforce_unchanged', 'Calculus.AuditEnd.bound_only_narrows',)),
    CoreMutant('after-law-unjudged-dropped', "After.lean", 'taken.getD i false && !(judged.getD i false)', 'taken.getD i false && false',
               ('Calculus.After.mem_reported',)),
    CoreMutant('after-law-outside-reported', "After.lean", '(List.range taken.length).filter fun i => taken.getD i false\n\n', '(List.range taken.length).filter fun i => true\n\n',
               ('Calculus.After.unjudged_write_is_reported', 'Calculus.After.report_whole_iff',)),
    CoreMutant('after-law-judged-elsewhere-covers', "After.lean", '(List.range taken.length).filter fun i => judged.getD i false\n\n', '(List.range taken.length).filter fun i => true\n\n',
               ('Calculus.After.unjudged_write_is_reported', 'Calculus.After.report_whole_iff',)),
    CoreMutant('after-law-missing-state-clean', "After.lean", 'search (before && after) (decide', 'search (before || after) (decide',
               ('Calculus.After.clean_needs_both_states',)),
    CoreMutant('after-law-owed-unfound', "After.lean", 'search (before && after) (decide (owed ≠ 0))', 'search (before && after) (decide (owed > 1))',
               ('Calculus.After.clean_needs_both_states', 'Calculus.After.owed_is_found',)),
    CoreMutant('after-law-audit-refuses', "AuditEnd.lean", '  | .audit, _ => .pass', '  | .audit, d => d',
               ('Calculus.After.after_never_refuses',)),
    CoreMutant('stopscope-law-doubt-drops', "StopScope.lean", '  | .within, .doubt => true', '  | .within, .doubt => false',
               ('Calculus.StopScope.left_out_needs_whole',)),
    CoreMutant('stopscope-law-any-actor', "StopScope.lean", 'ls.any fun l => l.1 == .within && l.2 == .takes', 'ls.any fun l => l.2 == .takes',
               ('Calculus.StopScope.stop_scope_by_subtree',)),
    CoreMutant('stopscope-law-partial-whole', "StopScope.lean", 'search (whole && !anyDoubt ls) (found ls)', 'search (!anyDoubt ls) (found ls)',
               ('Calculus.StopScope.stop_scope_doubt_keeps_rule', 'Calculus.StopScope.left_out_needs_whole',)),
    CoreMutant('stopscope-law-unscoped-judged', "StopScope.lean", 'else Site.applies .yes .no', 'else Site.applies .no .no',
               ('Calculus.StopScope.unscoped_stop_unchanged',)),
    CoreMutant('stopscope-law-out-spends', "StopScope.lean", '(if here then blocked + 1 else blocked) else blocked', '(if here then blocked + 1 else blocked) else blocked + 1',
               ('Calculus.StopScope.left_out_changes_no_other_rule',)),
    CoreMutant('stopscope-law-swaps-join', "StopScope.lean", 'if inScope keyed fact then (others || here) else others', 'if inScope keyed fact then others else (others || here)',
               ('Calculus.StopScope.scoped_stop_only_narrows', 'Calculus.StopScope.left_out_changes_no_other_rule',)),
    CoreMutant('stopscope-law-no-witness', "StopScope.lean", 'search (whole && !anyDoubt ls) (found ls)', 'search (whole && !anyDoubt ls) false',
               ('Calculus.StopScope.stop_scope_witness_enough', 'Calculus.StopScope.left_out_needs_whole',)),
    CoreMutant('stop-law-without-agents-everyone', "StopActor.lean", 'if hasAgents then Site.applies included excluded else main', 'if hasAgents then Site.applies included excluded else true',
               ('Calculus.StopActor.stop_without_agents_main_only',)),
    CoreMutant('stop-law-doubt-drops', "StopActor.lean", 'if hasAgents then Site.applies included excluded else main', 'if hasAgents then Site.applies included .yes else main',
               ('Calculus.StopActor.stop_scope_told', 'Calculus.StopActor.child_stop_doubt_keeps_rule',)),
    CoreMutant('stop-law-sets-erase-others', "StopActor.lean", 'cs.filter (fun c => c.actor ≠ a) ++ [⟨a, n⟩]', '[⟨a, n⟩]',
               ('Calculus.StopActor.blocks_are_apart', 'Calculus.StopActor.count_set',)),
    CoreMutant('stop-law-audit-spends', "StopActor.lean", '| .audit, _, n => n\n', '| .audit, _, n => n + 1\n',
               ('Calculus.StopActor.audit_spends_no_actor_block',)),
    CoreMutant('stop-law-block-past-limit', "StopActor.lean", 'unmet && decide (blocked < limit)', 'unmet && decide (blocked ≤ limit)',
               ('Calculus.StopActor.child_block_bounded',)),
    CoreMutant('stop-law-main-dropped', "StopActor.lean", 'if hasAgents then Site.applies included excluded else main', 'if hasAgents then Site.applies included excluded else false',
               ('Calculus.StopActor.stop_main_unchanged', 'Calculus.StopActor.stop_without_agents_main_only',)),
    CoreMutant('stop-law-count-off', "StopActor.lean", 'cs.filter (fun c => c.actor ≠ a) ++ [⟨a, n⟩]', 'cs.filter (fun c => c.actor ≠ a) ++ [⟨a, n + 1⟩]',
               ('Calculus.StopActor.count_set',)),
    CoreMutant('stop-law-enforce-double', "StopActor.lean", '| .enforce, here, n => if here then n + 1 else n', '| .enforce, here, n => if here then n + 2 else n',
               ('Calculus.StopActor.enforce_spends_own_block',)),
    CoreMutant('stop-law-quiet-stop-forgets', "StopActor.lean", 'if blockAgain unmet (countOf cs a) limit then spendFor cs a .enforce true else cs', 'if blockAgain unmet (countOf cs a) limit then spendFor cs a .enforce true else []',
               ('Calculus.StopActor.rounds_are_apart', 'Calculus.StopActor.child_block_bounded',)),
    CoreMutant('flow-law-pass-compiles', "Flow.lean", '    | .deny => .deny\n    | .block => .deny', '    | .deny => .pass\n    | .block => .deny',
               ('Calculus.Flow.compiled_never_passes', 'Calculus.Flow.compiled_pass_iff',)),
    CoreMutant('flow-law-ignores-match', "Flow.lean", 'if !matched || allMet then .pass', 'if allMet then .pass',
               ('Calculus.Flow.compiled_pass_iff',)),
    CoreMutant('flow-law-drops-require', "Flow.lean", '      scope := r.scope, require := r.require }\n\n/-- What a rule that matched', '      scope := r.scope, require := [] }\n\n/-- What a rule that matched',
               ('Calculus.Flow.rowRule_some',)),
    CoreMutant('flow-law-stop-gains-scope', "Flow.lean", '      scope := r.scope, require := r.require }\n\n/-- What a rule that matched', '      scope := r.scope ++ [0], require := r.require }\n\n/-- What a rule that matched',
               ('Calculus.Flow.rowRule_some',)),
    CoreMutant('flow-law-actor-scoped', "Flow.lean", 'else if r.place = .before ∧ r.agents = true then none', 'else if r.place = .stop ∧ r.agents = true then none',
               ('Calculus.Flow.rowRule_some',)),
    CoreMutant('flow-law-endless-audit', "Flow.lean", 'else if r.audited = true ∧ r.bound = none then none', 'else if False then none',
               ('Calculus.Flow.rowRule_some',)),
    CoreMutant('flow-law-stop-denies', "Flow.lean", '  | .stop, _ => .block', '  | .stop, _ => .deny',
               ('Calculus.Flow.compiled_act',)),
    CoreMutant('flow-law-actor-narrows', "Flow.lean", 'else Site.applies .yes .no', 'else Site.applies .no .no',
               ('Calculus.Flow.row_reaches_every_actor',)),
    CoreMutant('valued-law-yes', "RuleScope.lean", 'else if listedIn doubts listed words then .unknown', 'else if listedIn doubts listed words then .yes',
               ('Calculus.valued_word_is_doubt',)),
    CoreMutant('valued-law-exact-misses', "RuleScope.lean", 'if listedIn names listed words then .yes\n  else if listedIn doubts', 'if listedIn names listed words then .unknown\n  else if listedIn doubts',
               ('Calculus.exact_word_unchanged', 'Calculus.no_valued_word_unchanged',)),
    CoreMutant('left-law-ignores-left', "LeftMember.lean", 'if left && names then .undecided else b', 'if names then .undecided else b',
               ('Calculus.no_left_unchanged',)),
    CoreMutant('valued-law-absent-is-no', "RuleScope.lean", '  else hasWord names listed words\n', '  else .no\n',
               ('Calculus.no_valued_word_unchanged', 'Calculus.unread_never_excludes_has',)),
    CoreMutant('left-law-passes-closed', "LeftMember.lean", 'if left && names then .undecided else b', 'if left && names then .noMatch else b',
               ('Calculus.left_never_passes_closed',)),
    CoreMutant('left-law-drops-refusal', "LeftMember.lean", '| .judged .deny, _, _ => .judged .deny', '| .judged .deny, _, _ => .undecided',
               ('Calculus.left_open_unchanged', 'Calculus.no_left_unchanged', 'Calculus.refusal_survives_left',)),
    CoreMutant('left-law-open-changes', "LeftMember.lean", 'if left && names then .undecided else b', 'if left && names then .judged .deny else b',
               ('Calculus.left_open_unchanged',)),
    CoreMutant('census-law-empty-implies', "Census.lean", '(if present = [] then [] else [sessionStart])', '[sessionStart]',
               ('Calculus.Census.implied_is_closed', 'Calculus.Census.mem_implied',)),
    CoreMutant('census-law-present-is-hole', "Census.lean", '((implied present).filter (· ∉ present)).eraseDups', '((implied present).filter (· ∈ present)).eraseDups',
               ('Calculus.Census.holes_mem_iff',)),
    CoreMutant('census-law-no-start-implied', "Census.lean", '(if present = [] then [] else [sessionStart])', '[]',
               ('Calculus.Census.implied_is_closed', 'Calculus.Census.mem_implied',)),
    CoreMutant('closeddone-law-unclean-asked', "ClosedDone.lean", 'if open_ && clean then .no else .yes', 'if open_ then .no else .yes',
               ('Calculus.ClosedDone.unclean_close_not_asked',)),
    CoreMutant('closeddone-law-owing-asked', "ClosedDone.lean", '  | .no => .yes\n  | .yes', '  | .no => .no\n  | .yes',
               ('Calculus.ClosedDone.owing_run_met',)),
    CoreMutant('closeddone-law-unread-met', "ClosedDone.lean", '  | .unknown => .unknown\n  | .no', '  | .unknown => .yes\n  | .no',
               ('Calculus.ClosedDone.unread_plan_never_met',)),
    CoreMutant('closeddone-law-finished-met', "ClosedDone.lean", 'if open_ && clean then .no else .yes', 'if open_ && clean then .yes else .yes',
               ('Calculus.ClosedDone.finished_open_never_met',)),
    CoreMutant('wholefact-law-hole-is-whole', "Census.lean", 'if started && holes == 0 then .yes else .no', 'if started then .yes else .no',
               ('Calculus.Census.whole_iff_no_hole', 'Calculus.Census.hole_never_whole',)),
    CoreMutant('wholefact-law-missing-start-is-whole', "Census.lean", 'if started && holes == 0 then .yes else .no', 'if holes == 0 then .yes else .no',
               ('Calculus.Census.whole_iff_no_hole', 'Calculus.Census.no_start_never_whole',)),
    CoreMutant('wholefact-law-unread-is-whole', "Census.lean", '    | .failed => .unknown', '    | .failed => .yes',
               ('Calculus.Census.hole_never_whole', 'Calculus.Census.no_start_never_whole', 'Calculus.Census.unread_marks_unknown',)),
    CoreMutant('wholefact-law-unnamed-is-whole', "Census.lean", '  | .unnamed => .unknown', '  | .unnamed => .yes',
               ('Calculus.Census.hole_never_whole', 'Calculus.Census.no_start_never_whole', 'Calculus.Census.unnamed_never_whole',)),
    CoreMutant('wholefact-law-no-agent-asked', "Census.lean", '  | .noAgent => .yes', '  | .noAgent => .unknown',
               ('Calculus.Census.no_agent_not_asked',)),
    CoreMutant('fleet-law-taking-any-caller', "Fleet.lean", 'if theirs = false then .notTheirs', 'if false then .notTheirs',
               ('Calculus.Fleet.taking_needs_all', 'Calculus.Fleet.only_the_parent_takes',)),
    CoreMutant('fleet-law-taking-running', "Fleet.lean", 'else if ended = false then .running', 'else if false then .running',
               ('Calculus.Fleet.taking_needs_all', 'Calculus.Fleet.running_is_not_taken',)),
    CoreMutant('fleet-law-lender-keeps', "Fleet.lean", 'granted && (ownTree || holdsShared)', 'granted',
               ('Calculus.Fleet.write_needs_tree',)),
    CoreMutant('crawl-law-token-expiry-reversed', "Crawl.lean", '| .token ttl => !expired now seen ttl', '| .token ttl => expired now seen ttl',
               ('Calculus.Crawl.unexpired_token',)),
    CoreMutant('crawl-law-default-expiry-reversed', "Crawl.lean", '| .default ttl => !expired now seen ttl', '| .default ttl => expired now seen ttl',
               ('Calculus.Crawl.unexpired_default',)),
    CoreMutant('crawl-law-reuse-any-copy', "Crawl.lean", '    | some seen => unexpired seen life now', '    | some seen => true',
               ('Calculus.Crawl.reuse_iff_unexpired', 'Calculus.Crawl.offline_never_fetches',)),
    CoreMutant('crawl-law-fetch-offline', "Crawl.lean", 'else if offline = true then .miss', 'else if false then .miss',
               ('Calculus.Crawl.offline_never_fetches',)),
    CoreMutant('crawl-law-reuse-at-run-clock', "Crawl.lean", '  | .reuse => stored', '  | .reuse => some now',
               ('Calculus.Crawl.reuse_keeps_seen', 'Calculus.Crawl.seen_of_action',)),
    CoreMutant('crawl-law-write-over-other', "Crawl.lean", '  | .other => .conflict', '  | .other => .write',
               ('Calculus.Crawl.publish_never_replaces', 'Calculus.Crawl.kept_names_fetched',)),
    CoreMutant('crawl-law-kept-without-record', "Crawl.lean", 'if recordSame = false then .error', 'if false then .error',
               ('Calculus.Crawl.kept_names_fetched',)),
    CoreMutant('crawl-law-kept-is-incomplete', "Crawl.lean", '    | .kept => acc', '    | .kept => .incomplete',
               ('Calculus.Crawl.worse_whole',)),
    CoreMutant('crawl-law-error-is-incomplete', "Crawl.lean", '  | _ => match o with\n    | .error => .error', '  | _ => match o with\n    | .error => .incomplete',
               ('Calculus.Crawl.worse_error',)),
    CoreMutant('crawl-law-exit-starts-incomplete', "Crawl.lean", 'l.foldl worse .whole', 'l.foldl worse .incomplete',
               ('Calculus.Crawl.exit_zero_iff_whole',)),
    CoreMutant('crawl-law-robots-forbids-goes', "Crawl.lean", '  | .forbids => some .denied', '  | .forbids => none',
               ('Calculus.Crawl.robots_go_iff',)),
    CoreMutant('crawl-law-robots-failed-kept', "Crawl.lean", '  | .failed => some .unavailable', '  | .failed => some .kept',
               ('Calculus.Crawl.robots_stop_unfetched', 'Calculus.Crawl.robots_stop_incomplete')),
    CoreMutant('crawl-law-follow-unlisted', "Crawl.lean", 'listed && decide (hops < max)', 'decide (hops < max)',
               ('Calculus.Crawl.follow_iff',)),
    CoreMutant('crawl-law-follow-over-budget', "Crawl.lean", 'listed && decide (hops < max)', 'listed && decide (hops ≤ max)',
               ('Calculus.Crawl.follow_iff',)),
    CoreMutant('crawl-law-within-strict', "Crawl.lean", 'def within (len cap : Nat) : Bool := decide (len ≤ cap)', 'def within (len cap : Nat) : Bool := decide (len < cap)',
               ('Calculus.Crawl.within_iff',)),
    CoreMutant("mail-law-first-wins", "Mail.lean", "  if live = 1 then .queue\n  else if 1 < live then .ambiguous",
               "  if 1 ≤ live then .queue\n  else if 1 < live then .ambiguous",
               ("Calculus.Mail.route_exact", "Calculus.Mail.ambiguous_refused")),
    CoreMutant("mail-law-ended-queues", "Mail.lean", "  else if 0 < ended then .ended", "  else if 0 < ended then .queue",
               ("Calculus.Mail.ended_bounces", "Calculus.Mail.route_exact")),
    CoreMutant("mail-law-unknown-ended", "Mail.lean", "  else if 0 < ended then .ended\n  else .unknown",
               "  else if 0 < ended then .ended\n  else .ended", ("Calculus.Mail.unknown_refused",)),
    CoreMutant("mail-law-end-keeps", "Mail.lean", "def atEnd (waiting : Nat) : Nat × Nat := (waiting, 0)",
               "def atEnd (waiting : Nat) : Nat × Nat := (0, waiting)", ("Calculus.Mail.bounce_on_end",)),
    CoreMutant("run-law-readonly-runs", "Run.lean", "  if worker = .readOnly then .refused .readOnly\n  else ", "  ",
               ("Calculus.Run.readonly_never_runs", "Calculus.Run.run_within_grants")),
    CoreMutant("run-law-open-unapproved", "Run.lean",
               "then (if a.outside then .run true true folders false else .refused .outside)",
               "then .run true true folders false",
               ("Calculus.Run.reach_within_approval", "Calculus.Run.uncontained_needs_approval",
                "Calculus.Run.reach_cover_is_partial")),
    CoreMutant("run-law-open-by-default", "Run.lean",
               "  else if contained = .yes then .run write network folders true\n  else .refused .uncontained",
               "  else .run write network folders (decide (contained = .yes))",
               ("Calculus.Run.contained_when_not_asked", "Calculus.Run.uncontained_needs_approval")),
    CoreMutant("run-law-folder-unapproved", "Run.lean",
               "  else if folders ∧ a.folders = false then .refused .folder\n", "",
               ("Calculus.Run.reach_within_approval", "Calculus.Run.reach_cover_is_partial")),
    CoreMutant("run-law-folders-clear-network", "Run.lean",
               "  else if network ∧ a.network = false ∧ held .network = false",
               "  else if network ∧ a.network = false ∧ a.folders = false ∧ held .network = false",
               ("Calculus.Run.reach_cover_is_partial", "Calculus.Run.reach_within_approval")),
    CoreMutant("approval-law-folder-sibling", "Approval.lean", "!g.isEmpty && isPrefix g path",
               "!g.isEmpty && isPrefix g.dropLast path",
               ("Calculus.Approval.folders_cover_subset",)),
    CoreMutant("approval-law-folder-write", "Approval.lean", "def grantable (f : Folder) : Bool := !f.write && !f.secret",
               "def grantable (f : Folder) : Bool := !f.secret", ("Calculus.Approval.folders_cover_read_only",)),
    CoreMutant("approval-law-folder-secret", "Approval.lean", "def grantable (f : Folder) : Bool := !f.write && !f.secret",
               "def grantable (f : Folder) : Bool := !f.write", ("Calculus.Approval.secret_never_covered",)),
    CoreMutant("approval-law-work-secret", "Work.lean", "!p.holdsHome && !p.holdsTree && !p.signIn && !p.toolRoot && !p.reserved && !p.unlooked",
               "!p.holdsHome && !p.holdsTree && !p.toolRoot && !p.reserved && !p.unlooked", ("Calculus.Approval.work_never_secret",)),
    CoreMutant("approval-law-work-holds-tree", "Work.lean", "!p.holdsHome && !p.holdsTree && !p.signIn && !p.toolRoot && !p.reserved && !p.unlooked",
               "!p.holdsHome && !p.signIn && !p.toolRoot && !p.reserved && !p.unlooked", ("Calculus.Approval.work_never_holds",)),
    CoreMutant("approval-law-work-kept", "Work.lean", "!p.toolRoot && !p.reserved && !p.unlooked",
               "!p.toolRoot && !p.unlooked", ("Calculus.Approval.work_never_kept",)),
    CoreMutant("approval-law-work-cover", "Work.lean", "asked.all fun f => !f.secret && within granted f.path",
               "asked.all fun f => !f.secret",
               ("Calculus.Approval.work_cover_subset", "Calculus.Approval.work_never_secret")),
    CoreMutant("approval-law-work-project", "Work.lean", "    | .project | .call => false",
               "    | .project | .call => true", ("Calculus.Approval.work_only_by_operator",)),
    CoreMutant("run-law-work-network", "Run.lean", "⟨r.write || writes, r.network, false, r.outside⟩",
               "⟨r.write || writes, r.network && !writes, false, r.outside⟩", ("Calculus.Run.work_clears_its_rung",)),
    CoreMutant("run-law-work-unwritten", "Run.lean", "⟨r.write || writes, r.network, false, r.outside⟩",
               "⟨r.write, r.network, false, r.outside⟩", ("Calculus.Run.child_work_narrows",)),
    CoreMutant("approval-law-host-loose", "Approval.lean", "asked.all fun h => decide (h ∈ granted)",
               "asked.all fun h => granted.any fun g => decide (g ≤ h)", ("Calculus.Approval.hosts_cover_subset",)),
    CoreMutant("approval-law-declared-compound", "Approval.lean", "  | none => false\n  | some a => !words.isEmpty && isPrefix words a",
               "  | none => true\n  | some a => !words.isEmpty && isPrefix words a", ("Calculus.Approval.declared_prefix_plain_only",)),
    CoreMutant("approval-law-session-writes", "Approval.lean", "⟨false, hosts, folders, false⟩",
               "⟨true, hosts, folders, false⟩", ("Calculus.Approval.session_clears_its_rungs",)),
    CoreMutant("approval-law-session-outside", "Approval.lean", "⟨false, hosts, folders, false⟩",
               "⟨false, hosts, folders, true⟩", ("Calculus.Approval.outside_never_covered",)),
    CoreMutant("approval-law-child-widens", "Approval.lean", "parent.network && child .network",
               "parent.network", ("Calculus.Approval.child_cover_narrows",)),
    CoreMutant("run-law-uncontained-judged", "Run.lean",
               "  if contained then attribution changes complete write else besides changes complete",
               "  attribution changes complete write", ("Calculus.Run.clean_needs_complete", "Calculus.Run.elsewhere_never_counted", "Calculus.Run.uncontained_never_owns", "Calculus.Run.uncontained_never_violates", "Calculus.Run.uncontained_sets_nothing_aside", "Calculus.Run.work_reserved")),
    CoreMutant("run-law-contained-not-judged", "Run.lean",
               "  if contained then attribution changes complete write else besides changes complete",
               "  besides changes complete", ("Calculus.Run.contained_is_judged", "Calculus.Run.clean_needs_complete", "Calculus.Run.contained_readonly_never_violates", "Calculus.Run.contained_reserved_set_aside", "Calculus.Run.elsewhere_never_counted", "Calculus.Run.violation_survives_gap")),
    CoreMutant("run-law-granted-barred", "Run.lean", "  | .granted => write = false\n",
               "  | .granted => True\n", ("Calculus.Run.barred_for_every_writer",)),
    CoreMutant("run-law-root-written", "Run.lean", "  | .outside | .reserved | .unguarded => True",
               "  | .outside => False\n  | .reserved | .unguarded => True", ("Calculus.Run.barred_for_every_writer", "Calculus.Run.readonly_root_never_written",)),
    CoreMutant("run-law-contained-ignored", "Run.lean",
               "  | .reserved => !contained\n  | .granted | .outside => !contained || write\n",
               "  | .reserved => true\n  | .granted | .outside => true\n",
               ("Calculus.Run.contained_readonly_never_violates", "Calculus.Run.contained_reserved_set_aside",
                "Calculus.Run.could_not_exactly_when", "Calculus.Run.work_reserved")),
    CoreMutant("run-law-elsewhere-counted", "Run.lean",
               "  ⟨told contained (changes.filter (could contained write)) complete write,",
               "  ⟨told contained changes complete write,",
               ("Calculus.Run.contained_is_judged", "Calculus.Run.clean_needs_complete", "Calculus.Run.contained_readonly_never_violates", "Calculus.Run.contained_reserved_set_aside", "Calculus.Run.elsewhere_never_counted", "Calculus.Run.violation_survives_gap")),
    CoreMutant("run-law-reserved-could", "Run.lean", "  | .reserved => !contained\n",
               "  | .reserved => !contained || write\n",
               ("Calculus.Run.contained_reserved_set_aside", "Calculus.Run.could_not_exactly_when",
                "Calculus.Run.work_reserved")),
    CoreMutant("run-law-uncontained-set-aside", "Run.lean", "  | .granted | .outside => !contained || write\n",
               "  | .granted | .outside => write\n",
               ("Calculus.Run.uncontained_sets_nothing_aside", "Calculus.Run.could_not_exactly_when", "Calculus.Run.uncontained_never_violates", "Calculus.Run.uncontained_never_owns")),
    CoreMutant("run-law-aside-miscounted", "Run.lean",
               "    (changes.filter (fun l => !could contained write l)).length⟩", "    changes.length⟩",
               ("Calculus.Run.contained_is_judged", "Calculus.Run.elsewhere_never_counted", "Calculus.Run.uncontained_sets_nothing_aside")),
    CoreMutant("run-law-unguarded-set-aside", "Run.lean", "  | .unguarded => true\n",
               "  | .unguarded => !contained\n", ("Calculus.Run.unguarded_never_set_aside", "Calculus.Run.could_not_exactly_when")),
    CoreMutant("run-law-agent-opens", "Run.lean",
               "    else if available = false then .refused .unavailable\n", "    else if available = false then .open\n",
               ("Calculus.Run.agent_never_open", "Calculus.Run.open_only_for_the_command_line")),
    CoreMutant("run-law-network-unapproved", "Run.lean",
               "    else if network ∧ approved = false then .refused .network\n", "",
               ("Calculus.Run.network_needs_approval",)),
    CoreMutant("run-law-cli-ignores-cover", "Run.lean",
               "  | .cli => if declared ∧ available then .contained network else .open",
               "  | .cli => if declared then .contained network else .open",
               ("Calculus.Run.contained_needs_cover",)),
    CoreMutant("run-law-cli-refuses", "Run.lean",
               "  | .cli => if declared ∧ available then .contained network else .open",
               "  | .cli => if declared ∧ available then .contained network else .refused .unavailable",
               ("Calculus.Run.refused_only_for_the_agent",)),
    CoreMutant("run-law-cli-stays-open", "Run.lean",
               "  | .cli => if declared ∧ available then .contained network else .open",
               "  | .cli => .open",
               ("Calculus.Run.command_line_contains_when_it_can", "Calculus.Run.open_only_for_the_command_line")),
    CoreMutant("run-law-gap-clean", "Run.lean", "  else if complete = false then .unknown\n", "",
               ("Calculus.Run.clean_needs_complete", "Calculus.Run.contained_readonly_never_violates",
                "Calculus.Run.elsewhere_never_counted")),
    CoreMutant("run-law-no-violation", "Run.lean",
               "  if changes.any (fun l => decide (Violates write l)) then .violation",
               "  if changes.any (fun _ => false) then .violation",
               ("Calculus.Run.violation_survives_gap",)),
    CoreMutant("run-law-command-credits", "Run.lean", "  | .command | .tool => false", "  | .command | .tool => true",
               ("Calculus.Run.run_never_credits", "Calculus.Run.credit_is_gate")),
    CoreMutant("retry-law-after-body", "Retry.lean", "if bodyStarted = true ∨ attempts ≤ made then none",
               "if attempts ≤ made then none",
               ("Calculus.Retry.no_retry_after_body",)),
    CoreMutant("retry-law-fourth-attempt", "Retry.lean", "attempts ≤ made then none", "attempts < made then none",
               ("Calculus.Retry.attempts_bounded", "Calculus.Retry.honours_retry_after")),
    CoreMutant("retry-law-quota", "Retry.lean", "(code == 429 && !quota)", "code == 429",
               ("Calculus.Retry.quota_is_final", "Calculus.Retry.safe_status_exact")),
    CoreMutant("retry-law-status-501", "Retry.lean", "|| code == 502 ||", "|| code == 501 || code == 502 ||",
               ("Calculus.Retry.unsafe_status_final", "Calculus.Retry.safe_status_exact")),
    CoreMutant("retry-law-backoff-unbounded", "Retry.lean", "def backoff (made : Nat) : Nat := 2 ^ (min made 5)",
               "def backoff (made : Nat) : Nat := 2 ^ (min made 6)", ("Calculus.Retry.backoff_bounded",)),
    CoreMutant("retry-law-uncapped", "Retry.lean", "| some asked => min asked maxWait", "| some asked => asked",
               ("Calculus.Retry.wait_bounded", "Calculus.Retry.honours_retry_after")),
    CoreMutant("retry-law-other-retried", "Retry.lean", "    | .other => none", "    | .other => some (backoff made)",
               ("Calculus.Retry.other_is_final", "Calculus.Retry.retry_only_before_the_response",
                "Calculus.Retry.wait_bounded")),
    CoreMutant("receipt-law-gap-part", "Cover.lean",
               "  if extent source w reported size text = false then .unknown",
               "  if extent source w reported size text = false then .part 0",
               ("Calculus.Cover.gap_stays_gap", "Calculus.Cover.left_exact")),
    CoreMutant("receipt-law-range-whole", "Cover.lean", "  else if w.first = 0 ∧ w.last = size then .whole",
               "  else if w.last = size then .whole",
               ("Calculus.Cover.range_never_whole", "Calculus.Cover.whole_is_source")),
    CoreMutant("receipt-law-saw-unrecorded", "Cover.lean", "  recorded && match c with",
               "  (recorded || true) && match c with", ("Calculus.Cover.unrecorded_never_saw",)),
    CoreMutant("receipt-law-part-meets-whole", "Cover.lean", "    | .part _ => !whole", "    | .part _ => true",
               ("Calculus.Cover.whole_needs_whole",)),
    CoreMutant("receipt-law-unknown-meets", "Cover.lean", "    | .unknown => false", "    | .unknown => true",
               ("Calculus.Cover.unknown_never_saw", "Calculus.Cover.whole_needs_whole")),
    # the turn (#464): each law's mutant of Calculus.Turn.step
    CoreMutant("turn-law-dispatch-on-ask", "Turn.lean", "  | .ask => (⟨.asking c k, t.blocked⟩, .askOperator c k)",
               "  | .ask => (⟨.running c, t.blocked⟩, .dispatch c)",
               ("Calculus.Turn.dispatch_needs_pass", "Calculus.Turn.undecided_never_passes")),
    CoreMutant("turn-law-release-on-returned", "Turn.lean", "if a = c then (⟨.settling c k, t.blocked⟩, .record c k)",
               "if a = c then (⟨.model, t.blocked⟩, .release c)", ("Calculus.Turn.release_needs_record_step",)),
    CoreMutant("turn-law-no-deadline", "Turn.lean",
               "  | .judging c k, .expired a => if a = k then (⟨.model, t.blocked⟩, .refuse c) else (t, .reject)\n",
               "", ("Calculus.Turn.every_call_answered",)),
    CoreMutant("turn-law-other-verdict", "Turn.lean",
               "| .judging c k, .judged a d => if a = k then judged t c k d else (t, .reject)",
               "| .judging c k, .judged _ d => judged t c k d",
               ("Calculus.Turn.asking_needs_ask", "Calculus.Turn.dispatch_needs_pass", "Calculus.Turn.verdict_needs_token")),
    CoreMutant("turn-law-stale-prompt", "Turn.lean",
               "| .opening k, .prompted a d => if a = k then prompted t d else (t, .reject)",
               "| .opening _, .prompted _ d => prompted t d",
               ("Calculus.Turn.verdict_needs_token",)),
    CoreMutant("turn-law-count-from-zero", "Turn.lean", "if a = c then (⟨.model, t.blocked⟩, .release c)",
               "if a = c then (⟨.model, 0⟩, .release c)", ("Calculus.Turn.reach_inv",)),
    CoreMutant("turn-law-settle-on-done", "Turn.lean", "  | .model, .done k => (⟨.stopping k, t.blocked⟩, .judgeStop k)",
               "  | .model, .done _ => (idle, .ended .settled)", ("Calculus.Turn.end_needs_stop",)),
    CoreMutant("turn-law-reject-moves", "Turn.lean", "  | .idle, _ => (t, .reject)",
               "  | .idle, _ => (⟨.model, t.blocked⟩, .reject)",
               ("Calculus.Turn.approval_names_its_call", "Calculus.Turn.reject_identity", "Calculus.Turn.verdict_needs_token")),
    CoreMutant("turn-law-interrupt-holds", "Turn.lean", "  | _, .interrupt => (idle, .ended .interrupted)",
               "  | _, .interrupt => (idle, .ended .held)",
               ("Calculus.Turn.every_call_answered", "Calculus.Turn.interrupt_ends", "Calculus.Turn.refused_answer_refuses")),

    # an obligation carried from an earlier turn (#916)
    CoreMutant("turn-law-carried-settles", "Turn.lean",
               "| .stopping k, .stopCarried a => if a = k then (idle, .ended .unsettled)",
               "| .stopping k, .stopCarried a => if a = k then (idle, .ended .settled)",
               ("Calculus.Turn.carried_ends_unsettled", "Calculus.Turn.carried_never_settles",
                "Calculus.Turn.end_needs_stop", "Calculus.Turn.undecided_never_passes")),
    CoreMutant("turn-law-fresh-ends", "Turn.lean",
               "  | _ => if t.blocked < limit then (⟨.model, t.blocked + 1⟩, .resume)",
               "  | _ => if t.blocked + 1 < limit then (⟨.model, t.blocked + 1⟩, .resume)",
               ("Calculus.Turn.fresh_keeps_its_bound",)),
    CoreMutant("turn-law-carried-some", "Turn.lean", "!known.isEmpty && known.all id", "!known.isEmpty && known.any id",
               ("Calculus.Turn.carried_iff",)),

    # the operator's question (#544): the turn's asking phase
    CoreMutant("turn-law-asking-any-token", "Turn.lean",
               "      if a = k then (if ok then (⟨.running c, t.blocked⟩, .dispatch c)",
               "      if a = a then (if ok then (⟨.running c, t.blocked⟩, .dispatch c)",
               ("Calculus.Turn.verdict_needs_token", "Calculus.Turn.approval_names_its_call",
                "Calculus.Turn.dispatch_needs_pass")),
    CoreMutant("turn-law-refusal-dispatches", "Turn.lean",
               "else (⟨.model, t.blocked⟩, .refuse c))\n      else (t, .reject)",
               "else (⟨.running c, t.blocked⟩, .dispatch c))\n      else (t, .reject)",
               ("Calculus.Turn.dispatch_needs_pass", "Calculus.Turn.refused_answer_refuses")),
    CoreMutant("turn-law-asking-no-deadline", "Turn.lean",
               "  | .asking c k, .expired a => if a = k then (⟨.model, t.blocked⟩, .refuse c) else (t, .reject)\n",
               "", ("Calculus.Turn.refused_answer_refuses",)),
    CoreMutant("turn-law-answer-settles", "Turn.lean",
               "if ok then (⟨.running c, t.blocked⟩, .dispatch c)",
               "if ok then (idle, .ended .settled)",
               ("Calculus.Turn.approval_meets_nothing", "Calculus.Turn.approval_spent", "Calculus.Turn.end_needs_stop")),
    CoreMutant("turn-law-expired-asks", "Turn.lean",
               "  | .judging c k, .expired a => if a = k then (⟨.model, t.blocked⟩, .refuse c) else (t, .reject)",
               "  | .judging c k, .expired a => if a = k then (⟨.asking c k, t.blocked⟩, .refuse c) else (t, .reject)",
               ("Calculus.Turn.asking_needs_ask", "Calculus.Turn.every_call_answered", "Calculus.Turn.reach_inv")),
    CoreMutant("turn-law-approval-kept", "Turn.lean",
               "if ok then (⟨.running c, t.blocked⟩, .dispatch c)",
               "if ok then (⟨.asking c k, t.blocked⟩, .dispatch c)",
               ("Calculus.Turn.approval_spent", "Calculus.Turn.dispatch_needs_pass", "Calculus.Turn.reach_inv")),

    # what proceeds, what asks, what an answer can do (#544)
    CoreMutant("approval-law-effective-project-wins", "Approval.lean",
               "  if project.rank ≤ operator.rank then operator else project",
               "  if project.rank ≤ operator.rank then project else operator",
               ("Calculus.Approval.project_never_widens", "Calculus.Approval.project_word_is_heard",
                "Calculus.Approval.project_word_only_narrows",)),
    CoreMutant("approval-law-project-holds", "Approval.lean",
               "def projectOk (declared : Standing) : Bool := decide (declared ≠ .held)",
               "def projectOk (declared : Standing) : Bool := true",
               ("Calculus.Approval.project_cannot_hold",)),
    CoreMutant("approval-law-outside-held", "Approval.lean", '    | .outside, _ => .ask\n',
               '    | .outside, _ => .held\n', ("Calculus.Approval.outside_always_asks",)),
    CoreMutant("approval-law-ask-passes", "Approval.lean", "  | .ask => .ask", "  | .ask => .pass",
               ("Calculus.Approval.foldl_pass_iff", "Calculus.Approval.outside_always_asks",
                "Calculus.Approval.protected_push_always_asks",)),
    CoreMutant("approval-law-mode-loosens", "Approval.lean", '  | .commit, .flow => .held\n',
               '  | .commit, .flow => .held\n  | .reach, .auto => .held\n', ("Calculus.Approval.flow_holds_only_contained", "Calculus.Approval.mode_monotone", "Calculus.Approval.network_needs_operator",)),
    CoreMutant("approval-law-auto-asks", "Approval.lean", '    | .change, .confirm => .ask\n',
               '    | .change, .confirm => .ask\n    | .change, .auto => .ask\n', ("Calculus.Approval.auto_is_standing",)),
    CoreMutant("approval-law-off-runs", "Approval.lean", '  | _, some .off => .off\n  | .open, _ => .held\n',
               '  | .open, _ => .held\n  | _, some .off => .off\n', ("Calculus.Approval.off_stays_off",)),
    CoreMutant("approval-law-flow-ignores-ask", "Approval.lean", '  | _, some .ask => .ask\n',
               '  | .flow, some .ask => .held\n  | _, some .ask => .ask\n', ("Calculus.Approval.ask_stays_ask", "Calculus.Approval.flow_holds_only_contained", "Calculus.Approval.network_needs_operator", "Calculus.Approval.outside_always_asks", "Calculus.Approval.project_word_only_narrows", "Calculus.Approval.protected_push_always_asks",)),
    CoreMutant("approval-law-flow-holds-reading-the-network", "Approval.lean", '  | .change, .flow => .held\n',
               '  | .change, .flow => .held\n  | .reach, .flow => .held\n', ("Calculus.Approval.flow_holds_only_contained", "Calculus.Approval.network_needs_operator",)),
    CoreMutant("approval-law-guarded-held", "Approval.lean", '    | .guarded, _ => .ask\n',
               '    | .guarded, _ => .held\n', ("Calculus.Approval.protected_push_always_asks",)),
    CoreMutant("approval-law-open-asks", "Approval.lean", '  | .open, _ => .held\n',
               '  | .open, _ => .ask\n', ("Calculus.Approval.mode_monotone", "Calculus.Approval.open_holds_all_but_off",)),
    CoreMutant("approval-law-worded-project-unheard", "Approval.lean", '  | some p, none => some p\n',
               '  | some _, none => none\n', ("Calculus.Approval.project_word_is_heard",)),
    # which mode, and who may change it (#1296)
    CoreMutant("mode-law-stricter-is-looser", "Mode.lean", 'if a.rank ≤ b.rank then a else b',
               'if a.rank ≤ b.rank then b else a', ("Calculus.Mode.ceiling_holds", "Calculus.Mode.open_starts_by_flag", "Calculus.Mode.resume_never_open", "Calculus.Mode.stricter_le_left", "Calculus.Mode.stricter_le_right",)),
    CoreMutant("mode-law-project-raises-ceiling", "Mode.lean", 'lowered (lowered (if present then .open else .auto) folder) project',
               'project.getD (lowered (if present then .open else .auto) folder)', ("Calculus.Mode.project_mode_only_narrows", "Calculus.Mode.absent_at_most_auto", "Calculus.Mode.ceiling_under_what_is_said",)),
    CoreMutant("mode-law-absent-unbounded", "Mode.lean", 'if present then .open else .auto',
               'if present then .open else .open', ("Calculus.Mode.absent_at_most_auto",)),
    CoreMutant("mode-law-model-switches", "Mode.lean", '  | .key | .command | .flag | .ownFile => true\n',
               '  | .key | .command | .flag | .ownFile | .model => true\n', ("Calculus.Mode.operator_iff", "Calculus.Mode.switch_needs_operator", "Calculus.Mode.open_needs_unlock",)),
    CoreMutant("mode-law-tool-switches", "Mode.lean", '  | .key | .command | .flag | .ownFile => true\n',
               '  | .key | .command | .flag | .ownFile | .tool => true\n', ("Calculus.Mode.operator_iff", "Calculus.Mode.switch_needs_operator", "Calculus.Mode.open_needs_unlock",)),
    CoreMutant("mode-law-child-switches", "Mode.lean", '  | .key | .command | .flag | .ownFile => true\n',
               '  | .key | .command | .flag | .ownFile | .child => true\n', ("Calculus.Mode.operator_iff", "Calculus.Mode.switch_needs_operator", "Calculus.Mode.open_needs_unlock",)),
    CoreMutant("mode-law-project-switches", "Mode.lean", '  | .key | .command | .flag | .ownFile => true\n',
               '  | .key | .command | .flag | .ownFile | .project => true\n', ("Calculus.Mode.operator_iff", "Calculus.Mode.switch_needs_operator", "Calculus.Mode.open_needs_unlock",)),
    CoreMutant("mode-law-peer-switches", "Mode.lean", '  | .key | .command | .flag | .ownFile => true\n',
               '  | .key | .command | .flag | .ownFile | .peer => true\n', ("Calculus.Mode.operator_iff", "Calculus.Mode.switch_needs_operator", "Calculus.Mode.open_needs_unlock",)),
    CoreMutant("mode-law-cycle-always", "Mode.lean", 'def inCycle (allowed kept : Bool) : Bool := allowed || kept',
               'def inCycle (allowed kept : Bool) : Bool := allowed || !kept', ("Calculus.Mode.cycle_needs_allowance",)),
    CoreMutant("mode-law-session-keeps", "Mode.lean", 'decide (a = .keep)',
               'decide (a ≠ .no)', ("Calculus.Mode.only_keep_writes",)),
    CoreMutant("mode-law-key-reaches-open", "Mode.lean", 'if openInCycle then .open else .confirm',
               '.open', ("Calculus.Mode.cycle_needs_allowance", "Calculus.Mode.key_never_unlocks",)),
    CoreMutant("mode-law-key-passes-ceiling", "Mode.lean", 'if within (step current openInCycle) most then step current openInCycle else .confirm',
               'step current openInCycle', ("Calculus.Mode.ceiling_holds",)),
    CoreMutant("mode-law-switch-opens-locked", "Mode.lean", '        | none => .box\n',
               '        | none => .to .open\n', ("Calculus.Mode.open_needs_unlock",)),
    CoreMutant("mode-law-switch-ignores-ceiling", "Mode.lean", '  else if !within wanted most then .aboveCeiling\n',
               '', ("Calculus.Mode.ceiling_holds",)),
    CoreMutant("mode-law-file-starts-open", "Mode.lean", '      | some .open => .auto\n      | some m => m\n',
               '      | some m => m\n', ("Calculus.Mode.open_starts_by_flag",)),
    CoreMutant("mode-law-resume-keeps-open", "Mode.lean", '      match was with\n      | .open => .auto\n      | m => m\n',
               '      match was with\n      | m => m\n', ("Calculus.Mode.resume_never_open",)),
    CoreMutant("mode-law-child-looser", "Mode.lean", 'def childMode (session : Mode) : Mode := session',
               'def childMode (_session : Mode) : Mode := .open', ("Calculus.Mode.child_mode_at_most_parent",)),
    CoreMutant("approval-law-need-ignores-site", "Approval.lean",
               "  hold (stands.foldl (fun acc s => Decision.join acc s.decision) site) present",
               "  hold (stands.foldl (fun acc s => Decision.join acc s.decision) .pass) present",
               ("Calculus.Approval.need_pass_iff", "Calculus.Approval.no_operator_never_asks", "Calculus.Approval.rule_deny_stays")),
    CoreMutant("approval-law-asks-without-operator", "Approval.lean",
               "if d = .ask ∧ present = false then .deny else d", "d",
               ("Calculus.Approval.no_operator_never_asks",)),
    CoreMutant("approval-law-settle-none", "Approval.lean", "  | .ask, none => .ask", "  | .ask, none => .pass",
               ("Calculus.Approval.pass_needs_answer",)),
    CoreMutant("approval-law-settle-deny-once", "Approval.lean", "  | .deny, _ => .deny\n  | .pass, _ => .pass",
               "  | .deny, some .once => .pass\n  | .deny, _ => .deny\n  | .pass, _ => .pass",
               ("Calculus.Approval.approval_never_lifts_deny", "Calculus.Approval.settle_only_asks")),
    CoreMutant("approval-law-settle-deny-session", "Approval.lean", "  | .deny, _ => .deny\n  | .pass, _ => .pass",
               "  | .deny, some .session => .pass\n  | .deny, _ => .deny\n  | .pass, _ => .pass",
               ("Calculus.Approval.approval_never_lifts_deny", "Calculus.Approval.settle_only_asks",
                "Calculus.Approval.deny_never_lifted")),
    CoreMutant("approval-law-cover-compound", "Approval.lean", "  | none => false\n  | some a => !words.isEmpty && decide",
               "  | none => true\n  | some a => !words.isEmpty && decide", ("Calculus.Approval.compound_never_covered", "Calculus.Approval.cover_same_reach", "Calculus.Approval.empty_covers_nothing")),
    CoreMutant("approval-law-cover-reach", "Approval.lean", " && decide (granted = call) && isPrefix words a",
               " && isPrefix words a", ("Calculus.Approval.cover_is_prefix", "Calculus.Approval.cover_same_reach")),
    CoreMutant("approval-law-cover-empty", "Approval.lean", "!words.isEmpty && decide", "decide",
               ("Calculus.Approval.cover_is_prefix", "Calculus.Approval.cover_same_reach", "Calculus.Approval.empty_covers_nothing")),
    CoreMutant("approval-law-cover-fewer-words", "Approval.lean",
               "  | x :: xs, y :: ys => x == y && isPrefix xs ys",
               "  | [_], _ :: _ => true\n  | x :: xs, y :: ys => x == y && isPrefix xs ys",
               ("Calculus.Approval.cover_includes_its_call", "Calculus.Approval.isPrefix_iff", "Calculus.Approval.isPrefix_take")),
    CoreMutant("approval-law-answer-witness", "Approval.lean", "def metAfter (met : Bool) (_ : Option Answer) : Bool := met",
               "def metAfter (met : Bool) (a : Option Answer) : Bool := met || a.isSome",
               ("Calculus.Approval.approval_meets_nothing",)),
    CoreMutant("approval-law-approve-clears", "Approval.lean", "  | .owing, some .once => .passed",
               "  | .owing, some .once => .clear",
               ("Calculus.Approval.approve_never_clears", "Calculus.Approval.allowed_once_stays_owed")),
    CoreMutant("approval-law-passed-settles", "Approval.lean", "  | .passed => if met then .clear else .passed",
               "  | .passed => .clear",
               ("Calculus.Approval.passed_owed_not_settled", "Calculus.Approval.passed_dropped_only_met",
                "Calculus.Approval.allowed_once_stays_owed")),
    # several calls in one model step (#523): each law's mutant of Calculus.Batch
    CoreMutant("batch-law-release-on-arrival", "Batch.lean",
               "  else match s.slots s.released with",
               "  else match s.slots (s.size - 1) with",
               ("Calculus.Batch.inv_step", "Calculus.Batch.release_in_call_order", "Calculus.Batch.release_is_next")),
    CoreMutant("batch-law-request-early", "Batch.lean",
               "  else if s.released = s.size then (empty, .request)",
               "  else if 1 ≤ s.released then (empty, .request)",
               ("Calculus.Batch.release_in_call_order", "Calculus.Batch.request_needs_all_answered")),
    CoreMutant("batch-law-limit-ignored", "Batch.lean",
               "else if limit < n ∨ maxCalls < n then (s, .oversized)",
               "else if maxCalls < n then (s, .oversized)",
               ("Calculus.Batch.batch_refused_whole", "Calculus.Batch.inv_begin", "Calculus.Batch.opened_bounded")),
    CoreMutant("batch-law-interrupt-first", "Batch.lean",
               "if s.size = 0 then (s, .reject) else (empty, .ended .interrupted)",
               "if s.size = 0 then (s, .reject) else (s.put 0 .vacant, .ended .interrupted)",
               ("Calculus.Batch.interrupt_ends", "Calculus.Batch.inv_step")),
    CoreMutant("batch-law-dispatch-on-ask", "Batch.lean",
               "  | .askOperator c k => (s.put pos (.live n.phase), .call (.askOperator c k))",
               "  | .askOperator c k => (s.put pos (.live (.running c)), .call (.dispatch c))",
               ("Calculus.Batch.every_call_answered", "Calculus.Batch.land_call", "Calculus.Batch.undecided_never_passes")),
    CoreMutant("batch-law-answer-on-record", "Batch.lean",
               "  | .record c k => (s.put pos (.live n.phase), .call (.record c k))",
               "  | .record c k => (s.put pos (.answered c), .answered c)",
               ("Calculus.Batch.answered_cause",)),
    CoreMutant("batch-law-unanswered-refusal", "Batch.lean",
               "  | .refuse c => (s.put pos (.answered c), .answered c)",
               "  | .refuse c => (s.put pos (.live n.phase), .answered c)",
               ("Calculus.Batch.every_call_answered",)),
    CoreMutant("batch-law-answered-moves", "Batch.lean",
               "    | .answered _ => (s, .reject)\n    | .vacant",
               "    | .answered _ => (s.put pos .vacant, .reject)\n    | .vacant",
               ("Calculus.Batch.call_cases", "Calculus.Batch.reject_identity")),
    CoreMutant("batch-law-any-awaited", "Batch.lean",
               "  | .live p => Turn.awaited p\n  | _ => none",
               "  | _ => none",
               ("Calculus.Batch.verdict_needs_token",)),
    CoreMutant("batch-law-skip-unanswered", "Batch.lean",
               "    | _ => (s, .wait)",
               "    | _ => ({ s with released := s.released + 1 }, .wait)",
               ("Calculus.Batch.inv_step",)),
    CoreMutant("batch-law-size-off-by-one", "Batch.lean",
               "else (⟨n, 0, fun _ => .vacant⟩, .opened)",
               "else (⟨n + 1, 0, fun _ => .vacant⟩, .opened)",
               ("Calculus.Batch.inv_begin", "Calculus.Batch.opened_bounded")),
    CoreMutant("batch-law-second-open", "Batch.lean",
               "if s.size ≠ 0 ∨ n = 0 then (s, .reject)",
               "if n = 0 then (s, .reject)",
               ("Calculus.Batch.opened_bounded",)),
    # where a conversation may be cut (#457, #1597): all 21 RFC mutants + due mutants
    CoreMutant("compact-law-cut-as-it-was", "Compact.lean",
               "def cutAt (l : List Item) (keep : Nat) : Nat := latest l (want l keep)",
               "def cutAt (l : List Item) (keep : Nat) : Nat :=\n  if 0 < want l keep ∧ l[want l keep]? = some .output then want l keep - 1 else want l keep",
               ("Calculus.Compact.cut_bounded", "Calculus.Compact.cut_keeps", "Calculus.Compact.cut_keeps_unsent",
                "Calculus.Compact.cut_whole", "Calculus.Compact.cut_latest")),
    CoreMutant("compact-law-latest-any-place", "Compact.lean",
               "  | n + 1 => if whole l (n + 1) then n + 1 else latest l n",
               "  | n + 1 => n + 1",
               ("Calculus.Compact.latest_max", "Calculus.Compact.latest_whole")),
    CoreMutant("compact-law-latest-gives-up", "Compact.lean",
               "  | n + 1 => if whole l (n + 1) then n + 1 else latest l n",
               "  | n + 1 => if whole l (n + 1) then n + 1 else 0",
               ("Calculus.Compact.latest_le", "Calculus.Compact.latest_max", "Calculus.Compact.latest_whole")),
    CoreMutant("compact-law-want-keeps-fewer", "Compact.lean",
               "  if keep < l.length then l.length - keep else 0",
               "  if keep < l.length then l.length - keep + 1 else 0",
               ("Calculus.Compact.want_keeps",)),
    CoreMutant("compact-law-depth-forgets-results", "Compact.lean",
               "  | .output :: t => depth (d - 1) t",
               "  | .output :: t => depth d t",
               ("Calculus.Compact.grouped_append",)),
    CoreMutant("compact-law-grouped-takes-orphans", "Compact.lean",
               "  | .output :: t => decide (0 < d) && grouped (d - 1) t",
               "  | .output :: t => grouped (d - 1) t",
               ("Calculus.Compact.cut_pairs",)),
    CoreMutant("compact-law-plan-takes-parted", "Compact.lean",
               "  if grouped 0 l = false then .parted\n",
               "  if False then .parted\n",
               ("Calculus.Compact.plan_parted", "Calculus.Compact.plan_cut_fits")),
    CoreMutant("compact-law-plan-cuts-open", "Compact.lean",
               "  else if depth 0 l ≠ 0 then .open_\n",
               "  else if False then .open_\n",
               ("Calculus.Compact.plan_open", "Calculus.Compact.plan_cut_fits")),
    CoreMutant("compact-law-plan-ignores-owed", "Compact.lean",
               "  else if budget < owed then .tiny\n",
               "  else if False then .tiny\n",
               ("Calculus.Compact.plan_tiny", "Calculus.Compact.plan_cut_fits")),
    CoreMutant("compact-law-plan-owed-late", "Compact.lean",
               "  else if budget < owed then .tiny\n",
               "  else if budget + 1 < owed then .tiny\n",
               ("Calculus.Compact.plan_tiny", "Calculus.Compact.plan_cut_fits")),
    CoreMutant("compact-law-due-unlimited", "Compact.lean",
               "def due (context limit : Nat) : Bool := decide (0 < limit) && decide (limit ≤ context)",
               "def due (context limit : Nat) : Bool := decide (limit ≤ context)",
               ("Calculus.Compact.due_iff", "Calculus.Compact.never_due_unlimited", "Calculus.Compact.never_cut_unlimited")),
    CoreMutant("compact-law-due-late", "Compact.lean",
               "def due (context limit : Nat) : Bool := decide (0 < limit) && decide (limit ≤ context)",
               "def due (context limit : Nat) : Bool := decide (0 < limit) && decide (limit < context)",
               ("Calculus.Compact.due_iff",)),
    CoreMutant("compact-law-before-no-gap", "Compact.lean",
               "  else if due (reported + added) limit && decide (gap ≤ since) then .cut (decide (2 ≤ left))",
               "  else if due (reported + added) limit then .cut (decide (2 ≤ left))",
               ("Calculus.Compact.cut_needs_due", "Calculus.Compact.cut_spaced",
                "Calculus.Compact.over_limit_only_spaced", "Calculus.Compact.summaries_spaced")),
    CoreMutant("compact-law-before-gap-late", "Compact.lean",
               "  else if due (reported + added) limit && decide (gap ≤ since) then",
               "  else if due (reported + added) limit && decide (gap < since) then",
               ("Calculus.Compact.appended_counts", "Calculus.Compact.cut_spaced",
                "Calculus.Compact.over_limit_only_spaced", "Calculus.Compact.summaries_spaced")),
    CoreMutant("compact-law-before-no-due", "Compact.lean",
               "  else if due (reported + added) limit && decide (gap ≤ since) then",
               "  else if decide (gap ≤ since) then",
               ("Calculus.Compact.cut_needs_due", "Calculus.Compact.never_cut_unlimited",
                "Calculus.Compact.summaries_spaced")),
    CoreMutant("compact-law-before-reported-only", "Compact.lean",
               "  else if due (reported + added) limit && decide (gap ≤ since) then",
               "  else if due reported limit && decide (gap ≤ since) then",
               ("Calculus.Compact.appended_counts", "Calculus.Compact.cut_needs_due",
                "Calculus.Compact.over_limit_only_spaced")),
    CoreMutant("compact-law-hard-reported-only", "Compact.lean",
               "  else if over (reported + added) hard then",
               "  else if over reported hard then",
               ("Calculus.Compact.cut_needs_due", "Calculus.Compact.cut_spaced",
                "Calculus.Compact.hard_always_tries", "Calculus.Compact.over_limit_only_spaced")),
    CoreMutant("compact-law-before-no-hard", "Compact.lean",
               "  else if over (reported + added) hard then",
               "  else if false then",
               ("Calculus.Compact.cut_needs_due", "Calculus.Compact.hard_always_tries",
                "Calculus.Compact.over_limit_only_spaced")),
    CoreMutant("compact-law-hard-zero-is-a-mark", "Compact.lean",
               "decide (0 < hard) && decide (hard ≤ context)",
               "decide (hard ≤ context)",
               ("Calculus.Compact.never_cut_unlimited",)),
    CoreMutant("compact-law-hard-summary-unspaced", "Compact.lean",
               ".cut (decide (gap ≤ since) && decide (2 ≤ left))",
               ".cut (decide (2 ≤ left))",
               ("Calculus.Compact.summaries_spaced", "Calculus.Compact.summary_leaves_one")),
    CoreMutant("compact-law-summary-takes-last", "Compact.lean",
               "limit && decide (gap ≤ since) then .cut (decide (2 ≤ left))",
               "limit && decide (gap ≤ since) then .cut (decide (1 ≤ left))",
               ("Calculus.Compact.summary_leaves_one", "Calculus.Compact.last_request_cuts_bare")),
    CoreMutant("compact-law-hard-summary-takes-last", "Compact.lean",
               ".cut (decide (gap ≤ since) && decide (2 ≤ left))",
               ".cut (decide (gap ≤ since) && decide (1 ≤ left))",
               ("Calculus.Compact.summary_leaves_one", "Calculus.Compact.last_request_cuts_bare")),
    CoreMutant("compact-law-before-spent-cuts", "Compact.lean",
               "  if left = 0 then .go\n  else if over",
               "  if False then .go\n  else if over",
               ("Calculus.Compact.over_limit_only_spaced", "Calculus.Compact.spent_never_cuts")),
    # whether a session opens from its journal (#849): each law's mutant of Calculus.Session
    CoreMutant("session-law-opens-held", "Session.lean",
               "if isHeld then .held",
               "if isHeld && tail then .held",
               ("Calculus.Session.damage_is_first",
                "Calculus.Session.damaged_never_opens",
                "Calculus.Session.held_never_opens",
                "Calculus.Session.open_is_whole",)),
    CoreMutant("session-law-opens-damaged", "Session.lean",
               "| some i => .damaged i",
               "| some _ => .torn",
               ("Calculus.Session.damage_is_first",
                "Calculus.Session.damaged_never_opens",)),
    CoreMutant("session-law-last-bad", "Session.lean",
               "if parses then firstBad (i + 1) rest else some i",
               "if parses then firstBad i rest else some i",
               ("Calculus.Session.firstBad_some",)),
    CoreMutant("session-law-names-the-next", "Session.lean",
               "| some i => .damaged i",
               "| some i => .damaged (i + 1)",
               ("Calculus.Session.damage_is_first",)),
    CoreMutant("session-law-end-is-bad", "Session.lean",
               "| _, [] => none",
               "| i, [] => some i",
               ("Calculus.Session.firstBad_none",
                "Calculus.Session.firstBad_some",)),
    CoreMutant("session-law-torn-as-whole", "Session.lean",
               "if tail then .torn else .whole",
               "if tail then .whole else .whole",
               ("Calculus.Session.torn_opens_and_says_so",
                "Calculus.Session.open_is_whole",)),
    # which instruction files a session loads (#846): each law's mutant of Calculus.Instructions
    CoreMutant("instructions-law-prefers-claude", "Instructions.lean",
               "c.name == .claude && hasAgents",
               "c.name == .agents && hasAgents",
               ("Calculus.Instructions.judge_load",)),
    CoreMutant("instructions-law-cut-to-fit", "Instructions.lean",
               "else if left < c.size then .full",
               "else if left < c.size then .load",
               ("Calculus.Instructions.judge_load",)),
    CoreMutant("instructions-law-large", "Instructions.lean",
               "if most < c.size then .large",
               "if false then .large",
               ("Calculus.Instructions.judge_load",)),
    CoreMutant("instructions-law-binary", "Instructions.lean",
               "if !c.text then .unreadable",
               "if false then .unreadable",
               ("Calculus.Instructions.judge_load",)),
    CoreMutant("instructions-law-shared-above", "Instructions.lean",
               "if c.home && c.own then .load",
               "if c.home then .load",
               ("Calculus.Instructions.outside_is_operators",)),
    CoreMutant("instructions-law-anywhere-above", "Instructions.lean",
               "if c.home && c.own then .load",
               "if c.own then .load",
               ("Calculus.Instructions.outside_is_operators",)),
    CoreMutant("instructions-law-shared-config", "Instructions.lean",
               "| .config => if c.own then .load",
               "| .config => if true then .load",
               ("Calculus.Instructions.outside_is_operators",)),
    CoreMutant("instructions-law-link-out", "Instructions.lean",
               "if c.inside then .load",
               "if true then .load",
               ("Calculus.Instructions.inside_the_tree",)),
    CoreMutant("instructions-law-loads-twice", "Instructions.lean",
               "if took.contains c.file then .same",
               "if false then .same",
               ("Calculus.Instructions.judge_load",)),
    CoreMutant("instructions-law-forgets-taken", "Instructions.lean",
               ".load :: go all most rest (took ++ [c.file]) (left - c.size)\n    else\n",
               ".load :: go all most rest took (left - c.size)\n    else\n",
               ("Calculus.Instructions.go_bound",
                "Calculus.Instructions.go_loaded",
                "Calculus.Instructions.go_once",)),
    CoreMutant("instructions-law-room-kept", "Instructions.lean",
               ".load :: go all most rest (took ++ [c.file]) (left - c.size)\n    else\n",
               ".load :: go all most rest (took ++ [c.file]) left\n    else\n",
               ("Calculus.Instructions.go_bound",)),
    CoreMutant("instructions-law-farthest-first", "Instructions.lean",
               "go all most all [] room\n\n/-- The candidates",
               "(go all most all.reverse [] room).reverse\n\n/-- The candidates",
               ("Calculus.Instructions.agents_before_claude",
                "Calculus.Instructions.bound_held",
                "Calculus.Instructions.inside_the_tree",
                "Calculus.Instructions.loaded_is_fit",
                "Calculus.Instructions.loaded_once",
                "Calculus.Instructions.nearest_first",
                "Calculus.Instructions.outside_is_operators",
                "Calculus.Instructions.whole_or_skipped",)),
    CoreMutant("instructions-law-drops-an-answer", "Instructions.lean",
               "      judge all took c most left :: go all most rest took left",
               "      go all most rest took left",
               ("Calculus.Instructions.go_bound",
                "Calculus.Instructions.go_length",
                "Calculus.Instructions.go_loaded",
                "Calculus.Instructions.go_nearest",
                "Calculus.Instructions.go_once",)),
    CoreMutant("instructions-law-full-with-room", "Instructions.lean",
               "else if left < c.size then .full",
               "else if left ≤ c.size then .full",
               ("Calculus.Instructions.judge_full",)),
    # budgets for children (#525): each law's mutant of Calculus.Budget
    CoreMutant("budget-law-larger-grant", "Budget.lean",
               "⟨min asked (min cap (p.fuel - 1)), min asked (min cap (p.fuel - 1)), 0,",
               "⟨max asked p.fuel, max asked p.fuel, 0,",
               ("Calculus.Budget.budget_narrow",
                "Calculus.Budget.spawn_all_amounts")),
    CoreMutant("budget-law-grant-undercounted", "Budget.lean",
               "⟨min asked (min cap (p.fuel - 1)), min asked (min cap (p.fuel - 1)), 0,",
               "⟨min asked (min cap (p.fuel - 1)), 0, 0,",
               ("Calculus.Budget.child_within_grant",
                "Calculus.Budget.spawn_all_amounts")),
    CoreMutant("budget-law-reserve-forgotten", "Budget.lean",
               "reserved := p.reserved + min asked (min cap (p.fuel - 1)),\n",
               "reserved := p.reserved,\n",
               ("Calculus.Budget.reserve_conserved",
                "Calculus.Budget.spawn_all_amounts")),
    CoreMutant("budget-law-empty-started", "Budget.lean",
               "else if min asked (min cap (p.fuel - 1)) = 0 then",
               "else if false then",
               ("Calculus.Budget.granted_can_work",
                "Calculus.Budget.parent_keeps_one", "Calculus.Budget.spawn_all_amounts")),
    CoreMutant("budget-law-last-request-lent", "Budget.lean",
               "else ({ p with fuel := p.fuel - min asked (min cap (p.fuel - 1)),",
               "else ({ p with fuel := p.fuel - (p.fuel - 0),",
               ("Calculus.Budget.parent_keeps_one",
                "Calculus.Budget.reserve_conserved", "Calculus.Budget.spawn_all_amounts")),
    CoreMutant("budget-law-parent-not-a-sharer", "Budget.lean",
               "else (fuel - 1) / (together + 1)",
               "else (fuel - 1) / max together 1",
               ("Calculus.Budget.parent_keeps_a_share",)),
    CoreMutant("budget-law-share-undivided", "Budget.lean",
               "if named then (fuel - 1) / max together 1",
               "if named then (fuel - 1)",
               ("Calculus.Budget.shares_fit",)),
    CoreMutant("budget-law-share-by-position", "Budget.lean",
               "let one := child p a.1 (share fuel together a.2) maxLive",
               "let one := child p a.1 (share fuel rest.length a.2) maxLive",
               ("Calculus.Budget.spawn_all_amounts",)),
    CoreMutant("budget-law-spend-below-zero", "Budget.lean",
               "if b.fuel = 0 then (b, false) else",
               "if false then (b, false) else",
               ("Calculus.Budget.spent_never_requests",)),
    CoreMutant("budget-law-refund-reopens", "Budget.lean",
               "{ k with fuel := 0, open_ := false }",
               "{ k with fuel := 0, open_ := true }",
               ("Calculus.Budget.refund_once",)),
    CoreMutant("budget-law-depth-ignored", "Budget.lean",
               "if p.depth = 0 then (p, root 0 0, .noDepth)",
               "if false then (p, root 0 0, .noDepth)",
               ("Calculus.Budget.budget_narrow", "Calculus.Budget.depth_bounded")),
    CoreMutant("budget-law-fanout-ignored", "Budget.lean",
               "else if maxLive ≤ p.live then",
               "else if false then",
               ("Calculus.Budget.fanout_bounded",)),
    CoreMutant("budget-law-refund-too-much", "Budget.lean",
               "{ p with fuel := p.fuel + k.fuel, reserved",
               "{ p with fuel := p.fuel + k.granted, reserved",
               ("Calculus.Budget.refund_once",)),
    CoreMutant("admit-law-hooks-ignored", "Admit.lean",
               "      else Decision.join (Native.guards a) (Site.decide hooks .deny)",
               "      else Native.guards a", ("Calculus.admit_closed",)),
    CoreMutant("admit-law-any-answer", "Admit.lean", ".ask ∧ approval = some k then .pass",
               ".ask ∧ approval ≠ none then .pass",
               ("Calculus.hooks_only_narrow", "Calculus.admit_generalises_read")),
    # Core's policy at the harness's sites, checkpoint.fresh, the kinds key
    # (#483, #466, #474, #476): each law's mutant of its definition
    CoreMutant("sitepolicy-law-kb-posture", "SitePolicy.lean",
               "if pin = .yes then Site.decide b (Posture.stricter .deny kb) else .deny",
               "if pin = .yes then Site.decide b kb else .deny", ("Calculus.SitePolicy.judge_closed",)),
    CoreMutant("sitepolicy-law-no-pin", "SitePolicy.lean",
               "if pin = .yes then Site.decide b (Posture.stricter .deny kb) else .deny",
               "Site.decide b (Posture.stricter .deny kb)",
               ("Calculus.SitePolicy.judge_closed", "Calculus.SitePolicy.pin_moved_denies")),
    CoreMutant("sitepolicy-law-escalate-passes", "SitePolicy.lean",
               "  | .deny, .owed => if refused < limit then .deny else .ask",
               "  | .deny, .owed => if refused < limit then .deny else .pass",
               ("Calculus.SitePolicy.escalate_never_passes", "Calculus.SitePolicy.escalate_asks_after")),
    CoreMutant("sitepolicy-law-rule-escalates", "SitePolicy.lean", "  | .deny, .rule => .deny",
               "  | .deny, .rule => if refused < limit then .deny else .ask",
               ("Calculus.SitePolicy.deny_rule_never_escalates",)),
    CoreMutant("sitepolicy-law-satisfy-twice", "SitePolicy.lean", "if satisfiable && !satisfied then",
               "if satisfiable then",
               ("Calculus.SitePolicy.satisfy_needs_unmet", "Calculus.SitePolicy.satisfy_once")),
    CoreMutant("sitepolicy-law-unknown-passes", "SitePolicy.lean", "  | .unknown => .owed\n  | .no =>",
               "  | .unknown => .pass\n  | .no =>",
               ("Calculus.SitePolicy.prerequisite_pass_iff", "Calculus.SitePolicy.unknown_owed")),
    CoreMutant("sitepolicy-law-once-ignored", "SitePolicy.lean",
               "(if once then .satisfyThenRefuse else .satisfyThenJudge)", ".satisfyThenRefuse",
               ("Calculus.SitePolicy.refuse_once_iff",)),
    CoreMutant("sitepolicy-law-undeclared-skill", "SitePolicy.lean", "      | .no | .unknown => .other)",
               "      | .no | .unknown => .declaredSkill)", ("Calculus.SitePolicy.need_declared_iff",)),
    CoreMutant("sitepolicy-law-host-satisfies-empty", "SitePolicy.lean",
               "clear && !needs.isEmpty && needs.foldl allStep true", "clear && needs.foldl allStep true",
               ("Calculus.SitePolicy.host_satisfiable_iff",)),
    CoreMutant("checkpoint-law-quiet-covers", "Checkpoint.lean", "  | .quiet => fresh", "  | .quiet => true",
               ("Calculus.Checkpoint.foldl_step_iff",)),
    CoreMutant("checkpoint-law-start-stale", "Checkpoint.lean",
               "(if ls.foldl step true then .yes else .no)", "(if ls.foldl step false then .yes else .no)",
               ("Calculus.Checkpoint.fresh_iff",)),
    CoreMutant("checkpoint-law-partial-met", "Checkpoint.lean", "then .yes else .no) else .unknown",
               "then .yes else .no) else .yes",
               ("Calculus.Checkpoint.fresh_unknown_unless_whole", "Calculus.Checkpoint.fresh_doubt_never_passes")),
    CoreMutant("kindscope-law-doubt-skips", "KindScope.lean", "  | none => .unknown", "  | none => .no",
               ("Calculus.kind_fact_doubt", "Calculus.kind_scope_keeps_doubt")),
    CoreMutant("kindscope-law-any-kind", "KindScope.lean", "  | some k => if k ∈ listed then .yes else .no",
               "  | some k => .yes", ("Calculus.kind_fact_told", "Calculus.kind_scope_told")),
    CoreMutant("kindscope-law-unkeyed-skips", "KindScope.lean", "else Site.applies .yes .no",
               "else Site.applies .no .no", ("Calculus.kind_scope_keeps_doubt", "Calculus.kind_scope_unscoped")),
    CoreMutant("admits-unknown", "Word.lean",
               "def admits : Tri → Bool\n  | yes => true\n  | _ => false",
               "def admits : Tri → Bool\n  | yes => true\n  | unknown => true\n  | _ => false",
               ("Calculus.Tri.admits_iff", "Calculus.Tri.unknown_mem_never_admits", "Calculus.Tri.unknown_never_admits")),
    # the sorts (#268): references only point to lower ranks
    CoreMutant("names-cycle", "Entity.lean",
               "  | observation => [run, subject]",
               "  | observation => [run, subject, row]",
               ("Calculus.Thing.names_lower",)),
    # the sorts: an actor is only ever a reported name
    CoreMutant("actor-stored", "Entity.lean",
               "  | actor => .reported",
               "  | actor => .local",
               ("Calculus.Thing.agent_never_stored",)),
    # the sorts: a record kept on an evidence class is never rewritten
    CoreMutant("evidence-rewritten", "Entity.lean",
               "  | planEvent | receipt | statement | row | observation => true",
               "  | planEvent | receipt | statement | row | observation | decision => true",
               ("Calculus.Thing.evidence_never_rewritten",)),
    # law V (#275): silence is free
    CoreMutant("silence-misfits", "Vocabulary.lean",
               "  | .no, _ => .free",
               "  | .no, _ => .misfit",
               ("Calculus.declaring_only_withholds", "Calculus.misfit_needs_declared",
                "Calculus.silence_is_free", "Calculus.untyped_never_misfit")),
    # law V: an unread declaration is untyped, never free
    CoreMutant("unread-declared-free", "Vocabulary.lean",
               "  | .unknown, _ => .untyped",
               "  | .unknown, _ => .free",
               ("Calculus.free_needs_whole",)),
    # law V: an unread list is untyped, never a misfit
    CoreMutant("unread-list-misfit", "Vocabulary.lean",
               "  | .yes, .unknown => .untyped",
               "  | .yes, .unknown => .misfit",
               ("Calculus.untyped_never_misfit", "Calculus.misfit_needs_declared")),
    # law V: a misfit decides a record
    CoreMutant("all-untyped-first", "Vocabulary.lean",
               "  if .misfit ∈ ps then .misfit\n  else if .untyped ∈ ps then .untyped\n",
               "  if .untyped ∈ ps then .untyped\n  else if .misfit ∈ ps then .misfit\n",
               ("Calculus.Fit.all_admits_iff", "Calculus.Fit.all_is_universal", "Calculus.Fit.misfit_is_witness")),
    # law V: a record of free places is free
    CoreMutant("all-empty-fits", "Vocabulary.lean",
               "  else if .fits ∈ ps then .fits\n  else .free",
               "  else if .fits ∈ ps then .fits\n  else .fits",
               ("Calculus.Fit.fits_iff", "Calculus.Fit.free_iff_silent")),
    # law V: a record that fits is admitted
    CoreMutant("fits-refused", "Vocabulary.lean",
               "def admits : Fit → Bool\n  | .free => true\n  | .fits => true",
               "def admits : Fit → Bool\n  | .free => true\n  | .fits => false",
               ("Calculus.Fit.all_admits_iff",)),
    # law V: conforms never holds of an empty universe
    CoreMutant("conforms-empty-allowed", "Vocabulary.lean",
               "def conforms (rs : List Fit) : Tri := universal false (rs.map Fit.account)",
               "def conforms (rs : List Fit) : Tri := universal true (rs.map Fit.account)",
               ("Calculus.silent_never_conforms", "Calculus.conforms_table")),
    # law V over a count: two ends differ when their values do, not their rows
    CoreMutant("differ-counts-rows", "Counted.lean",
               "  | a :: r => r.any (fun b => decide (b ≠ a))",
               "  | _ :: r => !r.isEmpty",
               ("Calculus.differ_iff",)),
    # law V over a count: every end is weighed, not all but the first
    CoreMutant("atmost-tail-only", "Counted.lean",
               "  match search w (differ es) with",
               "  match search w (differ es.tail) with",
               ("Calculus.counted_order_free", "Calculus.excess_is_witness", "Calculus.one_is_resolve",
                "Calculus.repeat_counts_once", "Calculus.single_needs_whole")),
    # law V over a count: a missing end needs every file read
    CoreMutant("atleast-partial-none", "Counted.lean",
               "def atLeastOne (w : Bool) (es : List ρ) : Tri := search w (!es.isEmpty)",
               "def atLeastOne (w : Bool) (es : List ρ) : Tri := search true (!es.isEmpty)",
               ("Calculus.missing_needs_whole",)),
    # law V over a count: a single end needs every file read
    CoreMutant("atmost-partial-yes", "Counted.lean",
               "  | .unknown => .unknown\n\n/-- What a counted",
               "  | .unknown => .yes\n\n/-- What a counted",
               ("Calculus.repeat_counts_once", "Calculus.single_needs_whole")),
    # law V over a count: an excess is a witness in any universe
    CoreMutant("excess-needs-whole", "Counted.lean",
               "  match search w (differ es) with",
               "  match search w (w && differ es) with",
               ("Calculus.excess_is_witness",)),
    # law V over a count: exactly one is at least one and at most one
    CoreMutant("one-is-some", "Counted.lean",
               "  | .one, w, es => (atLeastOne w es).and (atMostOne w es)",
               "  | .one, w, es => atLeastOne w es",
               ("Calculus.excess_is_witness", "Calculus.one_is_resolve",
                "Calculus.single_needs_whole")),
    # law T over law L's policy (#294): a list of facts that lost some is never clean
    CoreMutant("owed-short-is-some", "Gated.lean",
               "if facts.length = names then some facts else some [.unknown]",
               "some facts",
               ("Calculus.miscounted_never_clean", "Calculus.gated_owed_clean_iff")),
    # law T over law L's policy (#294): a named edge is asked
    CoreMutant("owed-named-is-none", "Gated.lean",
               "  if names = 0 then none else",
               "  if names = 1 then none else",
               ("Calculus.owed_none_iff", "Calculus.owed_counted", "Calculus.miscounted_never_clean",
                "Calculus.gated_owed_clean_iff")),
    # law T over law L's policy (#294): the table takes what law L answers
    CoreMutant("gated-skips-table", "Gated.lean",
               "  l.change s t (pass policy past reasoned)",
               "  pass policy past reasoned",
               ("Calculus.Life.gated_clean_iff", "Calculus.Life.clean_edge_unmet_refused",
                "Calculus.Life.gated_final_stays")),
    # law T over law L's policy (#294): asking only withholds
    CoreMutant("gated-none-refused", "Gated.lean",
               "  l.change s t (pass policy past reasoned)",
               "  l.change s t (match policy with | none => .refused | some _ => pass policy past reasoned)",
               ("Calculus.Life.gated_clean_iff",)),
    # a gate on a KB record (#295): the same record in other bytes is another subject
    CoreMutant("record-same-ignores-digest", "Gated.lean",
               " && decide (recId = id) && decide (recDigest = digest)",
               " && decide (recId = id)",
               ("Calculus.record_receipt_moved_never_current",)),
    # a gate on a KB record (#295): the bytes of another record are another subject
    CoreMutant("record-same-ignores-id", "Gated.lean",
               " && decide (recId = id) && decide (recDigest = digest)",
               " && decide (recDigest = digest)",
               ("Calculus.record_receipt_other_never_bound",)),
    # a gate on a KB record (#295): a record that could not be read is no subject
    CoreMutant("record-unread-is-same", "Gated.lean",
               "  !id.isEmpty && !digest.isEmpty && decide (recId = id)",
               "  decide (recId = id)",
               ("Calculus.record_unread_never_current",)),
    # a gate on a KB record (#295): a receipt decides only when bound
    CoreMutant("record-current-ignores-bound", "Gated.lean",
               "  recordBound sameRun recId recDigest id digest intact && sameDefinition && sameScope",
               "  sameDefinition && sameScope",
               ("Calculus.record_receipt_other_never_current", "Calculus.record_receipt_moved_never_current",
                "Calculus.record_unread_never_current")),
    # a gate on a KB record (#295): bound still needs an intact digest
    CoreMutant("record-bound-forgets-intact", "Gated.lean",
               "  sameRun && sameRecord recId recDigest id digest && intact",
               "  sameRun && sameRecord recId recDigest id digest",
               ("Calculus.record_bound_same",)),
    # The clock is mandatory exactly when the definition says so (#432, #433).
    CoreMutant("time-no-age-refused", "Receipt.lean",
               "if !required then .yes else", "if !required then .no else",
               ("Calculus.no_age_identity",)),
    CoreMutant("time-missing-held", "Receipt.lean",
               "| _, _, _ => .unknown", "| _, _, _ => .yes",
               ("Calculus.time_missing_never_holds",)),
    CoreMutant("time-expires-at-equality", "Receipt.lean",
               "if t - seen > ttl", "if t - seen >= ttl",
               ("Calculus.time_pin_exact",)),
    CoreMutant("counts-without-clock", "Receipt.lean",
               "(Tri.all (own :: pins)).admits", "(Tri.all pins).admits",
               ("Calculus.receipt_counts_iff",)),
    CoreMutant("citation-borrows-standing", "Receipt.lean",
               "about && gateMet && own.admits", "about && gateMet",
               ("Calculus.ground_receipt_exact", "Calculus.another_pass_cannot_renew")),
    # a gate's premises (#326): every pin holds, or the receipt does not decide
    CoreMutant("premised-ignores-pins", "Gated.lean",
               "  decides && sameSet && (Tri.all pins).admits",
               "  decides && sameSet",
               ("Calculus.premised_iff", "Calculus.premise_unheld_never_decides",
                "Calculus.premise_unresolved_never_decides")),
    # a gate's premises (#326): premises only withhold, never stand in for the receipt
    CoreMutant("premised-ignores-decides", "Gated.lean",
               "  decides && sameSet && (Tri.all pins).admits",
               "  sameSet && (Tri.all pins).admits",
               ("Calculus.premised_iff", "Calculus.premises_only_withhold",
                "Calculus.no_premises_refines")),
    # a gate's premises (#326): a gate that declares none decides as before
    CoreMutant("premised-absence-invalid", "Gated.lean",
               "  decides && sameSet && (Tri.all pins).admits",
               "  decides && sameSet && !pins.isEmpty && (Tri.all pins).admits",
               ("Calculus.premised_iff", "Calculus.no_premises_refines")),
    # a gate's premises (#326): a receipt of another declared set does not decide
    CoreMutant("premised-ignores-set", "Gated.lean",
               "  decides && sameSet && (Tri.all pins).admits",
               "  decides && (Tri.all pins).admits",
               ("Calculus.premised_iff", "Calculus.premise_set_bound")),
    # an adopted premise (#327): the completion's own reading is kept
    CoreMutant("adopt-law-erases-original", "Adopted.lean",
               "  ⟨original, adoption.getD original, adoption.isSome⟩",
               "  ⟨adoption.getD original, adoption.getD original, adoption.isSome⟩",
               ("Calculus.adopt_keeps_original",)),
    # an adopted premise: a reading under an adoption says so
    CoreMutant("adopt-law-unmarked", "Adopted.lean",
               "  ⟨original, adoption.getD original, adoption.isSome⟩",
               "  ⟨original, adoption.getD original, false⟩",
               ("Calculus.adopt_says_so",)),
    # an adopted premise: nothing is adopted implicitly
    CoreMutant("adopt-law-adopts-unadopted", "Adopted.lean",
               "  ⟨original, adoption.getD original, adoption.isSome⟩",
               "  ⟨original, adoption.getD .yes, adoption.isSome⟩",
               ("Calculus.adopt_none_refines",)),
    # an adopted premise: the step reads by the adopted revision's pin
    CoreMutant("adopt-law-ignores-adoption", "Adopted.lean",
               "  ⟨original, adoption.getD original, adoption.isSome⟩",
               "  ⟨original, original, adoption.isSome⟩",
               ("Calculus.adopt_in_force",)),
    # citations of the vocabulary (#305): a vocabulary not read whole never says gone or renamed
    CoreMutant("cited-partial-gone", "Cited.lean",
               "    if whole then (if elsewhere then .renamed else .gone) else .unverifiable",
               "    if elsewhere then .renamed else .gone",
               ("Calculus.cited_gone_needs_whole", "Calculus.cited_renamed_needs_whole",
                "Calculus.cited_partial_unverifiable")),
    # citations of the vocabulary (#305): an ambiguous name is never settled by a choice
    CoreMutant("cited-ambiguous-first", "Cited.lean",
               "  | .ambiguous => .unverifiable",
               "  | .ambiguous => .fresh",
               ("Calculus.cited_ambiguous_unverifiable", "Calculus.cited_fresh_iff")),
    # citations of the vocabulary (#305): a pin that could not be taken is not a change
    CoreMutant("cited-unread-changed", "Cited.lean",
               "    | .unread => .unverifiable",
               "    | .unread => .changed",
               ("Calculus.cited_told_names_one", "Calculus.cited_unread_unverifiable")),
    # a query (#309): a doubt stays a doubt under negation
    CoreMutant("not-flips-unknown", "Query.lean",
               "  | .no => .yes\n  | .unknown => .unknown",
               "  | .no => .yes\n  | .unknown => .yes",
               ("Calculus.not_keeps_unknown", "Calculus.lacks_needs_whole", "Calculus.expect_none_needs_whole")),
    # a query (#309): "none" needs nothing undecided
    CoreMutant("any-ignores-undecided", "Query.lean",
               "search (s.whole && s.undecided == 0) (s.rows != 0)",
               "search s.whole (s.rows != 0)",
               ("Calculus.none_needs_whole", "Calculus.expect_none_needs_whole")),
    # an expectation (#316): "none" needs a whole scan
    CoreMutant("expect-none-partial", "Query.lean",
               "  | .none => s.any.not",
               "  | .none => if s.rows = 0 then .yes else .no",
               ("Calculus.expect_none_needs_whole",)),
    # an expectation (#316): a row refutes "none"
    CoreMutant("expect-none-small-witness", "Query.lean",
               "  | .none => s.any.not",
               "  | .none => (search (s.whole && s.undecided == 0) (s.rows > 5)).not",
               ("Calculus.expect_none_needs_whole", "Calculus.expect_none_refuted_by_witness")),
    # an expectation (#316): "some" is a witness
    CoreMutant("expect-some-negated", "Query.lean",
               "  | .some => s.any\n",
               "  | .some => s.any.not\n",
               ("Calculus.expect_some_is_witness",)),
    # lifecycle invariants (#297): the search has as many rounds as there are states
    CoreMutant("reach-no-fuel", "Invariant.lean",
               "  iter es ok a states.length b",
               "  iter es ok a 0 b",
               ("Calculus.Invariant.reaches_iff",)),
    # lifecycle invariants (#297): a round reaches only allowed states
    CoreMutant("grow-no-ok", "Invariant.lean",
               "  fun t => ok t && (seen t ||",
               "  fun t => (seen t ||",
               ("Calculus.Invariant.iter_ok", "Calculus.Invariant.iter_sound",
                "Calculus.Invariant.stable_closed")),
    # lifecycle invariants (#297): an edge leads to the state it ends at
    CoreMutant("grow-any-end", "Invariant.lean",
               "decide (e.2 = t) && seen e.1)",
               "seen e.1)",
               ("Calculus.Invariant.iter_sound", "Calculus.Invariant.stable_closed")),
    # lifecycle invariants (#297): the start is the one state reached before any round
    CoreMutant("seed-anywhere", "Invariant.lean",
               "  fun t => decide (t = x) && ok t",
               "  fun t => ok t",
               ("Calculus.Invariant.iter_ok", "Calculus.Invariant.iter_sound")),
    # lifecycle invariants (#297): a written change is an edge of the lifecycle
    CoreMutant("edges-all-pairs", "Invariant.lean",
               "    (states.filter fun t => decide (l.way s t \u2260 .none)).map fun t => (s, t)",
               "    (states.filter fun _ => true).map fun t => (s, t)",
               ("Calculus.Invariant.mem_edges",)),
    # lifecycle invariants (#297): "never" holds when the end is not reached
    CoreMutant("invariant-no-path-unnegated", "Invariant.lean",
               "  !reaches (edges l states) states (fun _ => true) a b",
               "  reaches (edges l states) states (fun _ => true) a b",
               ("Calculus.Invariant.noPath_iff",)),
    # lifecycle invariants (#297): "reaches final" needs the state reached to be final
    CoreMutant("can-finish-any-reached", "Invariant.lean",
               "reaches (edges l states) states (fun _ => true) a t && l.final t",
               "reaches (edges l states) states (fun _ => true) a t",
               ("Calculus.Invariant.canFinish_iff",)),
    # lifecycle invariants (#297): "through z" leaves z out of the search
    CoreMutant("through-visits-all", "Invariant.lean",
               "  !reaches (edges l states) states (fun t => decide (t \u2260 z)) a b",
               "  !reaches (edges l states) states (fun _ => true) a b",
               ("Calculus.Invariant.passesVia_iff",)),
    # lifecycle invariants (#297): a round follows the edges
    CoreMutant("grow-no-edges", "Invariant.lean",
               "(seen t || es.any fun e => decide (e.2 = t) && seen e.1)",
               "(seen t || false)",
               ("Calculus.Invariant.iter_sound", "Calculus.Invariant.stable_closed")),
    # a path (#309): every hop is an edge
    CoreMutant("chain-skips-hop", "Query.lean",
               "  | a, p :: ps, b => decide ((a, p) \u2208 es) && chain es p ps b",
               "  | a, p :: ps, b => chain es p ps b",
               ("Calculus.chain_spec",)),
    # a path (#309): the empty path ends where it began
    CoreMutant("chain-nil-anywhere", "Query.lean",
               "  | a, [], b => a == b",
               "  | a, [], b => true",
               ("Calculus.chain_spec",)),
    # a path (#309): "no path" needs a walk that was complete
    CoreMutant("unreachable-ignores-complete", "Query.lean",
               "def unreachable (complete found : Bool) : Tri := search complete found",
               "def unreachable (complete found : Bool) : Tri := search true found",
               ("Calculus.unreachable_needs_complete",)),
    # the next steps (#309): nothing is listed from a final state, nor an edge off the table
    CoreMutant("next-from-final", "Query.lean",
               "  (states.filter fun t => decide (l.way s t \u2260 .none)).map fun t => (t, l.way s t)",
               "  (states.filter fun _ => true).map fun t => (t, l.way s t)",
               ("Calculus.Life.next_complete", "Calculus.Life.next_final_empty")),
    # a query (#309): an unread value is never told
    CoreMutant("holds-unread-no", "Query.lean",
               "  | .unread, _ => .unknown\n  | .int i, .int j",
               "  | .unread, _ => .no\n  | .int i, .int j",
               ("Calculus.holds_unread_unknown",)),
    # a query (#309): nothing converts, a text is no integer
    CoreMutant("holds-coerces", "Query.lean",
               "  | _, _ => .no\n\n/-- A text against",
               "  | .text, .int _ => .yes\n  | _, _ => .no\n\n/-- A text against",
               ("Calculus.holds_no_coercion",)),
    # a query (#309): a row that matches is a witness
    CoreMutant("matched-skips-first", "Query.lean",
               "def matched (clauses : List Tri) : Tri := Tri.all clauses",
               "def matched (clauses : List Tri) : Tri := Tri.all clauses.tail",
               ("Calculus.shown_is_witness",)),
    # a query (#309): a record that could not be told is counted, never dropped
    CoreMutant("listing-ignores-undecided", "Query.lean",
               "  rs.countP fun cs => decide (matched cs = .unknown)",
               "  rs.countP fun _ => false",
               ("Calculus.listing_complete",)),
    # law T over data: an unlisted edge is off the table
    CoreMutant("table-unlisted-clean", "Life.lean",
               "      | false, false => .none\n  final := final",
               "      | false, false => .clean\n  final := final",
               ("Calculus.Life.ofTable_past", "Calculus.Life.ofTable_unlisted")),
    # law T over data: a change to the same state is not a change
    CoreMutant("table-same-edge", "Life.lean",
               "    if final s || decide (s = t) then .none",
               "    if final s then .none",
               ("Calculus.Life.ofTable_same",)),
    # law T over data: an edge listed only as past is never clean
    CoreMutant("table-past-clean", "Life.lean",
               "      | false, true => .past",
               "      | false, true => .either",
               ("Calculus.Life.ofTable_past",)),
    # law T (#269): off the table, refused
    CoreMutant("take-off-table", "Life.lean",
               "  | .none, _ => .refused\n",
               "  | .none, a => a\n",
               ("Calculus.Life.off_table_refused", "Calculus.Life.ofTable_past", "Calculus.Life.reopen_never_clean")),
    # law T: an edge taken only cleanly refuses the way past
    CoreMutant("clean-edge-past", "Life.lean",
               "  | .clean, .onRecord => .refused\n",
               "",
               ("Calculus.Life.clean_edge_never_past",)),
    # law T: an edge taken only by the way past refuses a clean answer
    CoreMutant("past-edge-clean", "Life.lean",
               "  | .past, .clean => .refused\n",
               "",
               ("Calculus.Life.ofTable_past", "Calculus.Life.past_edge_never_clean")),
    # law T: a table never makes an answer
    CoreMutant("take-makes-answer", "Life.lean",
               "  | .past, .clean => .refused\n",
               "  | .past, .clean => .onRecord\n",
               ("Calculus.Life.change_only_withholds",)),
    # law T: a sequence of changes is along written edges
    CoreMutant("along-off-table", "Life.lean",
               "  | step {s t u : S} : l.way s t ≠ .none → Along l t u → Along l s u",
               "  | step {s t u : S} : Along l t u → Along l s u",
               ("Calculus.Life.kept_along", "Calculus.Life.final_along")),
    # law T: the cursor is the first open place
    CoreMutant("first-open-final", "Life.lean",
               "  | x :: xs => if l.final x then (firstOpen l xs).map (· + 1) else some 0",
               "  | x :: xs => if l.final x then some 0 else (firstOpen l xs).map (· + 1)",
               ("Calculus.Life.firstOpen_some", "Calculus.Life.firstOpen_none", "Calculus.Life.firstOpen_le")),
    # law T: a whole over no part closed cleanly
    CoreMutant("join-empty-past", "Life.lean",
               "  | [] => on .checked\n",
               "  | [] => past\n",
               ("Calculus.Manner.join_clean_iff",)),
    # law T: the join is the weaker of two
    CoreMutant("join-stronger", "Life.lean",
               "def join (a b : Manner) : Manner := if a.rank < b.rank then b else a",
               "def join (a b : Manner) : Manner := if a.rank < b.rank then a else b",
               ("Calculus.Manner.rank_join",)),
    # law T: the way past is the weakest manner
    CoreMutant("past-not-weakest", "Life.lean",
               "  | past => 4\n",
               "  | past => 2\n",
               ("Calculus.Manner.rank_inj", "Calculus.Manner.past_absorbs")),
    # law T: judging against the present keeps state and manner
    CoreMutant("refresh-drops-manner", "Life.lean",
               "  { r with current := now }",
               "  { r with current := now, manner := none }",
               ("Calculus.Reading.refresh_keeps",)),
    # law T: a decided decision is never undecided
    CoreMutant("decided-undone", "Life.lean",
               "  | .accepted, .deferred => .clean",
               "  | .accepted, .draft => .clean",
               ("Calculus.Life.decided_kept",)),
    # law T: no decision edge is the way past
    CoreMutant("decision-edge-past", "Life.lean",
               "  | .applied, .verified => .clean",
               "  | .applied, .verified => .past",
               ("Calculus.Life.decision_never_past",)),
    # the sorts: a rewritten sort has a table or is declared free
    CoreMutant("ticket-no-table", "Entity.lean",
               "  | investigation | ticket => .free",
               "  | investigation => .free",
               ("Calculus.Thing.rewritten_has_table",)),
    # the sorts: a definition has no states
    CoreMutant("definition-has-life", "Entity.lean",
               "  | run => .run\n",
               "  | run | definition => .run\n",
               ("Calculus.Thing.definition_has_no_life",)),
    # law L (#241): the way past is never clean
    CoreMutant("pass-past-clean", "Word.lean",
               "  if past then (if reasoned then .onRecord else .refused)",
               "  if past then (if reasoned then .clean else .refused)",
               ("Calculus.pass_clean_iff", "Calculus.past_never_clean")),
    # law L: the way past needs a reason
    CoreMutant("pass-past-unreasoned", "Word.lean",
               "  if past then (if reasoned then .onRecord else .refused)",
               "  if past then (if reasoned then .onRecord else .onRecord)",
               ("Calculus.past_needs_reason",)),
    # law L: a policy's requirements are read
    CoreMutant("pass-ignores-reqs", "Word.lean",
               "    | some reqs => if (Tri.all reqs).admits then .clean else .refused",
               "    | some reqs => .clean",
               ("Calculus.pass_clean_iff",)),
    CoreMutant("and-unknown-beats-no", "Word.lean",
               "  | no, _ => no\n  | _, no => no\n  | unknown, _ => unknown\n",
               "  | unknown, _ => unknown\n  | no, _ => no\n  | _, no => no\n",
               ("Calculus.Tri.and_comm", "Calculus.Tri.and_eq_no")),
    CoreMutant("all-empty-unknown", "Word.lean",
               "def all (ts : List Tri) : Tri := ts.foldr and yes",
               "def all (ts : List Tri) : Tri := ts.foldr and unknown",
               ("Calculus.Tri.all_append", "Calculus.Tri.all_eq_yes")),
    CoreMutant("join-ask-beats-deny", "Word.lean",
               "  | deny, _ => deny\n  | _, deny => deny\n  | ask, _ => ask\n",
               "  | ask, _ => ask\n  | deny, _ => deny\n  | _, deny => deny\n",
               ("Calculus.Decision.join_comm",)),
    CoreMutant("admit-ignores-unknown", "Word.lean",
               "  if (Tri.all reqs).admits then .pass else action.decision",
               "  if Tri.all reqs != .no then .pass else action.decision",
               ("Calculus.admit_pass_iff",)),
    CoreMutant("remainder-counts-declared-out", "Account.lean",
               "def remainder (ms : List Member) : Nat := ms.countP (· = .remainder)",
               "def remainder (ms : List Member) : Nat := ms.countP (· ≠ .judged)",
               ("Calculus.declared_out_never_counts", "Calculus.remainder_counts", "Calculus.whole_iff_no_remainder")),
    CoreMutant("whole-ignores-remainder", "Account.lean",
               "def whole (ms : List Member) : Bool := remainder ms == 0",
               "def whole (ms : List Member) : Bool := remainder ms == remainder ms",
               ("Calculus.whole_counts", "Calculus.whole_iff_no_remainder")),
    CoreMutant("universal-skips-whole", "Account.lean",
               "  else if !whole (ms.map (·.1)) then .unknown\n",
               "",
               ("Calculus.universal_yes_iff",)),
    CoreMutant("universal-empty-yes", "Account.lean",
               "  else if (judgedOf ms).isEmpty && !allowEmpty then .unknown\n",
               "",
               ("Calculus.universal_yes_iff",)),
    CoreMutant("reported-accepted", "Evidence.lean",
               "  | .waived => a.waived\n  | _ => false",
               "  | .waived => a.waived\n  | .reported => a.waived\n  | _ => false",
               ("Calculus.reported_never_met",)),
    CoreMutant("attested-reads-satisfied", "Evidence.lean",
               "    | .attested, _ => .attested",
               "    | .attested, _ => .satisfied",
               ("Calculus.class_never_promoted", "Calculus.satisfied_only_by_current_pass")),
    CoreMutant("inf-is-or", "Evidence.lean",
               "  ⟨a.satisfied && b.satisfied, a.attested && b.attested, a.waived && b.waived⟩",
               "  ⟨a.satisfied || b.satisfied, a.attested || b.attested, a.waived || b.waived⟩",
               ("Calculus.inf_assoc", "Calculus.inf_comm", "Calculus.inf_top", "Calculus.met_inf")),
    CoreMutant("deciding-takes-oldest", "Evidence.lean",
               "  (rs.filter counts).foldl\n    (fun best r => match best with\n      | none => some r\n      | some b => if seq b ≤ seq r then some r else some b) none",
               "  (rs.filter counts).foldl\n    (fun best r => match best with\n      | none => some r\n      | some b => if seq r ≤ seq b then some r else some b) none",
               ("Calculus.deciding_is_newest", "Calculus.deciding_mem", "Calculus.deciding_none_iff")),
    CoreMutant("deciding-counts-unbound", "Evidence.lean",
               "  (rs.filter counts).foldl\n    (fun best r => match best with\n      | none => some r\n      | some b => if seq b ≤ seq r then some r else some b) none",
               "  rs.foldl\n    (fun best r => match best with\n      | none => some r\n      | some b => if seq b ≤ seq r then some r else some b) none",
               ("Calculus.deciding_is_newest", "Calculus.deciding_mem", "Calculus.deciding_none_iff", "Calculus.uncounted_never_decides")),
    CoreMutant("own-takes-other", "Evidence.lean",
               "  | .own, .named | .own, .this => true",
               "  | .own, .named | .own, .this | .own, .other => true",
               ("Calculus.other_never_answers_bound", "Calculus.own_is_unshared")),
    CoreMutant("answers-ignores-ground", "Evidence.lean",
               "  c.grounds && w.takes c.issuer && (Tie.of c.named c.aim).bound w.binding",
               "  w.takes c.issuer && (Tie.of c.named c.aim).bound w.binding",
               ("Calculus.answers_inf", "Calculus.answers_needs_ground", "Calculus.issuer_refines_class", "Calculus.want_narrows", "Calculus.want_top")),
    CoreMutant("answers-ignores-takes", "Evidence.lean",
               "  c.grounds && w.takes c.issuer && (Tie.of c.named c.aim).bound w.binding",
               "  c.grounds && (Tie.of c.named c.aim).bound w.binding",
               ("Calculus.answers_inf", "Calculus.answers_needs_taken", "Calculus.issuer_refines_class", "Calculus.want_narrows")),
    CoreMutant("named-wins-over-other", "Evidence.lean",
               "  | .other, _ => .other\n  | _, true => .named",
               "  | _, true => .named\n  | .other, _ => .other",
               ("Calculus.other_never_answers_bound", "Calculus.tie_other_wins")),
    CoreMutant("unnamed-this-named", "Evidence.lean",
               "  | .this, false => .this",
               "  | .this, false => .named",
               ("Calculus.tie_named_needs_naming",)),
    CoreMutant("own-drops-named", "Evidence.lean",
               "  | .own, .named | .own, .this => true",
               "  | .own, .this => true",
               ("Calculus.answers_inf", "Calculus.bound_mono")),
    CoreMutant("inf-takes-looser", "Evidence.lean",
               "def Binding.min (a b : Binding) : Binding := if a.rank ≤ b.rank then a else b",
               "def Binding.min (a b : Binding) : Binding := if a.rank ≤ b.rank then b else a",
               ("Calculus.answers_inf",)),
    CoreMutant("statement-checked", "Evidence.lean",
               "  | .statement => .attested\n  | _ => .checked",
               "  | _ => .checked",
               ("Calculus.attested_only_statement",)),
    CoreMutant("need-default-loosens-named", "Evidence.lean",
               "  if listedOwn then .own else if named then .named else if defaultOwn then .own else .any",
               "  if listedOwn || defaultOwn then .own else if named then .named else .any",
               ("Calculus.need_default_narrows", "Calculus.need_default_keeps_named")),
    CoreMutant("account-read-set-aside", "Account.lean",
               "  if read then .judged",
               "  if read && !stated then .judged",
               ("Calculus.read_never_set_aside",)),
    CoreMutant("account-other-bytes", "Account.lean",
               "  else if stated && aboutPresent then .declaredOut",
               "  else if stated then .declaredOut",
               ("Calculus.set_aside_needs_present",)),
    CoreMutant("account-set-aside-judges", "Account.lean",
               "  else .remainder\n",
               "  else .judged\n",
               ("Calculus.set_aside_never_judged", "Calculus.set_aside_needs_present")),
    CoreMutant("site-skips-on-doubt", "Site.lean",
               "  !(included == .no || excluded == .yes)",
               "  !(included != .yes || excluded == .yes)",
               ("Calculus.doubt_keeps_rule", "Calculus.skip_needs_told")),
    CoreMutant("site-ignores-exclusion", "Site.lean",
               "  !(included == .no || excluded == .yes)",
               "  !(included == .no || (excluded == .yes && false))",
               ("Calculus.applies_told", "Calculus.excluded_never_applies")),
    CoreMutant("undecided-passes-closed", "Site.lean",
               "  | .ask => .ask\n  | .deny => .deny\n\ndef Site.decide",
               "  | .ask => .pass\n  | .deny => .deny\n\ndef Site.decide",
               ("Calculus.closed_pass_iff",)),
    CoreMutant("posture-overrides-judged", "Site.lean",
               "  | .judged d => d\n",
               "  | .judged _ => p.undecided\n",
               ("Calculus.closed_pass_iff", "Calculus.judged_unchanged", "Calculus.open_is_declared", "Calculus.stricter_never_loosens")),
    CoreMutant("stricter-takes-first", "Site.lean",
               "  | .deny, _ | _, .deny => .deny\n  | .ask, _ | _, .ask => .ask\n  | .open, .open => .open",
               "  | a, _ => a",
               ("Calculus.stricter_comm", "Calculus.stricter_open_left")),
    CoreMutant("timely-overrides-read", "Site.lean",
               "  | .read d => d\n  | .notInTime a => Decision.join a late",
               "  | .read _ => late\n  | .notInTime a => Decision.join a late",
               ("Calculus.timely_read_decides", "Calculus.timely_closed_never_passes")),
    CoreMutant("timely-drops-matched-action", "Site.lean",
               "  | .notInTime a => Decision.join a late",
               "  | .notInTime _ => late",
               ("Calculus.timely_never_weakens_action",)),
    CoreMutant("timely-unmatched-passes", "Site.lean",
               "  | .notMatched => late",
               "  | .notMatched => .pass",
               ("Calculus.timely_closed_never_passes",)),
    CoreMutant("scope-keeps-run-records", "Scope.lean",
               "  !(holdsKb && runRecord) && inScope",
               "  inScope",
               ("Calculus.Scope.run_records_never_subject",)),
    CoreMutant("scope-drops-non-runs", "Scope.lean",
               "  !(holdsKb && runRecord) && inScope",
               "  false",
               ("Calculus.Scope.subject_covers_outside_runs",)),
    CoreMutant("resolve-first-wins", "Referent.lean",
               "    | .some r => if rest.all (fun c' => c'.referent == some r) then .one r else .ambiguous",
               "    | .some r => .one r",
               ("Calculus.resolve_one_agree", "Calculus.resolve_one_mem")),
    CoreMutant("resolve-falls-back", "Referent.lean",
               "  match cs.filter (Candidate.top cs) with",
               "  match cs with",
               ("Calculus.resolve_one_agree", "Calculus.resolve_one_mem")),
    CoreMutant("resolve-ignores-missing-offer", "Referent.lean",
               "if rest.all (fun c' => c'.referent == some r) then",
               "if rest.all (fun c' => c'.referent == some r || c'.referent == none) then",
               ("Calculus.resolve_one_agree",)),
    CoreMutant("settle-keeps-change-behind", "Referent.lean",
               "  else if ws.claimsChange w && !refutable then ws.unknown\n",
               "",
               ("Calculus.change_needs_refutable",)),
    # another name (#22): a phrase that resolves is never offered
    CoreMutant("nameable-ignores-resolution", "Referent.lean",
               "  res = .none ∧ carries = true ∧ t ∉ shown\n",
               "  True ∧ carries = true ∧ t ∉ shown\n",
               ("Calculus.nameable_unresolved", "Calculus.nameable_ambiguous_never")),
    # another name (#22): a thing shown first was not missed
    CoreMutant("nameable-ignores-shown", "Referent.lean",
               "  res = .none ∧ carries = true ∧ t ∉ shown\n",
               "  res = .none ∧ carries = true ∧ True\n",
               ("Calculus.nameable_unshown",)),
    # --at (#43): as of a commit, only a verdict resolved at that commit
    CoreMutant("as-of-any-snapshot", "Referent.lean",
               "  settle ws (decide (s = c)) true w",
               "  settle ws true true w",
               ("Calculus.asOf_elsewhere_unknown",)),
    CoreMutant("as-of-withholds-all", "Referent.lean",
               "  settle ws (decide (s = c)) true w",
               "  settle ws false true w",
               ("Calculus.asOf_at_commit",)),
    # links from history (#31): a derived edge is beside the records, and
    # "no tracker item" needs the whole walk (law U)
    CoreMutant("derived-counted", "History.lean",
               "def Held.records (h : Held) : KB := h.kb",
               "def Held.records (h : Held) : KB := { h.kb with links := h.kb.links ++ h.derived.map Derived.asLink }",
               ("Calculus.History.derived_never_a_record",)),
    CoreMutant("tracker-ignores-witness", "History.lean",
               "def tracked (w : Walk) : Tri := search (whole w.members) w.found",
               "def tracked (w : Walk) : Tri := search (whole w.members) false",
               ("Calculus.History.tracked_witness",)),
    CoreMutant("tracker-never-none", "History.lean",
               "def tracked (w : Walk) : Tri := search (whole w.members) w.found",
               "def tracked (w : Walk) : Tri := search false w.found",
               ("Calculus.History.whole_walk_none", "Calculus.History.no_tracker_needs_whole")),
    CoreMutant("shallow-walk-whole", "History.lean",
               "  (if w.shallow then [Member.remainder] else []) ++\n",
               "  ([] : List Member) ++\n",
               ("Calculus.History.shallow_never_none",)),
    CoreMutant("cut-walk-whole", "History.lean",
               "    (if w.cut then [Member.remainder] else []) ++\n",
               "    ([] : List Member) ++\n",
               ("Calculus.History.cut_never_none",)),
    CoreMutant("unread-trailer-ignored", "History.lean",
               "    List.replicate w.unread Member.remainder\n\n",
               "    ([] : List Member)\n\n",
               ("Calculus.History.unread_never_none",)),
    CoreMutant("settle-judges-unresolved", "Referent.lean",
               "  if !resolved then ws.unknown\n",
               "  if false then ws.unknown\n",
               ("Calculus.change_needs_refutable", "Calculus.judge_needs", "Calculus.unresolved_never_judged")),
    CoreMutant("settle-drops-fresh", "Referent.lean",
               "  else if ws.claimsChange w && !refutable then ws.unknown\n  else w",
               "  else if ws.claimsChange w && !refutable then ws.unknown\n  else ws.unknown",
               ("Calculus.settle_identity", "Calculus.unclaimed_survives")),
    CoreMutant("refines-up-to-unknown", "Knowledge.lean",
               "def Words.refines (v w : W) : Prop := v = w ∨ v = ws.unknown",
               "def Words.refines (v w : W) : Prop := v = w ∨ w = ws.unknown",
               ("Calculus.Words.refines_trans", "Calculus.Words.unknown_refines",
                "Calculus.Words.refines_unknown_iff", "Calculus.Words.told_refines",
                "Calculus.Words.refines_disagree", "Calculus.Tri.words_refines_iff",
                "Calculus.settle_monotone", "Calculus.settle_below")),
    CoreMutant("unknown-told", "Knowledge.lean",
               "def Words.told (w : W) : Prop := w ≠ ws.unknown",
               "def Words.told (w : W) : Prop := True",
               ("Calculus.Words.told_refines", "Calculus.Words.unknown_never_told")),
    CoreMutant("search-partial-says-no", "Account.lean",
               "  if found then .yes else if isWhole then .no else .unknown",
               "  if found then .yes else .no",
               ("Calculus.absence_needs_whole",)),
    # the dual of search (#475): one counterexample refutes; holding needs the whole
    CoreMutant("every-calc-partial-yes", "Account.lean",
               "  if counter then .no else if isWhole then .yes else .unknown",
               "  if counter then .no else .yes",
               ("Calculus.every_yes_needs_whole",)),
    CoreMutant("every-calc-counter-needs-whole", "Account.lean",
               "  if counter then .no else if isWhole then .yes else .unknown",
               "  if counter && isWhole then .no else if isWhole then .yes else .unknown",
               ("Calculus.every_no_iff",)),
    # law V over a chain (#292): out of fuel is not a whole chain
    CoreMutant("climb-fuel-out-whole", "Kinds.lean",
               "  | 0, k => ([k], false)",
               "  | 0, k => ([k], true)",
               ("Calculus.climb_complete", "Calculus.climb_whole_root", "Calculus.unread_never_no")),
    # law V: an unread declaration is not a root
    CoreMutant("climb-unread-whole", "Kinds.lean",
               "    | .unread => ([k], false)",
               "    | .unread => ([k], true)",
               ("Calculus.climb_unread",)),
    # law V: the kind itself is a candidate
    CoreMutant("isA-skips-kind", "Kinds.lean",
               "  search (climb up fuel k).2 ((climb up fuel k).1.any listed)",
               "  search (climb up fuel k).2 ((climb up fuel k).1.tail.any listed)",
               ("Calculus.isA_complete", "Calculus.isA_flat", "Calculus.isA_witness")),
    # law V over a typed value: nothing converts
    CoreMutant("typed-coerces", "Kinds.lean",
               "  | .bool, .bool, _ => .yes\n",
               "  | .bool, .bool, _ => .yes\n  | .int _ _, .bool, _ => .yes\n",
               ("Calculus.typed_no_coercion",)),
    # law V: a bound that is given holds
    CoreMutant("range-strict", "Kinds.lean",
               "| some l => decide (l ≤ i)",
               "| some l => decide (l < i)",
               ("Calculus.typed_range",)),
    # law V: an enumerated word is one of those listed
    CoreMutant("enum-always", "Kinds.lean",
               "  | .oneOf, .text, a => if a then .yes else .no",
               "  | .oneOf, .text, _ => .yes",
               ("Calculus.typed_enum",)),
    # law V: a value that could not be read is not told
    CoreMutant("unread-value-no", "Kinds.lean",
               "  | _, .unread, _ => .unknown",
               "  | _, .unread, _ => .no",
               ("Calculus.unread_value_untyped",)),
    # law V (#938): `null` fits only where the field allows it
    CoreMutant("null-fits-always", "Kinds.lean",
               "  | .null => if nullable then .yes else .no",
               "  | .null => .yes",
               ("Calculus.valued_false", "Calculus.valued_null")),
    # law V (#938): where the field allows `null`, it fits
    CoreMutant("null-fits-never", "Kinds.lean",
               "  | .null => if nullable then .yes else .no",
               "  | .null => .no",
               ("Calculus.valued_null",)),
    # law V (#938): allowing `null` changes no other value
    CoreMutant("nullable-widens", "Kinds.lean",
               "  | v => typed s v a\n\n/-- At least",
               "  | v => if nullable then .yes else typed s v a\n\n/-- At least",
               ("Calculus.valued_conservative",)),
    # law V (#938): a field judges a value as `typed` does
    CoreMutant("value-among-assumed", "Kinds.lean",
               "  | v => typed s v a\n\n/-- At least",
               "  | v => typed s v true\n\n/-- At least",
               ("Calculus.valued_conservative", "Calculus.valued_false")),
    # law V (#938): one witness is enough
    CoreMutant("any-needs-all", "Kinds.lean",
               "  if .yes \u2208 ts then .yes else",
               "  if ts.all (\u00b7 == .yes) then .yes else",
               ("Calculus.any_eq_no", "Calculus.any_eq_yes")),
    # law V (#938): a doubt is not a refusal
    CoreMutant("any-doubt-is-no", "Kinds.lean",
               " else if ts.all (\u00b7 == .no) then .no",
               " else if ts.all (\u00b7 != .yes) then .no",
               ("Calculus.any_eq_no",)),
    # law V (#938): one bad item decides
    CoreMutant("each-ignores-bad-item", "Kinds.lean",
               "  if list then Tri.all items else .no",
               "  if list then Tri.all (items.filter (\u00b7 != .no)) else .no",
               ("Calculus.each_unread_never_fits", "Calculus.each_witness", "Calculus.each_yes_iff")),
    # law V (#938): an item not read is not a fit
    CoreMutant("each-ignores-unread", "Kinds.lean",
               "  if list then Tri.all items else .no",
               "  if list then Tri.all (items.filter (\u00b7 != .unknown)) else .no",
               ("Calculus.each_unread_never_fits", "Calculus.each_witness", "Calculus.each_yes_iff")),
    # law V (#938): an empty list fits
    CoreMutant("each-empty-misfits", "Kinds.lean",
               "  if list then Tri.all items else .no",
               "  if list then (if items = [] then .no else Tri.all items) else .no",
               ("Calculus.each_unread_never_fits", "Calculus.each_yes_iff")),
    # law V (#938): a value that is no list does not fit
    CoreMutant("each-scalar-fits", "Kinds.lean",
               "  if list then Tri.all items else .no",
               "  if list then Tri.all items else .yes",
               ("Calculus.each_scalar", "Calculus.each_unread_never_fits", "Calculus.each_yes_iff")),
    # law V (#938): a pair takes both ends
    CoreMutant("paired-first-side-only", "Kinds.lean",
               "  Tri.any (pairs.map fun p => p.1.and p.2)",
               "  Tri.any (pairs.map fun p => p.1)",
               ("Calculus.paired_never_misfit_unread", "Calculus.paired_no_iff", "Calculus.paired_product", "Calculus.paired_unknown_never_fits", "Calculus.paired_yes_iff")),
    # law V (#938): a link not told is not a fit
    CoreMutant("paired-unknown-fits", "Kinds.lean",
               "  Tri.any (pairs.map fun p => p.1.and p.2)",
               "  if Tri.any (pairs.map fun p => p.1.and p.2) = .unknown then .yes\n  else Tri.any (pairs.map fun p => p.1.and p.2)",
               ("Calculus.paired_never_misfit_unread", "Calculus.paired_no_iff", "Calculus.paired_product", "Calculus.paired_unknown_never_fits", "Calculus.paired_yes_iff")),
    # law V (#938): one pair refusing does not refuse the link
    CoreMutant("paired-any-side-misfits", "Kinds.lean",
               "  Tri.any (pairs.map fun p => p.1.and p.2)",
               "  if pairs.any (fun p => p.1 == .no || p.2 == .no) then .no\n  else Tri.any (pairs.map fun p => p.1.and p.2)",
               ("Calculus.paired_never_misfit_unread", "Calculus.paired_no_iff", "Calculus.paired_product", "Calculus.paired_unknown_never_fits", "Calculus.paired_yes_iff")),
    # law R over namespaces (#298): an ambiguity in the own namespace is never settled by the root
    CoreMutant("scoped-ambiguous-falls", "Namespaces.lean",
               "  | .none => root\n  | r => r",
               "  | .none => root\n  | .ambiguous => root\n  | r => r",
               ("Calculus.scoped_ambiguous_never_one", "Calculus.scoped_one_from", "Calculus.scoped_own_first")),
    # law R: the own namespace comes first
    CoreMutant("scoped-root-first", "Namespaces.lean",
               "  scopedRes (resolve own) (resolve root)",
               "  scopedRes (resolve root) (resolve own)",
               ("Calculus.scoped_ambiguous_never_one", "Calculus.scoped_one_from", "Calculus.scoped_own_first")),
    # law R: a qualified name is exactly the declarations at its path
    CoreMutant("qualified-other-paths", "Namespaces.lean",
               "  (ds.filter (fun d => d.1 == path)).map",
               "  (ds.filter (fun d => d.1 != path)).map",
               ("Calculus.qualified_exact",)),
    # the vocabulary checker (#300): a chain that never ends is reported
    CoreMutant("cycle-is-wf", "Ontology.lean",
               "  [.kindTwice d.name, .chainBroken d.name] ++\n",
               "  [.kindTwice d.name] ++\n",
               ("Calculus.Ontology.check_sound",)),
    # the vocabulary checker (#300): an `is_a` naming nothing is reported
    CoreMutant("undeclared-parent-ok", "Ontology.lean",
               "  d.parent.toList.map (.parentUndeclared d.name) ++\n",
               "  ([] : List Fault) ++\n",
               ("Calculus.Ontology.check_sound",)),
    # the vocabulary checker (#300): an edge out of a final state is reported
    CoreMutant("final-leaves-ok", "Ontology.lean",
               "    [.edgeUndeclared d.name e.1 e.2, .edgeFromFinal d.name e.1 e.2, .edgeTwice d.name e.1 e.2]) ++",
               "    [.edgeUndeclared d.name e.1 e.2, .edgeTwice d.name e.1 e.2]) ++",
               ("Calculus.Ontology.check_sound",)),
    # the vocabulary checker (#300): a sound field is never reported
    CoreMutant("extra-fault", "Ontology.lean",
               "(fun f => f.key = key ∧ f.shape.inverted = true))",
               "(fun f => f.key = key ∧ f.shape.inverted = false))",
               ("Calculus.Ontology.check_complete", "Calculus.Ontology.check_sound",
                "Calculus.Ontology.harbor_wf")),
    # the vocabulary checker (#300): everything it reports holds
    CoreMutant("check-reports-all", "Ontology.lean",
               "def check (v : Vocabulary) : List Fault := (candidates v).filter (·.bad v)",
               "def check (v : Vocabulary) : List Fault := (candidates v).filter (fun f => f.bad v || true)",
               ("Calculus.Ontology.check_witness", "Calculus.Ontology.check_complete",
                "Calculus.Ontology.harbor_wf")),
    # a record against a vocabulary (#301): an untyped place is not a fit
    CoreMutant("fits-with-untyped", "Vocabulary.lean",
               "  else if .untyped ∈ ps then .untyped\n  else if .fits ∈ ps then .fits\n",
               "  else if .fits ∈ ps then .fits\n",
               ("Calculus.Fit.all_admits_iff", "Calculus.Fit.all_is_universal", "Calculus.Fit.fits_iff",
                "Calculus.Fit.free_iff_silent")),
    # a record against a vocabulary (#301): a key an ancestor requires is a place
    CoreMutant("own-kind-only", "Instance.lean",
               "    let ds := v.chainDecls w\n",
               "    let ds := (v.chainDecls w).take 1\n",
               ("Calculus.Instance.ancestor_speaks", "Calculus.Instance.lonely_misfit")),
    # a record against a vocabulary (#301): a count over a whole KB is told
    CoreMutant("count-never-whole", "Instance.lean",
               "&& yes.all (fun l => l.target.isSome) &&",
               "&& false &&",
               ("Calculus.Instance.wf_decides",)),
    # the words the readers share (#340): a closed word ends a link, told or not
    CoreMutant("live-closed-counts", "Instance.lean",
               "  if state ∈ closedWords then .no\n",
               "  if False then .no\n",
               ("Calculus.Instance.live_closed_never_counts", "Calculus.Instance.live_yes_iff")),
    # an unread lifecycle leaves a link untold
    CoreMutant("live-unread-counts", "Instance.lean",
               "  else .unknown\n\n/-- A link whose status",
               "  else .yes\n\n/-- A link whose status",
               ("Calculus.Instance.live_final_never_counts", "Calculus.Instance.live_unknown_when_lifecycle_unread",
                "Calculus.Instance.live_yes_iff")),
    # a final state ends a link
    CoreMutant("live-final-counts", "Instance.lean",
               "  else if told then (if state ∈ finals then .no else .yes)\n",
               "  else if told then .yes\n",
               ("Calculus.Instance.live_final_never_counts", "Calculus.Instance.live_yes_iff")),
    # a told lifecycle tells every link
    CoreMutant("live-told-doubts", "Instance.lean",
               "  else if told then (if state ∈ finals then .no else .yes)\n",
               "  else if told then (if state ∈ finals then .no else .unknown)\n",
               ("Calculus.Instance.live_told_known", "Calculus.Instance.live_yes_iff")),
    # an empty list is no value
    CoreMutant("present-empty-list", "Instance.lean",
               "  | .list t, _ => t\n",
               "  | .list _, _ => true\n",
               ("Calculus.Instance.present_never_empty",)),
    # a boolean is a value only for a key a field declares
    CoreMutant("present-bool-always", "Instance.lean",
               "  | .bool, typed => typed\n",
               "  | .bool, _ => true\n",
               ("Calculus.Instance.present_bool_iff_typed",)),
    # out: counts live links only (D1)
    CoreMutant("out-any-link", "Where.lean",
               "    (ls.any (fun l => decide (l.live t = .yes) && l.target.isSome))",
               "    (ls.any (fun l => l.target.isSome))",
               ("Calculus.Instance.out_is_count", "Calculus.Instance.out_closed_never_counts",
                "Calculus.Instance.out_alias_witness")),
    # out: "none" needs the whole
    CoreMutant("out-none-partial", "Where.lean",
               "  search (kb.whole && ls.all (fun l => decide (l.live t ≠ .unknown) &&",
               "  search (ls.all (fun l => decide (l.live t ≠ .unknown) &&",
               ("Calculus.Instance.out_is_count", "Calculus.Instance.out_no_needs_whole")),
    # in: counts live links only
    CoreMutant("in-any-link", "Where.lean",
               "    (ls.any (fun l => decide (l.live t = .yes)))",
               "    (!ls.isEmpty)",
               ("Calculus.Instance.in_iff_live_end",)),
    # in: "none" needs the whole
    CoreMutant("in-none-partial", "Where.lean",
               "  search (kb.whole && ls.all (fun l => decide (l.live t ≠ .unknown)) &&",
               "  search (ls.all (fun l => decide (l.live t ≠ .unknown)) &&",
               ("Calculus.Instance.in_no_needs_whole",)),
    # out: reads the from as written (#343)
    CoreMutant("out-raw-from", "Where.lean",
               "    kb.fromIs l.src a.id = .yes ∧ l.rel = rel ∧ aims to l.target = true)\n  let maybe",
               "    l.src = a.id ∧ l.rel = rel ∧ aims to l.target = true)\n  let maybe",
               ("Calculus.Instance.out_is_count", "Calculus.Instance.out_alias_witness",
                "Calculus.Instance.out_ambiguous_no_witness")),
    # out: a link whose from may be the record is ignored
    CoreMutant("out-ambiguous-ignored", "Where.lean",
               " && maybe.all (fun l => decide (l.live t = .no)))\n    (ls.any (fun l => decide (l.live t = .yes) && l.target.isSome))",
               ")\n    (ls.any (fun l => decide (l.live t = .yes) && l.target.isSome))",
               ("Calculus.Instance.out_is_count", "Calculus.Instance.out_ambiguous_never_no",
                "Calculus.Instance.out_no_needs_whole")),
    # in: a link whose from may be the source asked for is ignored
    CoreMutant("in-ambiguous-ignored", "Where.lean",
               "  search (kb.whole && ls.all (fun l => decide (l.live t ≠ .unknown)) &&\n      maybe.all (fun l => decide (l.live t = .no)))",
               "  search (kb.whole && ls.all (fun l => decide (l.live t ≠ .unknown)) &&\n      true)",
               ("Calculus.Instance.in_ambiguous_never_no",)),
    # has: reads a key as `required` does (D3)
    CoreMutant("has-any-value", "Where.lean",
               "  | some _ => a.presence (typedOf v a) (chainWholeOf v a) key",
               "  | some _ => search true (decide (a.held key ≠ .absent))",
               ("Calculus.Instance.has_iff_present", "Calculus.Instance.has_no_iff_required_misfit")),
    # fit: includes the counted places (D2)
    CoreMutant("fit-without-count", "Where.lean",
               "    statePlace a.state (assetTable v a) ++ countPlaces v kb a)) w",
               "    statePlace a.state (assetTable v a))) w",
               ("Calculus.Instance.fit_atom_eq_fit",)),
    # fit: an untyped record is refused no word
    CoreMutant("fit-untyped-refused", "Where.lean",
               "  if f = w then .yes else if f = .untyped then .unknown else .no",
               "  if f = w then .yes else .no",
               ("Calculus.Instance.fit_is_iff",)),
    # a record against a vocabulary (#301): an end's chain is climbed to its root
    CoreMutant("end-fuel-zero", "Instance.lean",
               "  if k ∈ v.kindNames then isA v.up v.kinds.length (fun x => decide (x ∈ ws)) k\n",
               "  if k ∈ v.kindNames then isA v.up 0 (fun x => decide (x ∈ ws)) k\n",
               ("Calculus.Instance.wf_decides",)),
    # a link's end (#343): an ID decides alone, before another name
    CoreMutant("endof-name-first", "Instance.lean",
               "  «scoped» (kb.byId text) (kb.byName text)",
               "  «scoped» (kb.byName text) (kb.byId text)",
               ("Calculus.Instance.endOf_id", "Calculus.Instance.endOf_no_id")),
    # an ambiguous from is a doubt for each asset it may name, never a miss
    CoreMutant("fromis-ambiguous-miss", "Instance.lean",
               "    if (kb.byId src ++ kb.byName src).any (fun c => c.referent = some id) then .unknown else .no",
               "    .no",
               ("Calculus.Instance.fromIs_ambiguous",)),
    # the count reads the from as written: the #343 seam
    CoreMutant("count-raw-from", "Instance.lean",
               "  let ls := kb.links.filter (fun l => kb.fromIs l.src a.id = .yes ∧ l.rel = r.name)",
               "  let ls := kb.links.filter (fun l => l.src = a.id ∧ l.rel = r.name)",
               ("Calculus.Instance.ends_alias_counted", "Calculus.Instance.wf_decides")),
    # an end's place reads the asset the count reads (#379, law R)
    CoreMutant('end-kind-as-written', 'Instance.lean',
               "  match kb.endOf text with\n  | .one x => kb.endKind x\n  | _ => none",
               "  match kb.endOf text with\n  | .one _ => kb.endKind text\n  | _ => none",
               ('Calculus.Instance.end_kind_is_count_end',)),
    # an undeclared end kind is refused only when every kind file read (#384, law U)
    CoreMutant('listed-end-ignores-whole', 'Instance.lean',
               "  else search v.kindsWhole (decide (k ∈ ws))",
               "  else search true (decide (k ∈ ws))",
               ('Calculus.Instance.listed_end_no_needs_whole', 'Calculus.Instance.wf_decides',)),
    # hiding declarations never flips a judgment (#1660)
    CoreMutant('hiding-check-parent-ignores-whole', 'Ontology.lean',
               "  | .parentUndeclared k p =>\n    v.kindsWhole && v.kinds.any (fun d => d.name = k ∧ d.parent = some p) &&\n      decide (p ∉ v.kindNames)",
               "  | .parentUndeclared k p =>\n    v.kinds.any (fun d => d.name = k ∧ d.parent = some p) &&\n      decide (p ∉ v.kindNames)",
               ('Calculus.Ontology.check_complete',)),
    CoreMutant('hiding-presence-bool-no-when-cut', 'Instance.lean',
               "  if typed || whole || read = h.present true then search true read else .unknown",
               "  search true read",
               ('Calculus.Instance.presence_untyped_bool_cut',)),
    CoreMutant('hiding-presence-whole-unknown', 'Instance.lean',
               "  if typed || whole || read = h.present true then search true read else .unknown",
               "  if typed || read = h.present true then search true read else .unknown",
               ('Calculus.Instance.presence_whole',)),
    CoreMutant('hiding-count-ignores-relations-whole', 'Instance.lean',
               "  (if v.relationsWhole then [] else [placed .yes .unknown]) ++",
               "  ([] : List Fit) ++",
               ('Calculus.Instance.wf_decides',)),
    CoreMutant('hiding-count-unknown-takes-free', 'Instance.lean',
               "  | .unknown => .untyped",
               "  | .unknown => .free",
               ('Calculus.Instance.countFit_unknown_is_untyped',
                'Calculus.Instance.countFit_hiding',)),
    CoreMutant('hiding-count-no-is-untyped', 'Instance.lean',
               "  | .no => .free",
               "  | .no => .untyped",
               ('Calculus.Instance.countFit_no_is_free',)),
    CoreMutant('hiding-asset-table-cut-builtin', 'Instance.lean',
               "      | none => if (climb v.up v.kinds.length w).2 then .builtin else .unread",
               "      | none => .builtin",
               ('Calculus.Instance.assetTable_hiding',)),
    CoreMutant('hiding-link-table-unread-builtin', 'Instance.lean',
               "  | none => if v.relationsWhole then .builtin else .unread",
               "  | none => .builtin",
               ('Calculus.Instance.linkTable_hiding',)),
    CoreMutant('hiding-table-missing-builtin', 'Instance.lean',
               "    | none => .unread",
               "    | none => .builtin",
               ('Calculus.Instance.table_hiding',)),
    CoreMutant('hiding-kind-place-ignores-whole', 'Instance.lean',
               "def kindPlace (v : Vocabulary) (a : Asset) : Fit :=\n  placed (search v.kindsWhole (!v.kinds.isEmpty))",
               "def kindPlace (v : Vocabulary) (a : Asset) : Fit :=\n  placed (search true (!v.kinds.isEmpty))",
               ('Calculus.Instance.assetPlaces_fits_iff',
                'Calculus.Instance.assetPlaces_misfit_leaves_unknown',
                'Calculus.Instance.assetPlaces_no_new_fits_or_free',
                'Calculus.Instance.kindPlace_hiding',)),
    CoreMutant('hiding-type-place-ignores-whole', 'Instance.lean',
               "def typePlace (v : Vocabulary) (kb : KB) (l : Link) : Fit :=\n  placed (search v.relationsWhole (!v.relations.isEmpty))",
               "def typePlace (v : Vocabulary) (kb : KB) (l : Link) : Fit :=\n  placed (search true (!v.relations.isEmpty))",
               ('Calculus.Instance.typePlace_hiding',)),
    # unread record files never flip what an end names (#1789)
    CoreMutant('endTold-ignores-claimed', 'Instance.lean',
               "  if claimed text then .ambiguous\n  else if kb.assets.any (fun a => a.id = text) then .one text",
               "  if false then .ambiguous\n  else if kb.assets.any (fun a => a.id = text) then .one text",
               ('Calculus.Instance.endKindTold_never_flips',
                'Calculus.Instance.endTold_claimed_ambiguous',
                'Calculus.Instance.records_never_flip',)),
    CoreMutant('endTold-ignores-id', 'Instance.lean',
               "  else if kb.assets.any (fun a => a.id = text) then .one text\n  else if kb.whole then kb.endOf text",
               "  else if kb.whole then kb.endOf text",
               ('Calculus.Instance.endKindTold_never_flips',
                'Calculus.Instance.endTold_id_decides',
                'Calculus.Instance.endTold_whole_eq_endOf',
                'Calculus.Instance.records_never_flip',)),
    CoreMutant('endTold-ignores-whole', 'Instance.lean',
               "  else if kb.whole then kb.endOf text\n  else .ambiguous",
               "  else kb.endOf text",
               ('Calculus.Instance.endKindTold_never_flips',
                'Calculus.Instance.endTold_partial_ambiguous',
                'Calculus.Instance.records_never_flip',)),
    CoreMutant('endTold-whole-returns-ambiguous', 'Instance.lean',
               "  else if kb.whole then kb.endOf text\n  else .ambiguous",
               "  else .ambiguous",
               ('Calculus.Instance.endTold_whole_eq_endOf',)),
    CoreMutant('fromTold-ambiguous-is-no', 'Instance.lean',
               "def KB.fromTold (kb : KB) (claimed : String → Bool) (src id : String) : Tri :=\n  match kb.endTold claimed src with\n  | .one x => if x = id then .yes else .no\n  | .ambiguous => .unknown",
               "def KB.fromTold (kb : KB) (claimed : String → Bool) (src id : String) : Tri :=\n  match kb.endTold claimed src with\n  | .one x => if x = id then .yes else .no\n  | .ambiguous => .no",
               ('Calculus.Instance.fromTold_never_flips',)),
    CoreMutant('endKindTold-ambiguous-reads', 'Instance.lean',
               "def KB.endKindTold (kb : KB) (claimed : String → Bool) (text : String) : Option Name :=\n  match kb.endTold claimed text with\n  | .one x => kb.endKind x\n  | _ => none",
               "def KB.endKindTold (kb : KB) (claimed : String → Bool) (text : String) : Option Name :=\n  match kb.endTold claimed text with\n  | .one x => kb.endKind x\n  | _ => kb.endKind text",
               ('Calculus.Instance.endKindTold_never_flips',)),
    # causal-head union fold (#1818, promoted from docs/rfcs/2026-12-26-many-writers-one-kb/mutants.py)
    CoreMutant('union-any-grant-grants', 'Union.lean',
               "(∃ r, Head has r) ∧ ∀ r, Head has r → r.rank = 0",
               "(∃ r, Head has r) ∧ ∃ r, Head has r ∧ r.rank = 0",
               ('Calculus.Union.nothing_hidden',)),
    CoreMutant('union-every-record-decides', 'Union.lean',
               "def Head (has : Rec → Prop) (r : Rec) : Prop := has r ∧ ∀ q, has q → ¬ q.saw r.id",
               "def Head (has : Rec → Prop) (r : Rec) : Prop := has r ∧ ∀ q, has q → True",
               ('Calculus.Union.later_decides',)),
    CoreMutant('union-unknown-grants', 'Union.lean',
               "  | Out.unknown => 1",
               "  | Out.unknown => 0",
               ('Calculus.Union.only_pass_grants',)),
    CoreMutant('union-withdrawal-grants', 'Union.lean',
               "  | Said.withdraws => 1",
               "  | Said.withdraws => 0",
               ('Calculus.Union.withdrawal_stands',)),
    CoreMutant('union-count-the-files', 'Union.lean',
               "  (steps.filter (fun s => recs.any (fun d => d.step == s))).length",
               "  recs.length + 0 * steps.length",
               ('Calculus.Union.second_done_counts_nothing',)),
    CoreMutant('union-close-ignores-records', 'Union.lean',
               "    ∀ c, CHead has c → ∀ i, record i → c.saw i",
               "    ∀ c, CHead has c → ∀ i, record i → True",
               ('Calculus.Union.unseen_record_not_closed',)),
    CoreMutant('union-some-close-covers', 'Union.lean',
               "    ∀ c, CHead has c → ∀ i, record i → c.saw i",
               "    ∀ i, record i → ∃ c, CHead has c ∧ c.saw i",
               ('Calculus.Union.unseen_record_not_closed',)),
    CoreMutant('union-unseen-frees-the-key', 'Union.lean',
               "def freesKey (r : Reads) : Bool := r == Reads.closed",
               "def freesKey (r : Reads) : Bool := r != Reads.isOpen",
               ('Calculus.Union.unseen_keeps_key',)),
    CoreMutant('union-lower-number-is-sight', 'Union.lean',
               "def OldSaw (all : List Old) (r q : Old) : Prop := q.seq + 1 = r.seq ∧ Alone all q",
               "def OldSaw (all : List Old) (r q : Old) : Prop := q.seq < r.seq ∧ Alone all r",
               ('Calculus.Union.old_saw_is_true',
                'Calculus.Union.old_series_last_decides',
                'Calculus.Union.old_twice_both_decide')),
    CoreMutant('union-series-cut-to-present-bytes', 'Union.lean',
               "def Series (all : List Old) (about : Old → Bool) : List Old := all",
               "def Series (all : List Old) (about : Old → Bool) : List Old := all.filter about",
               ('Calculus.Union.old_saw_is_true',)),
    # plan parts (#1812)
    CoreMutant('plan-part-all-whole', 'PlanPart.lean',
               "  if covered.all id then .whole else .part",
               "  .whole",
               ('Calculus.PlanPart.missing_makes_part',)),
    CoreMutant('plan-part-all-part', 'PlanPart.lean',
               "  if covered.all id then .whole else .part",
               "  .part",
               ('Calculus.PlanPart.all_present_is_whole',)),
    CoreMutant('plan-part-admits-work', 'PlanPart.lean',
               "  | .part => false",
               "  | .part => true",
               ('Calculus.PlanPart.part_refuses_work',)),
    CoreMutant('plan-part-whole-refuses-work', 'PlanPart.lean',
               "  | .whole => true",
               "  | .whole => false",
               ('Calculus.PlanPart.whole_admits_work',)),
    CoreMutant('plan-part-returns-complete', 'PlanPart.lean',
               "  | .part => if runClosed then .closedIncomplete else .incomplete",
               "  | .part => .complete",
               ('Calculus.PlanPart.part_never_complete',)),
    CoreMutant('plan-part-whole-drops-base', 'PlanPart.lean',
               "  | .whole => base",
               "  | .whole => .incomplete",
               ('Calculus.PlanPart.whole_keeps_summary',)),
    # a query target of two assets is a doubt, never a silent miss (#380, law R)
    CoreMutant('target-ambiguous-none', 'Where.lean',
               "      then .no else .unknown",
               "      then .no else .no",
               ('Calculus.Instance.target_ambiguous_never_no',)),
    # a query target of two assets is never a match
    CoreMutant('target-ambiguous-match', 'Where.lean',
               "      then .no else .unknown",
               "      then .no else .yes",
               ('Calculus.Instance.target_ambiguous_never_yes',)),
    # a query target that names one asset is that asset
    CoreMutant('target-one-as-written', 'Where.lean',
               "    | .one x => f (some x)\n    | .none => f (some t)",
               "    | .one _ => f (some t)\n    | .none => f (some t)",
               ('Calculus.Instance.target_one',)),
    # the count ignores a link whose from may be the subject
    CoreMutant("count-ambiguous-ignored", "Instance.lean",
               "&& yes.all (fun l => l.target.isSome) &&\n      maybe.all (fun l => l.live t = .no))",
               "&& yes.all (fun l => l.target.isSome))",
               ("Calculus.Instance.ends_ambiguous_not_whole", "Calculus.Instance.wf_decides")),
    # another name is read whole: every asset it names is a candidate
    CoreMutant("byname-first-only", "Instance.lean",
               "  (kb.names.filter (fun n => n.1 = text)).map (fun n => ⟨0, some n.2⟩)",
               "  ((kb.names.filter (fun n => n.1 = text)).take 1).map (fun n => ⟨0, some n.2⟩)",
               ("Calculus.Instance.endOf_name", "Calculus.Instance.endOf_two_names",
                "Calculus.Instance.fromIs_ambiguous")),
    # law I (#116): a member that did not read leaves the inputs unknown, never whole
    CoreMutant("inputs-read-ignores-members", "Inputs.lean",
               "  Tri.all ((listed ++ members).map readTri)",
               "  Tri.all (listed.map readTri)",
               ("Calculus.inputs_read_iff", "Calculus.unread_input_unknown")),
    # law I: not reading is never a claim of change
    CoreMutant("inputs-unread-is-no", "Inputs.lean",
               "  | false => .unknown\n",
               "  | false => .no\n",
               ("Calculus.unread_input_unknown",)),
    # law I: another membership while the command ran is not held
    CoreMutant("inputs-held-ignores-membership", "Inputs.lean",
               "    if paths = pathsAfter ∧ digests = digestsAfter then .yes else .no",
               "    if digests = digestsAfter then .yes else .no",
               ("Calculus.inputs_held_iff", "Calculus.membership_drift_not_held")),
    # law I: other bytes while the command ran are not held
    CoreMutant("inputs-held-ignores-bytes", "Inputs.lean",
               "    if paths = pathsAfter ∧ digests = digestsAfter then .yes else .no",
               "    if paths = pathsAfter then .yes else .no",
               ("Calculus.inputs_held_iff", "Calculus.config_drift_not_held")),
    # law I: inputs that no longer read are unknown, not a claim of change
    CoreMutant("inputs-held-unread-no", "Inputs.lean",
               "  else .unknown\n\n/-- The inputs held exactly",
               "  else .no\n\n/-- The inputs held exactly",
               ("Calculus.unread_after_unknown",)),
    # law I: inputs that did not hold withhold the run's word
    CoreMutant("inputs-settle-ignores-held", "Inputs.lean",
               "  settle Tri.words (!moved && answered && held) true w",
               "  settle Tri.words (!moved && answered) true w",
               ("Calculus.inputs_unheld_never_passes",)),
    # law I: inputs that held change nothing
    CoreMutant("inputs-settle-held-withholds", "Inputs.lean",
               "  settle Tri.words (!moved && answered && held) true w",
               "  settle Tri.words (!moved && answered && !held) true w",
               ("Calculus.inputs_unheld_never_passes", "Calculus.inputs_held_refines")),
    # law I: a result is about the present only under the present inventory
    CoreMutant("about-inputs-ignores-inventory", "Inputs.lean",
               "  sameText && read.admits && decide (recorded = present)",
               "  sameText && read.admits",
               ("Calculus.about_inputs_iff", "Calculus.inputs_moved_never_current")),
    # law I: unread inputs leave no result about the present
    CoreMutant("about-inputs-ignores-read", "Inputs.lean",
               "  sameText && read.admits && decide (recorded = present)",
               "  sameText && decide (recorded = present)",
               ("Calculus.about_inputs_iff", "Calculus.unread_inputs_never_current")),
    # law I: a gate with no inputs is judged as before
    CoreMutant("about-inputs-absence-invalid", "Inputs.lean",
               "  sameText && read.admits && decide (recorded = present)",
               "  sameText && read.admits && decide (recorded = present) && !present.isEmpty",
               ("Calculus.about_inputs_iff", "Calculus.no_inputs_about")),
    # #392 a call's account: a passed call names no member
    CoreMutant("call-witness-on-pass", "Call.lean",
               "  Call.decide over ps != .pass && p.gives over == Call.decide over ps",
               "  p.gives over == Call.decide over ps",
               ("Calculus.passed_no_witness", "Calculus.passing_never_witness")),
    # a call's account: a refused call has a member whose decision it is
    CoreMutant("call-decide-over", "Call.lean",
               "  (ps.map (Part.gives over)).foldr Decision.join .pass",
               "  (ps.map (Part.gives over)).foldr Decision.join over",
               ("Calculus.refused_has_witness",)),
    # a call's account: carried members are those that pass alone
    CoreMutant("call-carried-refused", "Call.lean",
               "ps.filter (fun p => p.gives over == .pass)",
               "ps.filter (fun p => p.gives over != .pass)",
               ("Calculus.carried_disjoint",)),
    # #394 defaults in view: a soaking place is judged, never left open
    CoreMutant("stand-soaking-open", "Defaults.lean",
               "  | .soaking => .judged",
               "  | .soaking => .remainder",
               ("Calculus.none_open_iff",)),
    # defaults in view: "none left open" needs every policy file read
    CoreMutant("left-open-ignores-read", "Defaults.lean",
               "  search read (ss.contains .open)",
               "  search true (ss.contains .open)",
               ("Calculus.none_open_needs_read",)),
    # defaults in view: an open place is the witness
    CoreMutant("left-open-misses-open", "Defaults.lean",
               "  search read (ss.contains .open)",
               "  search read (ss.contains .closed)",
               ("Calculus.open_place_is_witness", "Calculus.none_open_read_iff")),
    # a call's account with law U: a member nobody judged is the call's remainder
    CoreMutant("call-left-judged", "Call.lean",
               "    | .left => .remainder",
               "    | .left => .judged",
               ("Calculus.call_whole_iff",)),
    # law U at an event (#371): a read with no account is not told
    CoreMutant("covered-untold-yes", "Extent.lean",
               "  | none => .unknown\n  | some ms => if whole ms then .yes else .no",
               "  | none => .yes\n  | some ms => if whole ms then .yes else .no",
               ("Calculus.covered_yes_iff", "Calculus.unaccounted_never_covered")),
    # law U at an event: an account with a line left over is not whole
    CoreMutant("covered-ignores-remainder", "Extent.lean",
               "  | none => .unknown\n  | some ms => if whole ms then .yes else .no",
               "  | none => .unknown\n  | some _ => .yes",
               ("Calculus.covered_yes_iff", "Calculus.part_never_covered")),
    # law S: asking for the whole needs the account
    CoreMutant("witnessed-whole-ignored", "Extent.lean",
               "  if asksWhole then Tri.and same (covered c) else same",
               "  if asksWhole then same else same",
               ("Calculus.whole_read_needs_account",)),
    # law S: the plain word says nothing of the extent
    CoreMutant("witnessed-plain-asks-whole", "Extent.lean",
               "  if asksWhole then Tri.and same (covered c) else same",
               "  if asksWhole then Tri.and same (covered c) else Tri.and same (covered c)",
               ("Calculus.asking_whole_only_withholds", "Calculus.plain_read_any_extent", "Calculus.unread_never_witnessed")),
    # law S: bytes that could not be read are never witnessed
    CoreMutant("witnessed-unread-plain", "Extent.lean",
               "  if asksWhole then Tri.and same (covered c) else same",
               "  if asksWhole then Tri.and same (covered c) else if same = .unknown then .yes else same",
               ("Calculus.asking_whole_only_withholds", "Calculus.plain_read_any_extent", "Calculus.unread_never_witnessed")),
    # reads in order: a read past the line after the reach adds nothing
    CoreMutant("reach-skips-gap", "Extent.lean",
               "  if 1 ≤ s.first ∧ s.first ≤ r + 1 then max r (s.first + s.returned - 1) else r",
               "  if 1 ≤ s.first then max r (s.first + s.returned - 1) else r",
               ("Calculus.chained_one", "Calculus.gap_adds_nothing", "Calculus.reach_returned_from", "Calculus.reach_step_mono")),
    # reads in order: a read extends the reach to its last line, not past it
    CoreMutant("reach-one-past", "Extent.lean",
               "  if 1 ≤ s.first ∧ s.first ≤ r + 1 then max r (s.first + s.returned - 1) else r",
               "  if 1 ≤ s.first ∧ s.first ≤ r + 1 then max r (s.first + s.returned) else r",
               ("Calculus.reach_returned_from", "Calculus.chained_one")),
    # reads in order: a read never shortens the reach
    CoreMutant("reach-step-replaces", "Extent.lean",
               "  if 1 ≤ s.first ∧ s.first ≤ r + 1 then max r (s.first + s.returned - 1) else r",
               "  if 1 ≤ s.first ∧ s.first ≤ r + 1 then s.first + s.returned - 1 else r",
               ("Calculus.reach_step_ge",)),
    # reads in order: the account leaves the unreached lines over
    CoreMutant("chained-ignores-reach", "Extent.lean",
               "  Member.counts (min (reach ss) total) 0 (total - reach ss)",
               "  Member.counts total 0 0",
               ("Calculus.chained_whole_iff",)),
    # a cut line (#387): the last command of a cut line is no witness
    CoreMutant("told-keeps-cut-last", "Extent.lean",
               "  if cut then cs.dropLast else cs",
               "  if cut then cs else cs",
               ("Calculus.cut_last_never_witnesses", "Calculus.cut_only_withholds", "Calculus.cut_witness_is_whole")),
    # a cut line: a line that was not cut is read as before
    CoreMutant("told-drops-uncut-last", "Extent.lean",
               "  if cut then cs.dropLast else cs",
               "  if cut then cs.dropLast else cs.dropLast",
               ("Calculus.cut_only_withholds", "Calculus.uncut_line_unchanged")),
    # a cut line: cutting only withholds
    CoreMutant("told-cut-adds", "Extent.lean",
               "  if cut then cs.dropLast else cs",
               "  if cut then cs ++ cs else cs",
               ("Calculus.cut_only_withholds", "Calculus.cut_last_never_witnesses",
                "Calculus.cut_witness_is_whole")),
    # law U over a listing (#375): an unnamed member is owed
    CoreMutant("owed-all-judged", "Listing.lean",
               "  listed.map fun m => if m ∈ covered then .judged else .remainder",
               "  listed.map fun _ => .judged",
               ("Calculus.unnamed_is_owed", "Calculus.owed_whole_iff")),
    # law U over a listing: every listed member is accounted for
    CoreMutant("owed-drops-first", "Listing.lean",
               "  listed.map fun m => if m ∈ covered then .judged else .remainder",
               "  (listed.drop 1).map fun m => if m ∈ covered then .judged else .remainder",
               ("Calculus.owed_length", "Calculus.owed_whole_iff", "Calculus.strangers_cover_nothing", "Calculus.unnamed_is_owed")),
    # law U over a listing: what was not listed covers nothing
    CoreMutant("owed-strangers-cover", "Listing.lean",
               "  listed.map fun m => if m ∈ covered then .judged else .remainder",
               "  listed.map fun m => if m ∈ covered ∨ listed.length < covered.length then .judged else .remainder",
               ("Calculus.strangers_cover_nothing", "Calculus.unnamed_is_owed", "Calculus.owed_whole_iff")),
    # law U over a listing: an enumerating rule puts every member in a unit
    CoreMutant("enumerates-not-complete", "Listing.lean",
               "  complete : ∀ i, i < n → ∃ u ∈ units, i ∈ u\n",
               "",
               ("Calculus.enumerated_cover_is_whole",)),
    # a rule's scope (#397, law U at a command's words): "none of these" needs every word read
    CoreMutant("has-unread-is-no", "RuleScope.lean",
               "  search (allRead words) (listedIn names listed words)",
               "  search true (listedIn names listed words)",
               ("Calculus.unread_word_never_no", "Calculus.has_word_no_iff")),
    # a rule's scope: a listed word that is there is the witness
    CoreMutant("has-word-misses-witness", "RuleScope.lean",
               "  words.any fun w => w.any fun x => listed.any fun l => names l x",
               "  words.any fun w => w.any fun _ => false",
               ("Calculus.has_word_yes_iff",)),
    # a rule's scope (law S): a doubt on command_lacks keeps the rule
    CoreMutant("lacks-doubt-drops-rule", "RuleScope.lean",
               "def Site.appliesWords (has lacks : Tri) : Bool := Site.applies has lacks",
               "def Site.appliesWords (has lacks : Tri) : Bool :=\n  Site.applies has (if lacks == .no then .no else .yes)",
               ("Calculus.word_doubt_keeps_rule", "Calculus.words_skip_needs_told")),
    # a rule's scope: an absent command_has takes every command
    CoreMutant("words-absent-has-excludes", "RuleScope.lean",
               "  if has.isEmpty then .yes else valuedWord names doubts has ws",
               "  if has.isEmpty then .no else valuedWord names doubts has ws",
               ("Calculus.absent_keys_take_every_command", "Calculus.unread_never_excludes_has")),
    # law P at the receiver (#376): an input taken on a caller's word is left over
    CoreMutant("received-given-judged", "Received.lean",
               "  | .given => (.remainder, .unknown)",
               "  | .given => (.judged, .yes)",
               ("Calculus.given_only_remainder", "Calculus.given_input_never_received",
                "Calculus.received_yes_iff", "Calculus.check_alone_never_received")),
    # the receiver: doubt alone is not a refusal
    CoreMutant("received-given-refused", "Received.lean",
               "  | .given => (.remainder, .unknown)",
               "  | .given => (.judged, .no)",
               ("Calculus.given_only_remainder", "Calculus.given_input_never_received")),
    # the receiver: an input the candidate controls is a witness against the verdict
    CoreMutant("received-candidate-untold", "Received.lean",
               "  | .candidate => (.judged, .no)",
               "  | .candidate => (.remainder, .unknown)",
               ("Calculus.given_only_remainder", "Calculus.candidate_input_never_received",
                "Calculus.forge_as_written_refused")),
    # the receiver: origins only withhold; the gates' verdict is a conjunct
    CoreMutant("received-ignores-verdict", "Received.lean",
               "  Tri.and (universal false (o.all.map Origin.account)) verdict",
               "  Tri.and (universal false (o.all.map Origin.account)) .yes",
               ("Calculus.received_yes_iff", "Calculus.received_only_withholds",
                "Calculus.refusal_stands", "Calculus.own_inputs_keep_verdict")),
    # the receiver: the procedure is one of the four inputs
    CoreMutant("received-skips-procedure", "Received.lean",
               "  [o.required, o.definitions, o.procedure, o.evidence]\n",
               "  [o.required, o.definitions, o.evidence]\n",
               ("Calculus.received_yes_iff", "Calculus.candidate_input_never_received",
                "Calculus.given_input_never_received", "Calculus.forge_as_written_refused")),
    # plan.fresh (#377): an empty read plan is fresh; a plan not read is not empty.
    CoreMutant("fresh-empty-refused", "PlanFresh.lean",
               "  universal true (doneSteps read stale unread)",
               "  universal false (doneSteps read stale unread)",
               ("Calculus.empty_plan_fresh",)),
    CoreMutant("unread-plan-empty", "PlanFresh.lean",
               "  else [(Member.remainder, Tri.unknown)]",
               "  else []",
               ("Calculus.unread_plan_unknown",)),
    CoreMutant("unread-steps-omitted", "PlanFresh.lean",
               "List.replicate unread (Member.remainder, Tri.unknown)",
               "[]",
               ("Calculus.unread_only_unknown",)),
    CoreMutant("remainder-hides-witness", "PlanFresh.lean",
               "List.replicate stale (Member.judged, Tri.no)",
               "List.replicate (if unread = 0 then stale else 0) (Member.judged, Tri.no)",
               ("Calculus.stale_step_witness",)),
    # #111: adjacent recorded loop exits
    CoreMutant("exit-missing-same", "Exits.lean",
               "if a = [] then .unknown",
               "if a = [] then .same",
               ("Calculus.exit_delta_exact",)),
    CoreMutant("exit-ignore-checker", "Exits.lean",
               "if binding ≠ .same then .unknown",
               "if binding = .unknown then .unknown",
               ("Calculus.exit_outcome_exact",)),
    CoreMutant("exit-bridge-gap", "Exits.lean",
               "if 2 ≤ p.round ∧ c.round = p.round + 1 ∧",
               "if 2 ≤ p.round ∧ c.round > p.round ∧",
               ("Calculus.exit_pair_exact",)),
    CoreMutant("exit-subject-is-receipt", "Exits.lean",
               "some ⟨decide (p.receipt = c.receipt), exitDelta p.subject c.subject,",
               "some ⟨decide (p.receipt = c.receipt), exitDelta p.receipt c.receipt,",
               ("Calculus.exit_fields_exact",)),
    # #110: a route has one checked parent and no arbitrary winner
    CoreMutant("route-stale-parent", "Reroute.lean",
               "parent = some expected", "parent ≠ none",
               ("Calculus.replan_requires_current_parent",)),
    CoreMutant("route-no-permutation", "Reroute.lean",
               "b.permutation && b.changed", "b.changed",
               ("Calculus.replan_requires_current_parent",)),
    CoreMutant("route-pick-first", "Reroute.lean",
               "children = 1 then", "children ≥ 1 then",
               ("Calculus.route_next_exact",)),
    CoreMutant("route-orphan-finished", "Reroute.lean",
               "children = 0 ∧ current", "children = 0",
               ("Calculus.route_next_exact",)),
    CoreMutant("route-rewind", "Reroute.lean",
               "prior ≤ start ∧ start ≤ finish", "start ≤ finish",
               ("Calculus.route_segment_exact",)),
    CoreMutant("route-double-spend", "Reroute.lean",
               "finish) && fresh", "finish) && true",
               ("Calculus.route_segment_exact",)),
    CoreMutant("route-forget-child", "Reroute.lean",
               "root || returning", "root || false",
               ("Calculus.route_inherit_exact",)),
    CoreMutant("route-bury-pin", "Reroute.lean",
               "reachable && !closing", "reachable && true",
               ("Calculus.route_pending_exact",)),
    # #429, #111: complete history before a full comparison
    CoreMutant("slot-ignore-gap", "ExitHistory.lean",
               "ordinal ≠ position", "ordinal < position",
               ("Calculus.exit_slot_exact",)),
    CoreMutant("slot-count-non-body", "ExitHistory.lean",
               "body && rank == wanted", "body && ordinal == wanted",
               ("Calculus.exit_slot_exact",)),
    CoreMutant("history-conflict-admitted", "ExitHistory.lean",
               "h.conflictingCloses == 0", "h.conflictingCloses ≤ 1",
               ("Calculus.exit_history_exact",)),
    CoreMutant("history-reject-spent", "ExitHistory.lean",
               "h.bodies ≤ h.maximum && h.again", "h.bodies < h.maximum && h.again",
               ("Calculus.exit_history_exact",)),
    CoreMutant("exit-ignore-input-gap", "ExitHistory.lean",
               "c.inputs == .unknown", "c.inputs == .same",
               ("Calculus.exit_partial_exact",)),
    # #429: prospective mechanical exit capture
    CoreMutant("exit-declaration-first", "ExitCapture.lean",
               "| [c] => if c.named",
               "| c :: _ => if c.named",
               ("Calculus.exit_repository_exact",)),
    CoreMutant("exit-declaration-remote-alone", "ExitCapture.lean",
               "if c.named && (c.primary || c.mirror)",
               "if c.primary || c.mirror",
               ("Calculus.exit_repository_exact",)),
    CoreMutant("exit-declaration-ignore-class", "ExitCapture.lean",
               "if d.mechanical && d.repository &&",
               "if d.repository &&",
               ("Calculus.exit_repository_exact",)),
    CoreMutant("exit-witness-ignore-key", "ExitCapture.lean",
               "if f.key = some k ∧ f.scope = d.scope",
               "if f.scope = d.scope",
               ("Calculus.exit_capture_exact",)),
    CoreMutant("exit-witness-ignore-content", "ExitCapture.lean",
               "f.sameDefinition ∧ f.sameContent ∧ checked = some f.outcome then",
               "f.sameDefinition ∧ checked = some f.outcome then",
               ("Calculus.exit_capture_exact",)),
    CoreMutant("exit-witness-any-result", "ExitCapture.lean",
               "checked = some f.outcome then",
               "checked.isSome then",
               ("Calculus.exit_capture_exact",)),
    CoreMutant("exit-witness-wrong-pin", "ExitCapture.lean",
               "some ⟨k, f.path, f.pin⟩",
               "some ⟨k, f.path, f.path⟩",
               ("Calculus.exit_capture_exact",)),
    # #429: an ordered one-to-one join, not receipt order or a positional zip
    CoreMutant("exit-pairs-extra-row", "ExitInputs.lean",
               "if ids.length = rows.length ∧", "if ids.length ≤ rows.length ∧",
               ("Calculus.exit_inputs_exact",)),
    CoreMutant("exit-pairs-repeat", "ExitInputs.lean",
               "rows.length ∧ ids.Nodup ∧", "rows.length ∧ True ∧",
               ("Calculus.exit_inputs_exact",)),
    CoreMutant("exit-pairs-missing-blob", "ExitInputs.lean",
               "(rows.lookup k).getD bad ≠ bad then", "True then",
               ("Calculus.exit_inputs_exact",)),
    CoreMutant("exit-pairs-receipt-order", "ExitInputs.lean",
               "then some (exitPairs bad ids rows)", "then some rows",
               ("Calculus.exit_inputs_exact",)),
    CoreMutant("exit-pairs-positional-blob", "ExitInputs.lean",
               "then some (exitPairs bad ids rows)", "then some (ids.zip (rows.map Prod.snd))",
               ("Calculus.exit_inputs_exact",)),
    CoreMutant("exit-pairs-absent-empty", "ExitInputs.lean",
               "(exitPairs bad ids rows) else none)", "(exitPairs bad ids rows) else some [])",
               ("Calculus.exit_inputs_exact", "Calculus.exit_inputs_unknown")),
    # #429: binding one recorded exit
    CoreMutant("exit-bind-duplicates", "ExitBinding.lean",
               "if e.events = 1 ∧ e.items = 1 ∧ r.candidates = 1",
               "if e.events = 1 ∧ e.items = 1 ∧ r.candidates > 0",
               ("Calculus.exit_binding_exact",)),
    CoreMutant("exit-bind-unpinned", "ExitBinding.lean",
               "exitPinned w e r ∧ exitConsistent e.pin peer then",
               "exitConsistent e.pin peer then",
               ("Calculus.exit_binding_exact",)),
    CoreMutant("exit-bind-conflict", "ExitBinding.lean",
               "decide (pin.reference = other.reference → pin.digest = other.digest)",
               "decide (pin.reference ≠ other.reference → pin.digest = other.digest)",
               ("Calculus.conflicting_exit_pin",)),
    CoreMutant("exit-bind-checker-as-inputs", "ExitBinding.lean",
               "e.pin.reference, r.subject, inputs,",
               "e.pin.reference, r.subject, r.definition,",
               ("Calculus.bound_exit_fields",)),
    # #422: passive evidence, law U over a possibly cut scan
    CoreMutant("citation-cut-judged", "Drift.lean",
               "if cut then [(.remainder, .unknown)] else []",
               "if cut then [(.judged, .yes)] else []",
               ("Calculus.citation_whole", "Calculus.citation_universal")),
    CoreMutant("citation-doubt-judged", "Drift.lean",
               "| .unknown => (.remainder, .unknown)",
               "| .unknown => (.judged, .yes)",
               ("Calculus.citation_whole", "Calculus.citation_universal")),
    # #139: declared decision disputes and warning coverage
    CoreMutant("dispute-revive-replaced", "Conflict.lean",
               "| .accepted | .applied | .verified | .landing => .yes",
               "| .accepted | .applied | .verified | .landing | .superseded => .yes",
               ("Calculus.decision_live_exact",)),
    CoreMutant("dispute-conditional-match", "Conflict.lean",
               "if unconditional then",
               "if true then",
               ("Calculus.dispute_scope_exact",)),
    CoreMutant("dispute-promote-inferred", "Conflict.lean",
               "else if o = .authored then .declared else .inferred",
               "else .declared",
               ("Calculus.dispute_exact",)),
    CoreMutant("dispute-cut-hides-witness", "Conflict.lean",
               "(search (!gap) witness, gap || hidden)",
               "(search (!gap) (witness && !cut), gap || hidden)",
               ("Calculus.dispute_report_exact",)),
    # #419: extra asset keys (R, U, V)
    CoreMutant("keys-empty-needs-kind", "AssetFields.lean",
               "if keys = [] then none", "if keys = [] then (if listed then none else some .unresolved)",
               ("Calculus.asset_fields_empty",)),
    CoreMutant("keys-partial-listing", "AssetFields.lean",
               "¬(listed ∧ hits = 1 ∧ rooted)", "¬((listed ∨ True) ∧ hits = 1 ∧ rooted)",
               ("Calculus.asset_fields_resolved",)),
    CoreMutant("keys-no-kind", "AssetFields.lean",
               "hits = 1 ∧ rooted) then", "hits ≤ 1 ∧ rooted) then",
               ("Calculus.asset_fields_resolved",)),
    CoreMutant("keys-two-kinds", "AssetFields.lean",
               "hits = 1 ∧ rooted) then", "(hits = 1 ∨ hits = 2) ∧ rooted) then",
               ("Calculus.asset_fields_resolved",)),
    CoreMutant("keys-unrooted", "AssetFields.lean",
               "hits = 1 ∧ rooted) then", "hits = 1 ∧ (rooted ∨ True)) then",
               ("Calculus.asset_fields_resolved",)),
    CoreMutant("keys-default-zero", "AssetFields.lean",
               "if errors = none then some .unchecked\n  else if errors ≠ some 0",
               "if errors = none ∧ False then some .unchecked\n  else if errors.getD 0 ≠ 0",
               ("Calculus.asset_fields_checked",)),
    CoreMutant("keys-one-error-ok", "AssetFields.lean",
               "if errors ≠ some 0", "if errors ≠ some 0 ∧ errors ≠ some 1",
               ("Calculus.asset_fields_checked",)),
    CoreMutant("keys-adjacent-only", "AssetFields.lean",
               "1 < keys.count arg.1", "keys[arg.2 + 1]? == some arg.1",
               ("Calculus.asset_fields_once", "Calculus.asset_fields_exact")),
    CoreMutant("keys-declared-trumps-protected", "AssetFields.lean",
               "if arg.1 ∈ reserved", "if arg.1 ∈ reserved ∧ arg.1 ∉ declared",
               ("Calculus.asset_fields_once", "Calculus.asset_fields_exact")),
    CoreMutant("keys-unknown-ok", "AssetFields.lean",
               "if arg.1 ∈ declared then none", "if arg.1 ∈ declared ∨ declared = [] then none",
               ("Calculus.asset_fields_declared", "Calculus.asset_fields_exact")),
    CoreMutant("keys-one-declaration", "AssetFields.lean",
               "if arg.1 ∈ declared then none", "if declared.count arg.1 = 1 then none",
               ("Calculus.asset_fields_declared", "Calculus.asset_fields_exact")),
    CoreMutant("keys-skip-last", "AssetFields.lean",
               "if arg.1 ∈ reserved", "if arg.2 + 1 = keys.length then none else if arg.1 ∈ reserved",
               ("Calculus.asset_fields_once", "Calculus.asset_fields_declared", "Calculus.asset_fields_exact")),
    CoreMutant("keys-duplicate-first", "AssetFields.lean",
               "if arg.1 ∈ reserved then some (.reserved arg.2)\n  else if 1 < keys.count arg.1 then some (.duplicate arg.2)",
               "if 1 < keys.count arg.1 then some (.duplicate arg.2)\n  else if arg.1 ∈ reserved then some (.reserved arg.2)",
               ("Calculus.asset_fields_exact",)),
    CoreMutant("keys-no-singleton", "AssetFields.lean",
               "if errors = none", "if errors = none ∨ keys.length = 1",
               ("Calculus.asset_fields_declared", "Calculus.asset_fields_exact")),
    # #110: permutation of whole steps
    CoreMutant("replan-extra", "Route.lean",
               "slots.length = order.length ∧", "slots.length ≤ order.length ∧",
               ("Calculus.replan_preserves_obligations",)),
    CoreMutant("replan-repeat", "Route.lean",
               "i ∈ order ∧ ∃ j", "True ∧ ∃ j",
               ("Calculus.replan_preserves_obligations",)),
    CoreMutant("replan-cross-root", "Route.lean",
               "\n    slots[j]?.map Prod.fst", "\n    slots[i]?.map Prod.fst",
               ("Calculus.replan_preserves_obligations",)),
    CoreMutant("replan-move-fixed", "Route.lean",
               "(slots[i].2 = true → j = i)\n",
               "(slots[i].2 = true → j ≤ i)\n",
               ("Calculus.replan_preserves_obligations", "Calculus.historical_events_unchanged")),
    CoreMutant("replan-identity-only", "Route.lean",
               "i ∈ order ∧ ∃ j", "order[i]? = some i ∧ ∃ j",
               ("Calculus.replan_preserves_obligations",)),
    # the operator queue (#546)
    CoreMutant("asked-law-answer-any", "Asked.lean",
               "def takes (entry id : Nat) (fits : Bool) : Bool := entry == id && fits",
               "def takes (entry id : Nat) (fits : Bool) : Bool := fits",
               ("Calculus.Asked.answer_takes_only_the_named", "Calculus.Asked.unnamed_answer_changes_nothing")),
    CoreMutant("asked-law-answer-unfit", "Asked.lean",
               "def takes (entry id : Nat) (fits : Bool) : Bool := entry == id && fits",
               "def takes (entry id : Nat) (fits : Bool) : Bool := entry == id",
               ("Calculus.Asked.answer_takes_only_the_named", "Calculus.Asked.unnamed_answer_changes_nothing")),
    CoreMutant("asked-law-answer-reorders", "Asked.lean",
               "if takes r.id id (fits r) then (rest, some r)", "if takes r.id id (fits r) then (rest.reverse, some r)",
               ("Calculus.Asked.answer_cases",)),
    CoreMutant("asked-law-raise-front", "Asked.lean",
               "def raiseAt (len : Nat) : Nat := len", "def raiseAt (len : Nat) : Nat := 0",
               ("Calculus.Asked.front_is_stable", "Calculus.Asked.Run.inv_step")),
    CoreMutant("asked-law-withdraw-others", "Asked.lean",
               "def keeps (owner agent : Nat) : Bool := owner != agent",
               "def keeps (owner agent : Nat) : Bool := owner == agent",
               ("Calculus.Asked.withdraw_only_theirs",)),
    # the ask tool (#549)
    CoreMutant("asked-law-shape-one-option", "Asked.lean",
               "def shape (options : Nat) (distinct : Bool) (labelMin labelMax saysMax question : Nat) : Bool :=\n  decide (2 ≤ options)",
               "def shape (options : Nat) (distinct : Bool) (labelMin labelMax saysMax question : Nat) : Bool :=\n  decide (1 ≤ options)",
               ("Calculus.Asked.shape_bounds",)),
    CoreMutant("asked-law-shape-five-options", "Asked.lean",
               "&& decide (options ≤ 4) &&", "&& decide (options ≤ 5) &&",
               ("Calculus.Asked.shape_bounds",)),
    CoreMutant("asked-law-pick-past-last", "Asked.lean",
               "decide (previous < pick) && decide (pick ≤ options)", "decide (previous < pick) && decide (pick ≤ options + 1)",
               ("Calculus.Asked.pick_in_range", "Calculus.Asked.answer_within_options")),
    CoreMutant("asked-law-empty-choice", "Asked.lean",
               "if many then decide (1 ≤ picks) else", "if many then true else",
               ("Calculus.Asked.count_whole", "Calculus.Asked.answer_within_options")),
    CoreMutant("asked-law-typed-anywhere", "Asked.lean",
               "def typedOk (offered : Bool) (len : Nat) : Bool := offered && decide (1 ≤ len)",
               "def typedOk (offered : Bool) (len : Nat) : Bool := decide (1 ≤ len)",
               ("Calculus.Asked.typed_only_offered", "Calculus.Asked.answer_within_options")),
    CoreMutant("asked-law-answer-keeps", "Asked.lean",
               "if takes r.id id (fits r) then (rest, some r)", "if takes r.id id (fits r) then (r :: rest, some r)",
               ("Calculus.Asked.answer_cases",)),
    # a folder under home the operator shows to commands (#956)
    CoreMutant("tool-root-law-binds-unasked", "ToolRoot.lean",
               "def binds (fit : Bool) (heard : Heard) : Bool := fit && heard == .yes", "def binds (fit : Bool) (heard : Heard) : Bool := fit && heard != .no",
               ("Calculus.ToolRoot.bound_needs_yes",)),
    CoreMutant("tool-root-law-binds-unfit", "ToolRoot.lean",
               "def binds (fit : Bool) (heard : Heard) : Bool := fit && heard == .yes", "def binds (fit : Bool) (heard : Heard) : Bool := heard == .yes",
               ("Calculus.ToolRoot.bound_needs_yes", "Calculus.ToolRoot.unfit_never_bound")),
    CoreMutant("tool-root-law-hears-another", "ToolRoot.lean",
               "if about then (if yes then .yes else .no) else before", "if about || yes then (if yes then .yes else .no) else before",
               ("Calculus.ToolRoot.heard_yes",)),
    CoreMutant("tool-root-law-asks-again", "ToolRoot.lean",
               "  present && fit && heard == .nothing", "  present && fit",
               ("Calculus.ToolRoot.asked_once",)),
    CoreMutant("tool-root-law-offers-unfit", "ToolRoot.lean",
               "  present && fit && heard == .nothing", "  present && heard == .nothing",
               ("Calculus.ToolRoot.unfit_never_offered",)),
    CoreMutant("tool-root-law-offers-alone", "ToolRoot.lean",
               "  present && fit && heard == .nothing", "  fit && heard == .nothing",
               ("Calculus.ToolRoot.no_operator_never_offers",)),
    CoreMutant("tool-root-law-ignores-sign-in", "ToolRoot.lean",
               "  !holdsHome && !holdsTree && !holdsSignIn", "  !holdsHome && !holdsTree",
               ("Calculus.ToolRoot.fit_iff",)),
    # a call stopped while it ran (#972)
    CoreMutant("stopped-law-read-only-uncertain", "Stopped.lean",
               "Bool := write || outside || beyond", "Bool := true",
               ("Calculus.Stopped.read_only_never_uncertain",)),
    CoreMutant("stopped-law-write-certain", "Stopped.lean",
               "Bool := write || outside || beyond", "Bool := outside || beyond",
               ("Calculus.Stopped.could_change_is_uncertain",)),
    # law W: the author of a statement (#1717)
    CoreMutant("author-none-is-operator", "Author.lean",
               "  | .none => .unwitnessed", "  | .none => .operator",
               ("Calculus.Author.default_decides_needs_operator", "Calculus.Author.default_sets_aside_needs_operator",
                "Calculus.Author.default_settles_needs_a_witness", "Calculus.Author.keyless_needs_operator",
                "Calculus.Author.no_session_settles_nothing", "Calculus.Author.no_witness_never_operator",
                "Calculus.Author.none_is_unwitnessed")),
    CoreMutant("author-harness-is-operator", "Author.lean",
               "  | .harness => .model", "  | .harness => .operator",
               ("Calculus.Author.default_decides_needs_operator", "Calculus.Author.default_sets_aside_needs_operator",
                "Calculus.Author.keyless_needs_operator", "Calculus.Author.marker_is_a_model",
                "Calculus.Author.no_witness_never_operator")),
    CoreMutant("author-marker-is-unwitnessed", "Author.lean",
               "  | .marker => .model", "  | .marker => .unwitnessed",
               ("Calculus.Author.default_settles_needs_a_witness", "Calculus.Author.marker_is_a_model",
                "Calculus.Author.none_is_unwitnessed", "Calculus.Author.witnessed_settlement_follows_key")),
    CoreMutant("author-typed-is-model", "Author.lean",
               "  | .typed => .operator", "  | .typed => .model",
               ("Calculus.Author.default_decides_needs_operator", "Calculus.Author.default_sets_aside_needs_operator",
                "Calculus.Author.keyless_needs_operator", "Calculus.Author.marker_is_a_model",
                "Calculus.Author.no_witness_never_operator")),
    CoreMutant("author-not-applicable-meets", "Author.lean",
               " | .prepared => some .meets\n  | .waive | .coverNotApplicable | .skip",
               " | .prepared | .coverNotApplicable => some .meets\n  | .waive | .skip",
               ("Calculus.Author.sets_aside_iff", "Calculus.Author.meets_iff")),
    CoreMutant("author-accept-meets", "Author.lean",
               "  | .accept | .allowPush => some .decides\n  | .attest |",
               "  | .allowPush => some .decides\n  | .accept | .attest |",
               ("Calculus.Author.meets_iff", "Calculus.Author.decides_iff",
                "Calculus.Author.default_acceptance_needs_operator")),
    CoreMutant("author-default-takes-a-model-acceptance", "Author.lean",
               "  | .decides => ⟨false, true, false⟩", "  | .decides => ⟨true, true, false⟩",
               ("Calculus.Author.default_only_operator_decides", "Calculus.Author.default_unwitnessed_as_model",
                "Calculus.Author.default_decides_needs_operator", "Calculus.Author.keyless_needs_operator")),
    CoreMutant("author-default-takes-an-unwitnessed-acceptance", "Author.lean",
               "  | .decides => ⟨false, true, false⟩", "  | .decides => ⟨false, true, true⟩",
               ("Calculus.Author.default_only_operator_decides", "Calculus.Author.default_unwitnessed_as_model",
                "Calculus.Author.default_decides_needs_operator", "Calculus.Author.keyless_needs_operator")),
    CoreMutant("author-push-consent-meets", "Author.lean",
               "  | .accept | .allowPush => some .decides\n  | .attest |",
               "  | .accept => some .decides\n  | .allowPush | .attest |",
               ("Calculus.Author.meets_iff", "Calculus.Author.decides_iff",
                "Calculus.Author.default_push_consent_needs_operator",
                "Calculus.Author.no_policy_opens_push_consent")),
    CoreMutant("author-secret-shape-unclassed", "Author.lean",
               "  | .allowSecretShape | .publish | .withdraw | .void =>\n    some .setsAside\n  | .reopen | .lifecycleBack => some .reopens\n  | .coverUnsupported | .revise",
               "  | .publish | .withdraw | .void =>\n    some .setsAside\n  | .reopen | .lifecycleBack => some .reopens\n  | .allowSecretShape | .coverUnsupported | .revise",
               ("Calculus.Author.no_policy_opens_secret_shape", "Calculus.Author.sets_aside_iff",
                "Calculus.Author.unclassed_iff")),
    CoreMutant("author-settle-unclassed", "Author.lean",
               "  | .propose | .dropOwn | .close => none\n  | .settle => some .settles",
               "  | .propose | .dropOwn | .close | .settle => none",
               ("Calculus.Author.default_settles_needs_a_witness", "Calculus.Author.no_session_settles_nothing",
                "Calculus.Author.settles_iff", "Calculus.Author.unclassed_iff",
                "Calculus.Author.witnessed_settlement_follows_key")),
    CoreMutant("author-close-sets-aside", "Author.lean",
               "  | .propose | .dropOwn | .close => none",
               "  | .propose | .dropOwn => none\n  | .close => some .setsAside",
               ("Calculus.Author.sets_aside_iff", "Calculus.Author.unclassed_iff")),
    CoreMutant("author-push-consent-has-a-key", "Author.lean",
               "  | .allowSecretShape | .publish | .allowPush => false",
               "  | .allowSecretShape | .publish => false\n  | .allowPush => true",
               ("Calculus.Author.keyed_iff", "Calculus.Author.no_policy_opens_push_consent")),
    CoreMutant("author-publish-has-a-key", "Author.lean",
               "  | .allowSecretShape | .publish | .allowPush => false",
               "  | .allowSecretShape | .allowPush => false\n  | .publish => true",
               ("Calculus.Author.keyed_iff", "Calculus.Author.no_policy_opens_publish")),
    CoreMutant("author-key-ignored", "Author.lean",
               "  closed c (if hasKey act then pol c else defaultTakes c)",
               "  closed c (pol c)",
               ("Calculus.Author.no_key_no_policy",)),
    CoreMutant("author-unwitnessed-settles", "Author.lean",
               "  | .settles => { t with unwitnessed := false }", "  | .settles => t",
               ("Calculus.Author.no_session_settles_nothing",)),
    CoreMutant("author-default-settles-unwitnessed", "Author.lean",
               "  | .settles => ⟨true, true, false⟩", "  | .settles => ⟨true, true, true⟩",
               ("Calculus.Author.default_settles_not_unwitnessed",)),
    CoreMutant("author-settle-has-no-key", "Author.lean",
               "  | .settle => true                                       -- settled_from",
               "  | .settle => false",
               ("Calculus.Author.keyed_iff", "Calculus.Author.witnessed_settlement_follows_key")),
    CoreMutant("author-void-unclassed", "Author.lean",
               " | .withdraw | .void =>\n    some .setsAside\n  | .reopen | .lifecycleBack => some .reopens\n  | .coverUnsupported",
               " | .withdraw =>\n    some .setsAside\n  | .reopen | .lifecycleBack => some .reopens\n  | .void | .coverUnsupported",
               ("Calculus.Author.sets_aside_iff", "Calculus.Author.unclassed_iff")),
    CoreMutant("author-reopen-sets-aside", "Author.lean",
               "  | .reopen | .lifecycleBack => some .reopens",
               "  | .reopen | .lifecycleBack => some .setsAside",
               ("Calculus.Author.sets_aside_iff", "Calculus.Author.reopens_iff")),
    CoreMutant("author-default-takes-a-model", "Author.lean",
               "  | .setsAside => ⟨false, true, false⟩", "  | .setsAside => ⟨true, true, false⟩",
               ("Calculus.Author.default_only_operator_sets_aside", "Calculus.Author.default_unwitnessed_as_model",
                "Calculus.Author.default_sets_aside_needs_operator", "Calculus.Author.keyless_needs_operator")),
    CoreMutant("author-default-takes-unwitnessed", "Author.lean",
               "  | .setsAside => ⟨false, true, false⟩", "  | .setsAside => ⟨false, true, true⟩",
               ("Calculus.Author.default_only_operator_sets_aside", "Calculus.Author.default_unwitnessed_as_model",
                "Calculus.Author.default_sets_aside_needs_operator", "Calculus.Author.keyless_needs_operator")),
    CoreMutant("author-default-refuses-operator", "Author.lean",
               "  | .setsAside => ⟨false, true, false⟩", "  | .setsAside => ⟨false, false, false⟩",
               ("Calculus.Author.default_only_operator_sets_aside", "Calculus.Author.default_takes_the_operator",
                "Calculus.Author.default_sets_aside_needs_operator", "Calculus.Author.keyless_needs_operator")),
    CoreMutant("author-default-meets-refuses-model", "Author.lean",
               "  | .meets => ⟨true, true, true⟩", "  | .meets => ⟨false, true, true⟩",
               ("Calculus.Author.default_unwitnessed_as_model", "Calculus.Author.default_model_statement_counts")),
    CoreMutant("author-takes-ignores-policy", "Author.lean",
               "  | .model => t.model", "  | .model => true",
               ("Calculus.Author.default_decides_needs_operator", "Calculus.Author.default_only_operator_decides",
                "Calculus.Author.default_only_operator_sets_aside", "Calculus.Author.default_sets_aside_needs_operator",
                "Calculus.Author.default_unwitnessed_as_model", "Calculus.Author.keyless_needs_operator",
                "Calculus.Author.takes_reads_policy")),
    CoreMutant("author-lowering-filtered", "Author.lean",
               "  | none => true", "  | none => false",
               ("Calculus.Author.lowering_always_counts",)),
    CoreMutant("author-author-unread", "Author.lean",
               "  | some c => takes (author w) (inForce pol act c)", "  | some _ => true",
               ("Calculus.Author.countsStmt_attested", "Calculus.Author.countsStmt_waived",
                "Calculus.Author.default_decides_needs_operator", "Calculus.Author.default_sets_aside_needs_operator",
                "Calculus.Author.default_settles_needs_a_witness", "Calculus.Author.keyless_needs_operator",
                "Calculus.Author.no_session_settles_nothing", "Calculus.Author.untaken_skip_unrecorded",
                "Calculus.Author.witnessed_settlement_follows_key")),
    CoreMutant("author-filter-keeps-all", "Author.lean",
               "(l : List α) : List α := l.filter keep", "(l : List α) : List α := l",
               ("Calculus.Author.untaken_changes_nothing", "Calculus.Author.none_taken_is_empty",
                "Calculus.Author.kept_adds_nothing")),
    CoreMutant("author-waiver-as-statement", "Author.lean",
               "def actOfStmt (attested : Bool) : Act := if attested then .attest else .waive",
               "def actOfStmt (attested : Bool) : Act := if attested then .attest else .attest",
               ("Calculus.Author.countsStmt_waived",)),
    CoreMutant("author-attestation-unfiltered", "Author.lean",
               "  counts pol (actOfStmt attested) w",
               "  attested || counts pol (actOfStmt attested) w",
               ("Calculus.Author.countsStmt_attested",)),
    CoreMutant("author-skip-by-anyone", "Author.lean",
               "  !(kept (counts pol .skip) skips).isEmpty", "  !skips.isEmpty",
               ("Calculus.Author.untaken_skip_unrecorded",)),
    CoreMutant("author-skip-as-statement", "Author.lean",
               "  !(kept (counts pol .skip) skips).isEmpty",
               "  !(kept (counts pol .attest) skips).isEmpty",
               ("Calculus.Author.untaken_skip_unrecorded",)),
    CoreMutant("author-later-keeping-adds", "Author.lean",
               "  | some held => some held", "  | some held => some (held ++ k)",
               ("Calculus.Author.keeping_never_replaced", "Calculus.Author.held_stays")),
    CoreMutant("author-kept-by-id-alone", "Author.lean",
               "  k.lookup d.id == some d.digest", "  (k.lookup d.id).isSome",
               ("Calculus.Author.changed_falls_out", "Calculus.Author.keeping_keeps_what_stood")),
    CoreMutant("author-keep-everything", "Author.lean",
               "  (ds.filter (·.accepted)).map (fun d => (d.id, d.digest))",
               "  ds.map (fun d => (d.id, d.digest))",
               ("Calculus.Author.keeping_keeps_what_stood",)),
    CoreMutant("author-unkept-accepts", "Author.lean",
               "  d.accepted && (counts pol .accept d.witness || isKept k d)", "  d.accepted",
               ("Calculus.Author.accepts_only_accepted", "Calculus.Author.unkept_unwitnessed_accepts_nothing")),
)


def calibrate_core(mutant: CoreMutant, scratch: Path) -> None:
    """A core mutant: the Calculus library alone, built against the mutated
    definition; the named theorems, and only they, must fail."""
    project = scratch / "proofs"
    project.mkdir()
    for name in ("lakefile.toml", "lean-toolchain", "lake-manifest.json", "Calculus.lean"):
        shutil.copy2(PROOFS / name, project / name)
    shutil.copytree(CALCULUS, project / "Calculus")
    source = project / "Calculus" / mutant.file
    text = source.read_text()
    if text.count(mutant.before) != 1:
        raise SystemExit(f"FAIL core {mutant.name}: mutation site does not match exactly once")
    source.write_text(text.replace(mutant.before, mutant.after))
    (project / ".lake").mkdir()
    os.symlink(PROOFS / ".lake" / "packages", project / ".lake" / "packages")
    # The passing build's outputs, as kernel mutants do (#95, #363): Lake
    # rebuilds the mutated file and what imports it; a calculus file that
    # does not import it cannot fail under it and elaborates as it did
    # there. A real copy: Lake rewrites in place.
    if (PROOFS / ".lake" / "build").is_dir():
        shutil.copytree(PROOFS / ".lake" / "build", project / ".lake" / "build", symlinks=True)
    build = run(["lake", "build", "Calculus"], project)
    if build.returncode == 0:
        raise SystemExit(f"FAIL core {mutant.name}: the calculus still builds against the mutation")
    failures, unattributed = failing_theorems(build.stdout, project)
    if unattributed:
        print(build.stdout)
        raise SystemExit(f"FAIL core {mutant.name}: errors outside the theorem files: {unattributed}")
    expected = set(mutant.fails)
    if failures != expected:
        print(build.stdout)
        raise SystemExit(f"FAIL core {mutant.name}: expected {sorted(expected)} to fail, got {sorted(failures)}")
    print(f"core calibration: {mutant.name} rejected by {', '.join(sorted(failures))}", flush=True)


# Calculus claims proved from other claims, not by unfolding a definition:
# a mutated definition breaks the claims they follow from, and these still
# build. Each names what it follows from, so the list is reviewed with it.
DERIVED = {
    "Calculus.Authority.no_dominates": "strength_four and top_le, which stands on strength_le: authority-law-answer-over-no breaks strength_le",
    "Calculus.Authority.reserved_always_denied": "no_dominates of the reserved statement: authority-law-answer-over-no breaks what no_dominates stands on",
    "Calculus.Authority.noes_only_narrow": "strength_four and top_le: authority-law-answer-over-no breaks what they stand on",
    "Calculus.Authority.attenuate_narrows": "no_holds_only_narrow over attenuate_never_holds: authority-law-lend-holds breaks attenuate_never_holds; the RFC's laws.py (2026-12-24-one-authority) finds a counterexample under it",
    "Calculus.Authority.attenuate_trans": "attenuate_narrows of a longer list: authority-law-lend-holds; the RFC's laws.py (2026-12-24-one-authority) finds a counterexample under it",
    "Calculus.Authority.confirm_asks_before_a_change": "top_mode and top_attained: authority-law-confirm-skips-beyond breaks top_mode; the RFC's laws.py (2026-12-24-one-authority) finds a counterexample under it",
    "Calculus.Authority.write_beyond_is_reach_and_change": "top_mode and top_filed: authority-law-confirm-skips-beyond and authority-law-file-unclipped break them; the RFC's laws.py (2026-12-24-one-authority) finds a counterexample under it",
    "Calculus.Authority.decide_is_standing": "top_mode and top_filed: authority-law-confirm-asks-all-beyond and authority-law-file-unclipped break them; the RFC's laws.py (2026-12-24-one-authority) finds a counterexample under it",
    "Calculus.Authority.only_operator_widens": "no_holds_only_narrow and made_hold: authority-law-project-holds breaks made_hold",
    "Calculus.Authority.no_operator_never_asks": "decide_word: authority-law-absent-asks breaks it",
    "Calculus.Authority.would_never_asks": "would_keeps: authority-law-would-asks breaks it",
    "Calculus.Authority.dropped_is_by_no": "would_holds, must_holds and held_names_its_grant: authority-law-asked-is-dropped and authority-law-dropped-is-held break would_holds",
    "Calculus.Authority.free_only_without_no": "found_word and bars_named: authority-law-free-run-unbarred and authority-law-bar-only-a-pass break found_word",
    "Calculus.Authority.held_is_passed": "would_holds and must_holds: authority-law-asked-is-held breaks would_holds",
    "Calculus.Authority.mode_monotone": "loose_decide_le, heard_le and top_mode: authority-law-flow-stops and authority-law-file-unclipped break top_mode",
    "Calculus.Authority.send_is_goes": "top_mode, top_sends and decide_word: authority-law-send-guarded breaks top_sends",
    "Calculus.Authority.no_answer_outside_open": "top_mode and top_filed: authority-law-open-yields and authority-law-file-unclipped break them",
    "Calculus.Authority.permit_is_need": "decide_word and top_le: authority-law-absent-asks breaks decide_word",
    "Calculus.Authority.off_runs_nothing_free": "free_only_without_no and off_bars_free: authority-law-implied-left-out breaks off_bars_free",
    "Calculus.Authority.word_ignores_order": "top and bars read which statements are there, over bars_within and top_attained: authority-law-answer-over-no breaks the bound top stands on",
    "Calculus.Authority.listed_is_allowed": "top_mode and decide_word: authority-law-confirm-beyond and authority-law-absent-asks break them",
    "Calculus.Report.report_ask_needs_answer": "report_send_iff at the ask standing: report-law-ask-sends breaks report_send_iff",
    "Calculus.Report.report_denied_never_sends": "report_send_iff read forwards: report-law-denied breaks report_send_iff",
    "Calculus.Report.report_not_ours_never_sends": "report_send_iff read forwards: report-law-not-ours breaks report_send_iff",
    "Calculus.Report.report_sent_once": "report_send_iff read forwards: report-law-twice and report-law-sending break report_send_iff",
    "Calculus.Report.report_held_asks_when_unsure": "report_send_iff read forwards: report-law-not-ours, report-law-denied and report-law-secret-held break report_send_iff",
    "Calculus.Report.report_answer_is_the_approvals": "report_ask_needs_answer, so report_send_iff, with Approval.pass_needs_answer: report-law-ask-sends breaks report_send_iff",
    "Calculus.Budget.order_does_not_matter": "spawn_all_amounts for two orders: budget-law-share-by-position breaks spawn_all_amounts",
    "Calculus.Model.child_never_widens": "effort_within and project_never_widens: model-law-effort-unchecked breaks the first and model-law-project-joins the second",
    "Calculus.Flow.compiled_stop_scope_is_rows": "rowRule_some: flow-law-stop-gains-scope breaks rowRule_some, which compiled_stop_scope_is_rows rests on",
    "Calculus.Census.no_start_is_a_hole": "mem_implied: census-law-no-start-implied breaks mem_implied, which no_start_is_a_hole rests on",
    "Calculus.Flow.compiled_keeps_requirements": "rowRule_some: flow-law-drops-require breaks rowRule_some, which compiled_keeps_requirements rests on",
    "Calculus.Flow.compiled_before_names_no_actor": "rowRule_some: flow-law-actor-scoped breaks rowRule_some, which compiled_before_names_no_actor rests on",
    "Calculus.Flow.compiled_audit_ends": "rowRule_some: flow-law-endless-audit breaks rowRule_some, which compiled_audit_ends rests on",
    "Calculus.Flow.flow_adds_no_pass_compiled": "compiled_pass_iff: flow-law-ignores-match breaks compiled_pass_iff, which flow_adds_no_pass_compiled rests on",
    "Calculus.valued_word_keeps_rule": "valued_word_is_doubt and word_doubt_keeps_rule: valued-law-yes breaks the first and lacks-doubt-drops-rule breaks the second",
    "Calculus.foldr_join_append": "Decision.join_assoc and Decision.pass_join by induction on the first list: the join-law core mutants break those two",
    "Calculus.read_through_only_narrows": "foldr_join_append with Decision.join_eq_pass: a pass of the whole is a pass of both parts; the join-law core mutants break join_eq_pass",
    "Calculus.After.outside_paths_never_reported": "mem_reported: after-law-unjudged-dropped breaks mem_reported, which this rests on",
    "Calculus.After.judged_write_not_reported": "mem_reported: after-law-unjudged-dropped breaks mem_reported, which this rests on",
    "Calculus.After.other_path_covers_nothing": "mem_reported: after-law-unjudged-dropped breaks mem_reported, which this rests on",
    "Calculus.Census.holes_none_iff_whole": "holes_mem_iff: census-law-present-is-hole breaks holes_mem_iff, which holes_none_iff_whole rests on",
    "Calculus.Crawl.cite_resolves_to_fetched": "kept_names_fetched: crawl-law-kept-without-record and crawl-law-write-over-other break kept_names_fetched",
    "Calculus.Crawl.follow_bounded": "follow_iff: crawl-law-follow-over-budget breaks follow_iff",
    "Calculus.Crawl.exit_error_iff": "fold_error over worse_error: crawl-law-error-is-incomplete breaks worse_error",
    "Calculus.ToolRoot.refused_never_bound": "bound_needs_yes turned round: tool-root-law-binds-unasked breaks bound_needs_yes",
    "Calculus.Asked.Run.inv_exec": "inv_step over a list of operations, by induction: asked-law-raise-front breaks inv_step",
    "Calculus.Asked.taken_were_raised": "inv_exec from the empty run: the taken requests are part of a permutation of the raised ones; asked-law-raise-front breaks inv_step and asked-law-answer-keeps the answer_cases it rests on",
    "Calculus.Asked.waiting_in_raise_order": "inv_exec from the empty run: the queue is a sublist of the raised; asked-law-raise-front breaks inv_step and asked-law-answer-reorders the answer_cases it rests on",
    "Calculus.Asked.one_answer": "inv_exec from the empty run with List.Nodup over the permutation: a request taken twice would repeat an identity; asked-law-answer-keeps breaks the answer_cases it rests on",
    "Calculus.Batch.dispatch_needs_pass": "land_call with Turn.dispatch_needs_pass at the position's phase: batch-law-dispatch-on-ask breaks land_call",
    "Calculus.Batch.batch_bounded": "reach_inv's limit and capacity rows, and inv_step on one more input: batch-law-limit-ignored breaks inv_begin and batch-law-skip-unanswered breaks inv_step",
    "Calculus.Batch.reach_inv": "inv_step and inv_empty, by induction on the reach: batch-law-skip-unanswered and batch-law-interrupt-first break inv_step",
    "Calculus.Splice.all_or_nothing": "run_applied and stepOne_done: a refusal is the only other result of run, so splice-law-batch-skips and splice-law-ignore-read break the steps it is read from",
    "Calculus.Splice.chain_unique_exact": "stepOne_done at each step of the chain, by induction on the edits: splice-law-ignore-read breaks stepOne_done",
    "Calculus.Splice.chain_complement": "stepOne_done at each step of the chain, by induction on the edits: splice-law-ignore-read breaks stepOne_done",
    "Calculus.Splice.chain_within_read": "stepOne_done at each step of the chain, by induction on the edits: splice-law-ignore-read breaks stepOne_done",
    "Calculus.Splice.each_unique_exact": "chain_unique_exact over run_applied: applyAll is the chain run produces",
    "Calculus.Splice.complement_unchanged_all": "chain_complement over run_applied: applyAll is the chain run produces",
    "Calculus.Splice.within_read": "chain_within_read over run_applied: applyAll is the chain run produces",
    "Calculus.Splice.known_aligned": "knownAfter's definition at the replaced span, by induction on the edits",
    "Calculus.SitePolicy.judge_pass_iff": "judge_closed with closed_pass_iff: sitepolicy-law-kb-posture and sitepolicy-law-no-pin break judge_closed",
    "Calculus.SitePolicy.flow_adds_no_pass": "Decision.join_eq_pass, pass_join, join_comm and join_assoc over a fold; join's own laws are calibrated with it",
    "Calculus.Commit.commit_needs_write": "admit_inv at an admitted commit: commit-law-no-write breaks admit_inv",
    "Calculus.Commit.commit_needs_grant": "admit_inv at an admitted commit: commit-law-no-grant breaks admit_inv",
    "Calculus.Commit.commit_within_tree": "admit_inv with pathsFlaw_none: commit-law-reserved and commit-law-empty break pathsFlaw_none",
    "Calculus.Commit.new_branch_only": "admit_inv with branchFlaw_none: commit-law-moves-a-branch breaks branchFlaw_none",
    "Calculus.Commit.session_commit_same_branch": "commit_exactly_approved at a session approval: commit-law-session-answers-rule breaks it, and commit-law-session-any-branch breaks commit_cover_iff",
    "Calculus.Grants.profile_only_asks": "never_more_than_asked and grants_narrow: grants-law-any-parent breaks both",
    "Calculus.Grants.askable_narrow_trans": "askable_narrow at each spawn of the line of descent, by induction: grants-law-askable-copied breaks askable_narrow",
    "Calculus.Grants.ask_needs_ask": "call_within_grants at the ask effect: grants-law-within-ignores breaks call_within_grants",
    "Calculus.Grants.narrow_trans": "grants_narrow at each spawn of the line of descent, by induction: grants-law-any-parent breaks grants_narrow",
    "Calculus.Turn.stop_bounded": "reach_inv (blocked counts the resumes since the last end, at most limit) and one step: turn-law-count-from-zero breaks reach_inv",
    "Calculus.Turn.release_needs_record": "release_needs_record_step with reach_inv's settling row: turn-law-release-on-returned breaks the step form",
    "Calculus.bound_exit_pair": "exit_pair_exact, bound_exit_fields and exit_fields_exact on the two supplied bindings",
    "Calculus.pre_receive_keeps_verdict": "own_inputs_keep_verdict at approved, approved, own, own",
    "Calculus.has_word_eq_yes_iff": "has_word_yes_iff at equality: hasWord over decide (a = b)",
    "Calculus.no_word_keys_unchanged": "unscoped_applies: Site.appliesWords is Site.applies, whose told row it is",
    "Calculus.History.ends_ignore_derived": "derived_never_a_record: the count reads the records, which history does not change",
    "Calculus.History.out_ignores_derived": "derived_never_a_record: out: reads the records, which history does not change",
    "Calculus.History.in_ignores_derived": "derived_never_a_record: in: reads the records, which history does not change",
    "Calculus.History.fit_ignores_derived": "derived_never_a_record: fit: reads the records, which history does not change",
    "Calculus.adopt_never_meets": "Tri.all_eq_yes: a list whose first word is not yes is not all yes; adopt is not read, so no definition of it can break this",
    "Calculus.expect_unknown_never_passes": "Tri.unknown_never_admits at the word expect gave: a doubt is not admitted whatever the expectation",
    "Calculus.none_means_no_row_matches": "none_needs_whole with listing_complete: a whole scan with nothing undecided that shows no row has no record that is yes",
    "Calculus.path_witness": "search_yes_iff at a checker that said true: a path that passes is found, whatever the walk's extent",
    "Calculus.cited_scoped_ambiguous_untold": "cited_fresh_iff and cited_told_names_one over scoped_ambiguous_never_one: an ambiguous name is not one declaration",
    "Calculus.Thing.mem_all": "decided over the constructors of Thing",
    "Calculus.Thing.reaches_lower": "names_lower along a chain of references",
    "Calculus.Thing.names_acyclic": "reaches_lower: a rank never below itself",
    "Calculus.use_needs_generation": "resolve_one_mem with unresolved_never_judged",
    "Calculus.evidence_needs_generation": "answered_iff_witness with answers_needs_ground",
    "Calculus.unknown_never_clean": "pass_clean_iff at a policy holding unknown",
    "Calculus.no_policy_is_declared": "pass_clean_iff at a policy with an unmet requirement",
    "Calculus.pass_refines_admit": "pass_clean_iff with admit_pass_iff",
    "Calculus.settle_and": "settle withholds on a guard of resolved and passes w otherwise; no definition of settle that only withholds breaks it",
    "Calculus.settle_idem": "settle_only_withholds with settle_unknown: settling a word settle gave changes nothing",
    "Calculus.Life.asking_only_withholds": "gated_clean_iff at both policies: the iff has the policy only as a hypothesis, so no definition of gated that keeps it can break this",
    "Calculus.differ_perm": "differ_iff: the members decide differ, and a permutation keeps them",
    "Calculus.isEmpty_perm": "List.isEmpty_iff: only the empty list permutes to the empty list",
    "Calculus.counted_place": "decided over the table of placed at declared yes, and Fit.tri",
    "Calculus.answered_iff_witness": "List.any over answers: a witness search for every definition of answers",
    "Calculus.answered_is_search": "search_yes_iff with answered_iff_witness",
    "Calculus.issuer_never_promoted": "class_never_promoted at the issuer's class",
    "Calculus.issuers_top": "decided over Accept.top and the table of met",
    "Calculus.Tri.le_refl": "decided over the three words of leb",
    "Calculus.Tri.le_trans": "decided over the three words of leb",
    "Calculus.Tri.le_antisymm": "decided over the three words of leb",
    "Calculus.Tri.refines_only_unknown": "decided over the three words of leb",
    "Calculus.Tri.and_assoc": "decided over the table of and",
    "Calculus.Tri.and_idem": "decided over the table of and",
    "Calculus.Tri.and_yes": "decided over the table of and",
    "Calculus.Tri.and_mono": "decided over the tables of and and leb",
    "Calculus.Tri.and_eq_yes": "decided over the table of and",
    "Calculus.Tri.all_eq_no": "and_eq_no",
    "Calculus.Tri.all_mono": "and_mono",
    "Calculus.Tri.more_never_admits": "all_append, admits_iff",
    "Calculus.Decision.join_assoc": "decided over the table of join",
    "Calculus.Decision.join_idem": "decided over the table of join",
    "Calculus.Decision.pass_join": "decided over the table of join",
    "Calculus.Decision.join_eq_pass": "decided over the table of join",
    "Calculus.unknown_never_passes": "admit_pass_iff",
    "Calculus.no_never_passes": "admit_pass_iff",
    "Calculus.unscoped_applies": "the definition of Site.applies",
    "Calculus.remainder_append": "List.countP_append",
    "Calculus.whole_append": "remainder_append",
    "Calculus.judged_never_counts": "the definition of remainder",
    "Calculus.remainder_never_whole": "universal_yes_iff, whole_iff_no_remainder",
    "Calculus.empty_never_yes": "universal_yes_iff",
    "Calculus.universal_sound": "universal_yes_iff",
    "Calculus.universal_no_of_witness": "the first branch of universal",
    "Calculus.search_yes_iff": "the first branch of search",
    "Calculus.met_narrows": "decided over the standings and the policy's three fields",
    "Calculus.unknown_never_met": "the definition of met",
    "Calculus.inf_idem": "decided over the policy's three fields",
    "Calculus.older_never_outvotes": "deciding_is_newest",
    "Calculus.posture_only_narrows": "decided over the bases and postures",
    "Calculus.stricter_assoc": "decided over the postures",
    "Calculus.resolve_nil": "the definition of resolve",
    "Calculus.resolve_order_free": "resolve_one_mem, resolve_one_agree",
    "Calculus.settle_only_withholds": "decided over the definition of settle",
    "Calculus.settle_refines": "decided over the definition of settle",
    "Calculus.unresolved_unknown": "the definition of about",
    "Calculus.asOf_needs_commit": "asOf_elsewhere_unknown and asOf_at_commit, by cases on whether the snapshot is the commit",
    "Calculus.Words.refines_refl": "the first disjunct of refines",
    "Calculus.Life.final_stays": "off_table_refused at final_absorbs",
    "Calculus.Life.cursor_never_back": "firstOpen_some, firstOpen_none and firstOpen_le with final_along",
    "Calculus.Manner.never_promoted": "rank_joinAll, from rank_join",
    "Calculus.silent_admits_all": "Fit.free_iff_silent: a free record is admitted",
    "Calculus.conforms_needs_whole": "remainder_never_whole at an untyped record",
    "Calculus.misfit_never_conforms": "universal_no_of_witness at a misfit record",
    "Calculus.Life.ofTable_final": "final_stays: Life.ofTable proves final_absorbs in its definition",
    "Calculus.isA_no_needs_whole": "absence_needs_whole at the chain's search",
    "Calculus.cycle_never_no": "climb_whole_root with climb_reaches: a whole chain ends at a root",
    "Calculus.typed_range_closed": "typed_range at two given bounds",
    "Calculus.unread_value_never_misfit": "unread_value_untyped, placed at a declared place",
    "Calculus.typed_misfit_needs_read": "unread_value_never_misfit",
    "Calculus.scoped_not_found": "the definition of scopedRes at two empty steps",
    "Calculus.scoped_flat": "the definition of scopedRes: a step that found nothing is its own fall-back",
    "Calculus.scopedAt_root": "scoped_flat at the root namespace",
    "Calculus.Invariant.iter_complete": "exists_stable, stable_closed and iter_mono: a fixed point before as many rounds as there are states holds every state a path reaches",
    "Calculus.Invariant.along_iff_walk": "mem_edges: an Along step is an edge exactly when the lifecycle writes it, so a path of edges is an Along sequence",
    "Calculus.Invariant.noPath_witness": "noPath_iff and along_iff_walk: a broken invariant is a path, and a path is an Along sequence",
    "Calculus.Invariant.passesVia_witness": "passesVia_iff and along_iff_walk: a broken invariant is a path that leaves the state out",
    "Calculus.Invariant.canFinish_fails": "canFinish_iff: no final state reached is no final state along any path",
    "Calculus.Invariant.Inv.holds_iff": "noPath_iff, canFinish_iff and passesVia_iff at the three forms of Inv",
    "Calculus.Instance.out_iff_live_end": "out_is_count with search_yes_iff: a witness of atLeastOne is an end",
    "Calculus.Instance.out_agrees_with_count": "out_is_count: counted .some is atLeastOne, and Tri.not swaps yes and no",
    "Calculus.Instance.count_misfit_matches": "fit_atom_eq_fit at a misfit, and the definition of fitIs at equal words",
    "Calculus.Instance.count_ambiguous_never_missing": "out_agrees_with_count with out_ambiguous_never_no: the count says of an ambiguous from what out: says",
    "Calculus.Instance.subkind_accepted": "isA_witness and isA_complete: a chain WF reads whole is searched by the shipped kernels, so no definition of the places can break it",
    "Calculus.no_inputs_read": "the definition of Tri.all over no flags: no input reads whole, as before inputs existed",
    "Calculus.reach_is_returned": "reach_returned_from from a reach of 0",
    "Calculus.reach_foldl_sublist": "reach_step_ge and reach_step_mono over the sublist's constructors",
    "Calculus.reach_sublist": "reach_foldl_sublist from a reach of 0",
    "Calculus.plan_fresh_counts": "the three read-plan cases and law U on the original account",
    "Calculus.Instance.check_hiding": "sublist monotonicity of candidates and per-directory whole flags on Fault.bad",
    "Calculus.Instance.listedEnd_hiding": "chain_prefix, climb_whole_eq and search_hiding on listedEnd",
    "Calculus.Instance.takes_hiding": "listedEnd_hiding over r.src and a.kind",
    "Calculus.Instance.presence_hiding": "case split on Held with typedKeys inclusion and chain whole equality",
    "Calculus.Instance.assetPlaces_no_new_misfit": "kindPlace_hiding, presence_hiding, assetTable_hiding, takes_hiding and endsOf_table_hiding",
    "Calculus.Instance.fit_hiding": "assetPlaces_no_new_misfit and assetPlaces_no_new_fits_or_free over Fit.all",
    "Calculus.Instance.linkPlaces_no_new_misfit": "typePlace_hiding, endPlace_hiding and linkTable_hiding",
    "Calculus.Instance.linkPlaces_misfit_leaves_unknown": "typePlace_hiding, endPlace_hiding and linkTable_hiding",
    "Calculus.Instance.linkPlaces_no_new_fits_or_free": "typePlace_hiding, endPlace_hiding and linkTable_hiding",
    "Calculus.Instance.linkFit_hiding": "linkPlaces_no_new_misfit and linkPlaces_no_new_fits_or_free over Fit.all",
    "Calculus.Instance.hasAtom_hiding": "presence_hiding with chainDecls_prefix and climb_whole_eq",
    "Calculus.Instance.outAtom_hiding": "linkTable_hiding and closed-word preservation of Link.live",
    "Calculus.Instance.inAtom_hiding": "linkTable_hiding and closed-word preservation of Link.live",
    "Calculus.Instance.fitAtom_hiding": "fit_hiding composed with fitIs for w != untyped",
    "Calculus.Union.union_comm": "List.mem_append commutativity",
    "Calculus.Union.union_idem": "List.mem_append idempotence",
    "Calculus.Union.union_grows": "List.mem_append left injection",
    "Calculus.Union.done_stays": "monotonicity of StepDone under subset",
    "Calculus.Union.loss_never_grants": "Head preservation when removing another record",
    "Calculus.Union.closed_not_open": "direct contradiction between c.closes = true and false",
    "Calculus.Union.unseen_opening_opens": "direct construction of RunOpen from an unseen opening",
    "Calculus.Union.lower_number_is_not_sight": "counterexample [1, 2, 2, 3] for Numbered",
    "Calculus.Union.cut_series_is_not_sight": "counterexample [1, 2, 3] for OldSaw on a cut series",
    "Calculus.Union.recorded_stays": "monotonicity of Recorded under subset",
    "Calculus.Author.all_taken_is_today": "List.filter_eq_self over kept",
    "Calculus.Author.empty_keeping_keeps_none": "isKept on empty keptOf",
    "Calculus.Author.later_keeping_adds_nothing": "keptOf over held_stays; author-later-keeping-adds breaks held_stays",
    "Calculus.Compact.whole_parts_none": "grouped_append at whole; compact-law-depth-forgets-results breaks grouped_append",
    "Calculus.Compact.cut_parts_none": "whole_parts_none at cut_whole; compact-law-cut-as-it-was breaks cut_whole",
    "Calculus.Compact.plan_parts_none": "cut_parts_none from plan_cut_fits; compact-law-plan-takes-parted breaks plan_cut_fits",
}


def unnamed_laws() -> list[str]:
    """Calculus claims neither named by a core mutant nor listed as derived
    (#205): a law nothing can break in the gate proves nothing."""
    claims = set(re.findall(r"``(Calculus\.[\w.]+)", (PROOFS / "Audit.lean").read_text()))
    named = {name for m in CORE_MUTANTS for name in m.fails}
    stray = sorted(set(DERIVED) & named) + sorted(set(DERIVED) - claims)
    return stray + sorted(claims - named - set(DERIVED))


def foreign_imports() -> list[str]:
    """An import under proofs/Calculus that is not `Calculus.*` (#205)."""
    bad = []
    for path in sorted([PROOFS / "Calculus.lean", *CALCULUS.rglob("*.lean")]):
        for line in path.read_text().splitlines():
            if line.startswith("import ") and not line.split()[1].startswith("Calculus."):
                bad.append(f"{path.relative_to(PROOFS)}: {line}")
    return bad


def unclaimed() -> list[str]:
    """Theorems a core mutant names that the axiom audit does not require."""
    claims = set(re.findall(r"``([\w.]+)", (PROOFS / "Audit.lean").read_text()))
    return sorted({name for m in CORE_MUTANTS for name in m.fails} - claims)


def bad_sites() -> list[str]:
    """Each core mutant whose site does not occur exactly once in its
    calculus file, and each name used twice."""
    bad = []
    seen: set[str] = set()
    for m in CORE_MUTANTS:
        if m.name in seen:
            bad.append(f"{m.name}: the name is used by two mutants")
        seen.add(m.name)
    for core in CORE_MUTANTS:
        source = CALCULUS / core.file
        count = source.read_text().count(core.before) if source.is_file() else 0
        if count != 1:
            bad.append(f"FAIL core {core.name}: mutation site does not match exactly once ({count} matches)")
    return bad


# What every core mutant's calibration reads besides its own entry and cone
# (#390): the Lake pins, the gate script, and this file outside CORE_MUTANTS
# and DERIVED (DERIVED feeds only the static checks, which run on every gate run).
SHARED_INPUTS = ("proofs/lakefile.toml", "proofs/lean-toolchain", "proofs/lake-manifest.json",
                 "proofs/gate.sh")


def entries(source: str) -> dict[str, tuple]:
    """CORE_MUTANTS of a version of this file, by name, read without running it."""
    out: dict[str, tuple] = {}
    for node in ast.parse(source).body:
        if isinstance(node, ast.Assign) and any(getattr(t, "id", None) == "CORE_MUTANTS" for t in node.targets):
            for call in node.value.elts:
                fields = tuple(ast.literal_eval(a) for a in call.args)
                out[fields[0]] = fields[1:]
    return out


def rest(source: str) -> str:
    """A version of this file without its CORE_MUTANTS and DERIVED assignments."""
    lines = source.splitlines(keepends=True)
    for node in reversed(ast.parse(source).body):
        if isinstance(node, ast.Assign) and any(getattr(t, "id", None) in ("CORE_MUTANTS", "DERIVED")
                                                for t in node.targets):
            del lines[node.lineno - 1:node.end_lineno]
    return "".join(lines)


def stale(old: dict[str, str], new: dict[str, str]) -> list[str] | None:
    """The core mutants whose verdict may differ between two trees (#390), or
    None when all of them may. A tree maps `laws/core_mutants.py`, every
    SHARED_INPUTS path and every calculus file (`proofs/Calculus.lean`,
    `proofs/Calculus/*.lean`) to its text; a missing path is absent.

    A core mutant builds `lake build Calculus` against its mutated file, from
    the passing build: Lake rebuilds that file and the calculus files that
    import it, and the verdict is that exactly the named theorems fail. So it
    reads its entry and the import cone of its file over the calculus (the
    importers, the file, and everything they import: tauten's rule for kernel
    mutants, replayed by scripts/mutant_cones.py), besides what all read."""
    if any(old.get(p) != new.get(p) for p in SHARED_INPUTS):
        return None
    path = "laws/core_mutants.py"
    if path not in old or path not in new or rest(old[path]) != rest(new[path]):
        return None
    before, after = entries(old[path]), entries(new[path])

    def calculus(tree: dict[str, str]) -> tuple[dict[str, str], _ImportGraph]:
        files = {p.removeprefix("proofs/"): t for p, t in tree.items()
                 if p == "proofs/Calculus.lean" or p.startswith("proofs/Calculus/")}
        return files, _ImportGraph(files, ["Calculus.lean"])

    (fo, go), (fn, gn) = calculus(old), calculus(new)
    out = []
    for name, entry in after.items():
        file = f"Calculus/{entry[0]}"
        co, cn = go.cone([file]), gn.cone([file])
        if (before.get(name) != entry or co is None or cn is None or co != cn
                or any(fo.get(p) != fn.get(p) for p in cn)):
            out.append(name)
    return out


def tree_at(commit: str | None) -> dict[str, str]:
    """The paths `stale` reads, at `commit` (None: the working tree)."""
    if commit is None:
        paths = ["laws/core_mutants.py", *SHARED_INPUTS, "proofs/Calculus.lean",
                 *(p.relative_to(ROOT).as_posix() for p in CALCULUS.rglob("*.lean"))]
        return {p: (ROOT / p).read_text() for p in paths if (ROOT / p).is_file()}

    def git(*args: str) -> subprocess.CompletedProcess:
        return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=False)

    listed = git("ls-tree", "-r", "--name-only", commit, "--", "laws/core_mutants.py", *SHARED_INPUTS,
                 "proofs/Calculus.lean", "proofs/Calculus")
    if listed.returncode != 0:
        raise SystemExit(f"core_mutants: cannot read {commit}: {listed.stderr.strip()}")
    return {path: git("show", f"{commit}:{path}").stdout for path in listed.stdout.split()}


def stale_since(commit: str) -> str:
    """`all`, `none` or the comma-separated core mutants to calibrate on a ship
    run whose proof record was made at `commit` (WRITFOLD_CORE_MUTANTS)."""
    names = stale(tree_at(commit), tree_at(None))
    return "all" if names is None else ",".join(names) or "none"


def self_test() -> None:
    def source(*mutants: str, extra: str = "") -> str:
        return ("x = 1\nCORE_MUTANTS = (\n" + "".join(mutants) + ")\n" + extra
                + "DERIVED = {\n    'a': 'b',\n}\n")
    a = "    CoreMutant('a', 'Word.lean', 'w', 'x', ('T.a',)),\n"
    b = "    CoreMutant('b', 'Site.lean', 's', 't', ('T.b',)),\n"
    c = "    CoreMutant('c', 'Life.lean', 'l', 'm', ('T.c',)),\n"
    base = {
        "laws/core_mutants.py": source(a, b, c),
        "proofs/gate.sh": "gate\n",
        "proofs/Calculus.lean": "import Calculus.Word\nimport Calculus.Site\nimport Calculus.Life\n",
        "proofs/Calculus/Word.lean": "def w := 1\n",
        "proofs/Calculus/Site.lean": "import Calculus.Word\ndef s := 1\n",
        "proofs/Calculus/Life.lean": "import Calculus.Word\ndef l := 1\n",
    }
    assert stale(base, dict(base)) == [], "nothing changed"
    # Word's cone holds every file that imports it; Site's does not hold Life
    edited = dict(base, **{"proofs/Calculus/Life.lean": "import Calculus.Word\ndef l := 2\n"})
    assert stale(base, edited) == ["a", "c"], stale(base, edited)
    entry = dict(base, **{"laws/core_mutants.py": source(a, b.replace("'t'", "'u'"), c)})
    assert stale(base, entry) == ["b"], stale(base, entry)
    d = "    CoreMutant('d', 'Site.lean', 's', 'v', ()),\n"
    added = dict(base, **{"laws/core_mutants.py": source(a, b, c, d)})
    assert stale(base, added) == ["d"], stale(base, added)
    derived = dict(base, **{"laws/core_mutants.py": source(a, b, c).replace("'b',\n}", "'c',\n}")})
    assert stale(base, derived) == [], "DERIVED feeds only the static checks"
    # a new calculus file importing Site widens Site's and Word's cones
    gated = dict(base, **{"proofs/Calculus/Gated.lean": "import Calculus.Site\ndef g := 1\n",
                          "proofs/Calculus.lean": base["proofs/Calculus.lean"] + "import Calculus.Gated\n"})
    assert stale(base, gated) == ["a", "b"], stale(base, gated)
    assert stale(base, dict(base, **{"proofs/gate.sh": "other\n"})) is None
    assert stale(base, dict(base, **{"laws/core_mutants.py": source(a, b, c, extra="y = 2\n")})) is None
    assert stale({k: v for k, v in base.items() if k != "laws/core_mutants.py"}, base) is None
    print("core_mutants: self-test ok")


def main() -> None:
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    if sys.argv[1:2] == ["--stale"] and len(sys.argv) == 3:
        print(stale_since(sys.argv[2]))
        return
    if missing := unclaimed():
        raise SystemExit(f"FAIL: theorems named by core mutants are not audited claims: {missing}")
    if bad := foreign_imports():
        raise SystemExit(f"FAIL: proofs/Calculus imports outside the calculus: {bad}")
    if missing := unnamed_laws():
        raise SystemExit(f"FAIL: calculus claims no core mutant names: {missing}")
    only_sites, selected = selection(sys.argv[1:])
    if bad := bad_sites():
        for line in bad:
            print(line, flush=True)
        raise SystemExit(f"FAIL: {len(bad)} core mutant site(s) do not match exactly once")
    if only_sites:
        print(f"CORE_MUTANT_SITES ok ({len(CORE_MUTANTS)})", flush=True)
        return
    mutants = [m for m in CORE_MUTANTS if selected is None or m.name in selected]
    if selected and len(mutants) != len(selected):
        raise SystemExit(f"unknown core mutant(s): {sorted(selected - {m.name for m in mutants})}")

    def one(mutant: CoreMutant) -> None:
        with tempfile.TemporaryDirectory(prefix=f"core-{mutant.name}-") as directory:
            calibrate_core(mutant, Path(directory))

    # Every one runs even after a failure; each worker on its own CPU set.
    failed, _ = calibrate_all(mutants, lambda m: f"core {m.name}", one)
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} core mutant(s) not calibrated: {failed}")
    print(f"CORE_CALIBRATIONS={len(mutants)}", flush=True)


if __name__ == "__main__":
    main()
