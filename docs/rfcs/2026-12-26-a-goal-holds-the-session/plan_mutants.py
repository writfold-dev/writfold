#!/usr/bin/env python3
"""Mutants of the draft laws of a goal over the plan: each changes one
definition in a copy of GoalPlan.lean and must be refused by Lean, at the
laws it names and at a ground case.

    python3 plan_mutants.py       # LEAN=lean by default

Prints one line a mutant and exits 1 when one survives, misses a law it
names, or fails no ground case of the Instances section (`instance`): the
definition itself must have changed, not only a proof script. Nothing is
written beside the draft: the copies go to a temporary folder.
"""
from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
LEAN = os.environ.get("LEAN", "lean").split()

PASSED = "def isPassed (s : Step) : Bool :=\n  match s.close with\n  | .passed => true\n  | .open => false\n"

# (name, before, after, the laws that must fail). `before` occurs once.
MUTANTS = [
    ("skip-counts", PASSED + "  | .attested => false\n  | .waived => false\n  | .skipped => false",
     PASSED + "  | .attested => false\n  | .waived => false\n  | .skipped => true",
     ["passed_close"]),
    ("statement-counts", PASSED + "  | .attested => false", PASSED + "  | .attested => true",
     ["passed_close"]),
    ("waiver-counts", PASSED + "  | .attested => false\n  | .waived => false",
     PASSED + "  | .attested => false\n  | .waived => true",
     ["passed_close"]),
    ("closed-is-enough", "      else if p.repinned || !p.steps.all (good s) then .exceptions",
     "      else if p.repinned then .exceptions",
     ["complete_iff"]),
    ("word-closes-a-later-step", "def good (s : Snap) (st : Step) : Bool := isPassed st && covered s st",
     "def good (s : Snap) (st : Step) : Bool := isPassed st",
     ["good_covered"]),
    ("any-step-is-covered", "def covered (s : Snap) (st : Step) : Bool := st.gated || decide (st.id ∈ s.bare)",
     "def covered (s : Snap) (st : Step) : Bool := st.gated || decide (st.id ∈ s.ids)",
     ["good_covered"]),
    ("box-names-open-steps-only",
     "def named (p : Plan) : List Nat := (p.steps.filter (fun st => !st.gated)).map (·.id)",
     "def named (p : Plan) : List Nat := (p.steps.filter (fun st => !st.gated && isOpen st)).map (·.id)",
     ["named_is_every_bare"]),
    ("approval-forgets-what-it-named",
     "def snap (p : Plan) : Snap := ⟨p.run, ids p, (p.steps.filter isOpen).length, named p⟩",
     "def snap (p : Plan) : Snap := ⟨p.run, ids p, (p.steps.filter isOpen).length, []⟩",
     ["approval_covers_its_plan"]),
    ("statement-meets-a-gate", "  | .satisfied => true\n  | .open => false\n  | .stale => false\n  | .failed => false\n  | .unknown => false\n  | .attested => false",
     "  | .satisfied => true\n  | .open => false\n  | .stale => false\n  | .failed => false\n  | .unknown => false\n  | .attested => true",
     ["passes_satisfied"]),
    ("waiver-meets-a-gate", "  | .attested => false\n  | .waived => false\n  | .undefined => false\n\n/-- A gate that could not",
     "  | .attested => false\n  | .waived => true\n  | .undefined => false\n\n/-- A gate that could not",
     ["passes_satisfied"]),
    ("no-gate-meets", "  if l.isEmpty then .unknown\n  else if l.all passes then .met", "  if l.all passes then .met",
     ["gates_met_iff"]),
    ("one-pass-is-enough", "  else if l.all passes then .met", "  else if l.any passes then .met",
     ["gates_met_iff"]),
    ("snapshot-forgotten", "  else if !kept s p then .changed", "  else if false then .changed",
     ["complete_iff", "claim_needs_closed"]),
    ("any-run", "  else if p.run ≠ s.run then .unknown", "  else if false then .unknown",
     ["complete_iff", "other_run_never"]),
    ("unread-passes", "def verdict (s : Snap) (p : Plan) : Verdict :=\n  if !p.read then .unknown",
     "def verdict (s : Snap) (p : Plan) : Verdict :=\n  if false then .unknown",
     ["complete_iff", "unread_never"]),
    ("stale-passes", "      else if p.stale then .stale", "      else if false then .stale",
     ["complete_iff"]),
    ("moved-passes", "      else if p.moved then .moved", "      else if false then .moved",
     ["complete_iff"]),
    ("repinned-passes", "      else if p.repinned || !p.steps.all (good s) then .exceptions",
     "      else if !p.steps.all (good s) then .exceptions",
     ["complete_iff"]),
    ("required-ignored", "      if !p.required then .missing", "      if false then .missing",
     ["complete_iff", "claim_needs_closed"]),
    ("only-approved-steps-owed", "  else match current p.steps with\n    | some st => .owed st.id",
     "  else match current (p.steps.filter (fun st => decide (st.id ∈ s.ids))) with\n    | some st => .owed st.id",
     ["added_is_owed"]),
    ("exceptions-met", "  | .exceptions => .unmet", "  | .exceptions => .met",
     ["met_iff_complete", "exceptions_only_by_word"]),
    ("changed-met", "  | .changed => .unknown", "  | .changed => .met",
     ["met_iff_complete"]),
    ("reached-without-an-open-step",
     "  decide (fact (verdict s p) = .met) && decide (0 < s.opens)",
     "  decide (fact (verdict s p) = .met)",
     ["reached_iff"]),
    ("claim-while-open", "  | .owed _ => false\n  | .missing => false", "  | .owed _ => true\n  | .missing => false",
     ["claim_needs_closed"]),
    ("claim-on-another-plan", "  | .changed => false\n  | .owed _ => false", "  | .changed => true\n  | .owed _ => false",
     ["claim_needs_closed"]),
    ("offer-with-no-check", "  else if !p.steps.any (fun s => isOpen s && s.gated) then .noCheck",
     "  else if false then .noCheck",
     ["offered_has_open_check"]),
    ("offer-on-a-closed-run", "  else if p.ended then .runClosed", "  else if false then .runClosed",
     ["offered_has_open_check"]),
    ("host-named-anyway", "  else .plan (!p.repinned && p.steps.all (fun s => isOpen s || isPassed s))",
     "  else .plan true",
     ["by_host_only_if_possible"]),
    ("box-approved-unseen", "def approve (shown now : Nat) : Bool := decide (shown = now)",
     "def approve (shown now : Nat) : Bool := true",
     ["box_is_true"]),
    ("place-one-short", "  | s :: rest => if isOpen s then 0 else lead rest + 1",
     "  | s :: rest => if isOpen s then 0 else lead rest",
     ["lead_at"]),
    ("place-names-the-count", "  | some st => some (lead p.steps + 1, p.steps.length, st.id)",
     "  | some st => some (lead p.steps + 1, p.steps.length, p.steps.length)",
     ["told_is_current"]),
]


