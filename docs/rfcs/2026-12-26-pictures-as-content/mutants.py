#!/usr/bin/env python3
"""Mutants of the draft laws: each changes one definition in a copy of
Picture.lean and must be refused by Lean, at the laws it names.

    python3 mutants.py            # LEAN=lean by default

Prints one line a mutant and exits 1 when one survives or misses a law it
names. A mutant counts as killed at a law only when Lean reports an error
inside that theorem; `instance` means a ground case of the Instances
section failed too, so the definition itself changed and not only a proof
script. Nothing is written beside the draft: the copies go to a temporary
folder.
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

# (name, before, after, the laws that must fail). `before` occurs once.
MUTANTS = [
    ("carry-unstated", "  | .turn, .unstated, .held => .words .model", "  | .turn, .unstated, .held => .bytes",
     ["carry_bytes_iff", "unstated_is_no"]),
    ("carry-no", "  | .turn, .no, .held => .words .model", "  | .turn, .no, .held => .bytes",
     ["carry_bytes_iff"]),
    ("carry-left-returns", "  | .turn, .yes, .left w => .words w", "  | .turn, .yes, .left w => .bytes",
     ["carry_bytes_iff", "left_stays_words"]),
    ("carry-summary", "  | .summary, .yes, .held => .words .summary", "  | .summary, .yes, .held => .bytes",
     ["carry_bytes_iff", "summary_never_bytes"]),
    ("admit-any-model", "  if t ≠ .yes then .pathOnly", "  if t = .no then .pathOnly",
     ["stored_within", "unstated_stores_nothing"]),
    ("admit-no-pixels", "L.side < w ∨ L.side < h ∨ L.pixels < w * h then", "L.side < w ∨ L.side < h then",
     ["stored_within"]),
    ("admit-store-late", "L.store < stored + bytes then", "L.store < stored then",
     ["stored_within"]),
    ("admit-zero-size", "      if w = 0 ∨ h = 0 then", "      if w = 0 ∧ h = 0 then",
     ["stored_within"]),
    ("admit-large-late", "  else if L.bytes < bytes then", "  else if L.bytes + 1 < bytes then",
     ["stored_within"]),
    # A picture that failed and is read again is taken again, without end.
    ("admit-no-bar", "  else if L.bar ≤ failures then .refuse .barred", "  else if false then .refuse .barred",
     ["stored_within", "barred_never_stored"]),
    ("admit-bar-late", "  else if L.bar ≤ failures then", "  else if L.bar < failures then",
     ["stored_within", "barred_never_stored"]),
    # More new pictures than a request may bring: some leave unseen.
    ("admit-no-door", "      else if L.fresh ≤ fresh then .refuse .crowded", "      else if false then .refuse .crowded",
     ["stored_within", "crowded_never_stored"]),
    ("after-other-stays", "    | .refused => .leave\n    | .other => .leave", "    | .refused => .leave\n    | .other => .stay",
     ["unaccepted_leaves", "leave_iff"]),
    ("after-blames-accepted", "  if accepted then .stay\n  else match f with", "  if false then .stay\n  else match f with",
     ["accepted_stays", "leave_iff", "second_failure_leaves_none"]),
    # A wrong key after a change of model takes every picture out.
    ("after-unjudged-leaves", "    | .unjudged => .stay", "    | .unjudged => .leave",
     ["unjudged_stays", "leave_iff"]),
    ("after-stopped-leaves", "    | .stopped => .stay", "    | .stopped => .leave",
     ["unjudged_stays", "leave_iff"]),
    ("again-always", "  | .refused => decide (0 < left)\n  | .other => false", "  | .refused => true\n  | .other => false",
     ["again_needs_a_leave", "again_at_most_once"]),
    ("again-other", "  | .refused => decide (0 < left)\n  | .other => false", "  | .refused => decide (0 < left)\n  | .other => decide (0 < left)",
     ["again_needs_a_leave"]),
    ("again-unjudged", "  | .unjudged => false\n  | .stopped => false\n  | .refused => decide (0 < left)",
     "  | .unjudged => decide (0 < left)\n  | .stopped => false\n  | .refused => decide (0 < left)",
     ["again_needs_a_leave"]),
    # A resume sends again what a request of unknown end carried.
    ("resumed-trusts-sent", "  else if sent && !closed then .leave", "  else if false then .leave",
     ["uncertain_leaves", "resumed_leave_iff"]),
    ("resumed-blames-closed", "  else if sent && !closed then .leave", "  else if sent then .leave",
     ["resumed_leave_iff"]),
    ("resumed-blames-accepted", "  if accepted then .stay\n  else if sent", "  if false then .stay\n  else if sent",
     ["resumed_leave_iff"]),
    ("shed-one-by-one", "  if carried ≤ most then 0 else carried - few", "  if carried ≤ most then 0 else carried - most",
     ["shed_leaves_few"]),
    ("shed-late", "  if carried ≤ most then 0 else", "  if carried ≤ most + 1 then 0 else",
     ["shed_fits"]),
    ("shed-all", "  if carried ≤ most then 0 else carried - few", "  if carried ≤ most then 0 else carried",
     ["shed_leaves_few", "fresh_survive"]),
    ("weight-counts-left", "(if p.held then p.tokens else 0) + weight ps", "p.tokens + weight ps",
     ["left_weighs_nothing"]),
    ("weight-forgets-held", "(if p.held then p.tokens else 0) + weight ps", "(if p.held then 0 else p.tokens) + weight ps",
     ["size_counts_held"]),
    ("size-in-tokens", "text + 4 * weight ps", "text + weight ps",
     ["size_counts_held"]),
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
    source = (HERE / "Picture.lean").read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp) / "Picture.lean"
        if failed(source, copy):
            print("MUTANTS the draft itself does not check")
            return 1
        for name, before, after, laws in MUTANTS:
            if source.count(before) != 1:
                print(f"{name}: its text occurs {source.count(before)} times")
                bad += 1
                continue
            got = failed(source.replace(before, after), copy)
            missed = [law for law in laws if law not in got]
            ground = "instance" in got
            state = "killed" if got and not missed and ground else "SURVIVED"
            bad += state != "killed"
            shown = ", ".join(sorted(got - {"-", "instance"})) or "nothing"
            print(f"{state:8} {name}: {shown}{'; instance' if ground else ''}"
                  + (f"; missed {missed}" if missed else ""))
    print(f"MUTANTS {'ok' if not bad else 'FAILED'}: {len(MUTANTS) - bad} of {len(MUTANTS)} killed")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
