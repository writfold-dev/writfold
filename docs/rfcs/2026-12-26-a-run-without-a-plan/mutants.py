#!/usr/bin/env python3
"""Mutants of the draft laws: each changes one definition in a copy of
PlanSet.lean and must be refused by Lean, at the laws it names.

    python3 mutants.py            # run where `lake env lean` works: the proof image

Prints one line a mutant and exits 1 when one survives or misses a law it
names. A mutant counts as killed at a law only when Lean reports an error
inside that theorem; `instance` means a ground case of the Instances
section failed too, so the definition itself changed and not only a proof
script. Nothing is written beside the draft: the copies go to a temporary
folder (TMPDIR). The draft imports the proof project, so Lean runs in
`proofs/` (LEAN="lake env lean" by default) after `lake build
Writfold.Guard`.
"""
from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROOFS = HERE.parents[2] / "proofs"
LEAN = os.environ.get("LEAN", "lake env lean").split()
DRAFT = "PlanSet.lean"

# (name, before, after, the laws that must fail). `before` occurs once.
MUTANTS = [
    # By the name alone: bytes handed to the verb under a wanted name are the plan.
    ("given-names", "  decide (s.origin = .project) && !s.required && want.contains s.template",
     "  !s.required && want.contains s.template",
     ["holds_met_iff", "instance"]),
    # A template that comes with every plan names the plan.
    ("required-names", "  decide (s.origin = .project) && !s.required && want.contains s.template",
     "  decide (s.origin = .project) && want.contains s.template",
     ["holds_met_iff", "instance"]),
    # Any template of the project is the plan asked for: a skill's own, too.
    ("any-template-names", "  decide (s.origin = .project) && !s.required && want.contains s.template",
     "  decide (s.origin = .project) && !s.required",
     ["holds_met_iff", "instance"]),
    # The snapshot is not read: a record under the right name is enough.
    ("snapshot-unread", "  else if names want s then (if s.snapshot then .Met else .Unknown)",
     "  else if names want s then .Met",
     ["holds_met_iff", "holds_unknown_iff", "instance"]),
    # A snapshot of other bytes is quietly not the plan: the doubt is lost.
    ("other-bytes-is-unmet", "  else if names want s then (if s.snapshot then .Met else .Unknown)",
     "  else if names want s then (if s.snapshot then .Met else .Unmet)",
     ["holds_unknown_iff", "instance"]),
    # A record that did not read is quietly no plan: coverage from a listing.
    ("unread-is-unmet", "  if !s.reads then .Unknown", "  if !s.reads then .Unmet",
     ["holds_unknown_iff", "instance"]),
    # A record that did not read is taken for the plan.
    ("unread-is-witness", "  if !s.reads then .Unknown", "  if !s.reads then .Met",
     ["holds_met_iff", "holds_unknown_iff", "instance"]),
    # One doubt hides a witness.
    ("doubt-outranks-witness",
     "  if fs.any isMet then .Met else if fs.any isUnknown then .Unknown else .Unmet",
     "  if fs.any isUnknown then .Unknown else if fs.any isMet then .Met else .Unmet",
     ["plan_set_met_iff", "instance"]),
    # A doubt is dropped.
    ("doubt-is-unmet",
     "  if fs.any isMet then .Met else if fs.any isUnknown then .Unknown else .Unmet",
     "  if fs.any isMet then .Met else .Unmet",
     ["plan_set_unknown_iff", "instance"]),
    # Every splice must be a witness: a run with none is set.
    ("all-must-witness",
     "  if fs.any isMet then .Met else if fs.any isUnknown then .Unknown else .Unmet",
     "  if fs.all isMet then .Met else if fs.any isUnknown then .Unknown else .Unmet",
     ["plan_set_met_iff", "instance"]),
    # No current run, and the word is met.
    ("no-run-is-set", "  | .No => .Unmet", "  | .No => .Met",
     ["plan_set_met_iff", "no_run_never_set", "instance"]),
    # A plan folder that could not be listed is taken as set.
    ("unlisted-is-set", "  | .Failed => .Unknown", "  | .Failed => .Met",
     ["plan_set_met_iff", "plan_set_unknown_iff", "unlisted_is_unknown", "instance"]),
    # A plan folder that could not be listed is quietly not set.
    ("unlisted-is-unmet", "  | .Failed => .Unknown", "  | .Failed => .Unmet",
     ["plan_set_unknown_iff", "unlisted_is_unknown", "instance"]),
    # `step.met` is told of a plan only when every record read.
    ("planned-by-all", "Bool := ss.any (·.reads)", "Bool := ss.all (·.reads)",
     ["set_is_planned", "instance"]),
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
    run = subprocess.run([*LEAN, str(path)], capture_output=True, text=True, cwd=PROOFS)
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