def owners(text: str) -> list[tuple[int, str]]:
    """Each declaration's first line and name, in order."""
    out = []
    for number, line in enumerate(text.splitlines(), 1):
        m = re.match(r"theorem (\w+)", line)
        if m:
            out.append((number, m.group(1)))
        elif re.match(r"(example|def|inductive|structure|section|end)\b", line):
            out.append((number, "instance" if line.startswith("example") else "-"))
    return out


def failed(text: str, path: Path) -> set[str]:
    path.write_text(text, encoding="utf-8")
    run = subprocess.run([*LEAN, str(path)], capture_output=True, text=True)
    if run.returncode == 0:
        return set()
    decls = owners(text)
    names = set()
    for m in re.finditer(r":(\d+):\d+: error", run.stdout + run.stderr):
        line = int(m.group(1))
        name = "-"
        for start, decl in decls:
            if start <= line:
                name = decl
        names.add(name)
    return names or {"-"}


def main() -> int:
    source = (HERE / "GoalPlan.lean").read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        for name, before, after, laws in MUTANTS:
            if source.count(before) != 1:
                print(f"FAIL {name}: the text to change occurs {source.count(before)} times")
                bad = 1
                continue
            hit = failed(source.replace(before, after), Path(tmp) / "GoalPlan.lean")
            missed = [law for law in laws if law not in hit]
            if not hit:
                print(f"FAIL {name}: survived")
                bad = 1
            elif missed or "instance" not in hit:
                what = ", ".join(missed + ([] if "instance" in hit else ["a ground case"]))
                print(f"FAIL {name}: not refused at {what} (refused at {', '.join(sorted(hit))})")
                bad = 1
            else:
                print(f"ok   {name}: refused at {', '.join(sorted(hit))}")
    print(f"MUTANTS {'FAILED' if bad else 'ok'}: {len(MUTANTS)} mutants")
    return bad


if __name__ == "__main__":
    sys.exit(main())
