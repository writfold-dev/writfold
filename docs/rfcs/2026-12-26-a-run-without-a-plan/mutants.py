#!/usr/bin/env python3
"""Mutants of the draft laws: each changes one definition in a copy of
PlanSet.lean and must be refused by Lean, at the laws it names.

    python3 mutants.py            # LEAN=lean by default

Prints one line a mutant and exits 1 when one survives or misses a law it
names. A mutant counts as killed at a law only when Lean reports an error
inside that theorem; `instance` means a ground case of the Instances
section failed too, so the definition itself changed and not only a proof
script. Nothing is written beside the draft: the copies go to a temporary
folder (TMPDIR). The form is that of 2026-12-26-crawl-border/mutants.py.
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
DRAFT = "PlanSet.lean"

# (name, before, after, the laws that must fail). `before` occurs once.
MUTANTS = [
    # A run without a plan meets `plan.set`: the word says nothing.
    ("unplanned-is-set", "  | .read => if planned && named then .met else .unmet",
     "  | .read => if named then .met else .unmet",
     ["plan_set_met_iff", "no_plan_never_set", "pair_needs_a_plan", "instance"]),
    # The template asked for is not looked at.
    ("template-ignored", "  | .read => if planned && named then .met else .unmet",
     "  | .read => if planned then .met else .unmet",
     ["plan_set_met_iff", "instance"]),
    # A plan that did not read is taken as set.
    ("unread-is-set", "  | .failed => .unknown  -- the plan did not read", "  | .failed => .met",
     ["plan_set_met_iff", "unread_plan_never_set", "unread_never_admits", "instance"]),
    # A plan that did not read is quietly not set: the doubt is lost.
    ("unread-is-unmet", "  | .failed => .unknown  -- the plan did not read", "  | .failed => .unmet",
     ["unread_plan_never_set", "instance"]),
    # No current run, and the word is met.
    ("no-run-is-set", "  | .no => .unmet      -- no current run", "  | .no => .met",
     ["plan_set_met_iff", "no_run_never_set", "instance"]),
    # An unknown admits.
    ("unknown-admits", "def admits (f : Fact) : Bool := decide (f = .met)",
     "def admits (f : Fact) : Bool := decide (f ≠ .unmet)",
     ["unread_never_admits", "instance"]),
    # Only the newest record says whether there is a plan: a done after a splice unsets it.
    ("planned-by-all", "def planned (es : List Event) : Bool := es.any isSplice",
     "def planned (es : List Event) : Bool := es.all isSplice",
     ["plan_set_monotone", "instance"]),
    # Any splice of the template counts, at the root or under a step.
    ("named-by-any-splice", "es.any (fun e => decide (e = .splice true t))",
     "es.any (fun e => decide (e = .splice true t) || decide (e = .splice false t))",
     ["named_iff", "instance"]),
    # A done record is taken for a plan.
    ("done-is-a-plan", "  | .splice _ _ => true\n  | _ => false", "  | .splice _ _ => true\n  | _ => true",
     ["planned_iff", "instance"]),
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
    run = subprocess.run([*LEAN, path.name], capture_output=True, text=True, cwd=path.parent)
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
    source = (HERE / DRAFT).read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp) / DRAFT
        if failed(source, copy):
            print("MUTANTS the draft itself does not check")
            return 1
        for name, before, after, laws in MUTANTS:
            if source.count(before) != 1:
                print(f"{name}: its text occurs {source.count(before)} times")
                bad += 1
                continue
            at = failed(source.replace(before, after), copy)
            missed = [law for law in laws if law not in at]
            if not at:
                print(f"{name}: SURVIVED")
                bad += 1
            elif missed:
                print(f"{name}: killed at {sorted(at)}, but not at {missed}")
                bad += 1
            else:
                print(f"{name}: killed at {sorted(at)}")
    print(f"MUTANTS {len(MUTANTS) - bad} of {len(MUTANTS)} killed at the laws they name")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
