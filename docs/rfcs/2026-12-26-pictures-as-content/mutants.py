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
    ("witness-look-recorded",
     "  | .search _ => false\n  | .look => false\n\n/-- Whether a result is something",
     "  | .search _ => false\n  | .look => recorded\n\n/-- Whether a result is something",
     ["look_never_saw", "witness_needs_text", "whole_needs_whole_text"]),
    ("licence-look",
     "  | .search _ => false\n  | .look => false\n\n/-- A look never meets",
     "  | .search _ => false\n  | .look => true\n\n/-- A look never meets",
     ["look_licenses_no_edit", "licence_needs_text"]),
    ("licence-unknown", "  | .text .unknown => false", "  | .text .unknown => true",
     ["licence_needs_text"]),
    ("carry-unstated", "  | .unstated, .held => .words .model", "  | .unstated, .held => .bytes",
     ["carry_bytes_iff", "unstated_is_no"]),
    ("carry-no", "  | .no, .held => .words .model", "  | .no, .held => .bytes",
     ["carry_bytes_iff"]),
    ("carry-left-returns", "  | .yes, .left w => .words w", "  | .yes, .left w => .bytes",
     ["carry_bytes_iff", "left_stays_words"]),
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
    ("after-other-stays", "    | .refused => .leave\n    | .other => .leave", "    | .refused => .leave\n    | .other => .stay",
     ["unaccepted_leaves", "leave_iff"]),
    ("after-blames-accepted", "  if accepted then .stay", "  if false then .stay",
     ["accepted_stays", "leave_iff", "second_failure_leaves_none"]),
    ("again-always", "  | .refused => decide (0 < left)\n  | .other => false", "  | .refused => true\n  | .other => false",
     ["again_needs_a_leave", "again_at_most_once"]),
    ("again-other", "  | .refused => decide (0 < left)\n  | .other => false", "  | .refused => decide (0 < left)\n  | .other => decide (0 < left)",
     ["again_needs_a_leave"]),
    ("shed-one-by-one", "then 0 else dropTo low few l", "then 0 else dropTo cap most l",
     ["shed_leaves_room"]),
    ("shed-ignores-count", "  if total l ≤ cap ∧ l.length ≤ most then 0 else", "  if total l ≤ cap then 0 else",
     ["shed_fits"]),
    ("drop-ignores-count", "    if total (x :: xs) ≤ low ∧ (x :: xs).length ≤ few then 0", "    if total (x :: xs) ≤ low then 0",
     ["dropTo_fits"]),
    ("drop-too-many", "    else 1 + dropTo low few xs", "    else 2 + dropTo low few xs",
     ["dropTo_le", "dropTo_least"]),
    ("weight-counts-left", "(if p.held then p.tokens else 0) + weight ps", "p.tokens + weight ps",
     ["left_weighs_nothing"]),
    ("weight-forgets-held", "(if p.held then p.tokens else 0) + weight ps", "(if p.held then 0 else p.tokens) + weight ps",
     ["size_counts_held"]),
    ("size-in-tokens", "text + 4 * weight ps", "text + weight ps",
     ["size_counts_held"]),
    ("due-forgets-pending", "def due (context limit : Nat) : Bool := 0 < limit && limit ≤ context",
     "def due (context limit : Nat) : Bool := 0 < limit && limit ≤ context - 5",
     ["pending_counts"]),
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
