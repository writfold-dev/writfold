#!/usr/bin/env python3
"""Mutants of the draft laws: each changes one definition in a copy of
Author.lean and must be refused by Lean, at the laws it names.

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
DRAFT = "Author.lean"

# (name, before, after, the laws that must fail). `before` occurs once.
MUTANTS = [
    # Nobody vouches, and the record is the operator's.
    ("none-is-operator", "  | .none => .unwitnessed", "  | .none => .operator",
     ["no_witness_never_operator", "none_is_unwitnessed", "instance"]),
    # A harness's own call for a model is the operator's.
    ("harness-is-operator", "  | .harness => .model", "  | .harness => .operator",
     ["no_witness_never_operator", "marker_is_a_model", "instance"]),
    # A session's marker proves nothing, so a model inside it is unwitnessed.
    ("marker-is-unwitnessed", "  | .marker => .model", "  | .marker => .unwitnessed",
     ["marker_is_a_model", "none_is_unwitnessed", "instance"]),
    # An answer is not enough to be the operator.
    ("answer-is-unwitnessed", "  | .answer => .operator", "  | .answer => .unwitnessed",
     ["no_witness_never_operator", "instance"]),
    # By default a model's word sets an obligation aside: today's behaviour.
    ("default-takes-a-model", "  | .setsAside => ⟨false, true, true⟩", "  | .setsAside => ⟨true, true, true⟩",
     ["default_model_sets_nothing_aside", "model_waiver_is_owed", "instance"]),
    # By default an unwitnessed word sets nothing aside: no way to waive under hooks.
    ("default-refuses-unwitnessed", "  | .setsAside => ⟨false, true, true⟩", "  | .setsAside => ⟨false, true, false⟩",
     ["default_keeps_today_for_a_person", "person_waiver_stands", "instance"]),
    # `takes` ignores the policy for a model.
    ("takes-ignores-policy", "  | .model => t.model", "  | .model => true",
     ["takes_reads_policy", "default_model_sets_nothing_aside", "instance"]),
    # A waiver that is not taken counts all the same.
    ("untaken-waiver-stands", "  | .waived => if takes a t then .waived else before", "  | .waived => .waived",
     ["untaken_falls_back", "model_waiver_is_owed", "instance"]),
    # A statement that is not taken becomes a waiver: the author adds a pass.
    ("untaken-statement-waives", "  | .attested => if takes a t then .attested else before",
     "  | .attested => if takes a t then .attested else .waived",
     ["untaken_falls_back", "author_adds_no_pass", "instance"]),
    # The author changes what a check said.
    ("check-moved", "  | .checked st => .checked st", "  | .checked _ => before",
     ["check_unmoved", "taken_stands", "instance"]),
    # A skip closes its step whoever filed it: today's behaviour.
    ("skip-by-anyone", "  skipped (recorded && takes a t) locked", "  skipped recorded locked",
     ["untaken_skip_closes_nothing", "instance"]),
    # A taken author's skip closes a locked step.
    ("author-unlocks", "  skipped (recorded && takes a t) locked", "  recorded && takes a t",
     ["author_closes_no_step", "instance"]),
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
