#!/usr/bin/env python3
"""Planted mistakes for Compose.lean: each changes one definition or drops
one premise in a copy and must be refused by Lean at the laws it names.

    python3 mutants.py            # LEAN=lean by default; check.sh sets LEAN_PATH

Prints one line a mutant and exits 1 when one survives or misses a law it
names. A mutant is killed at a law when Lean reports an error inside that
theorem. Nothing is written beside the draft.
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
    ("an-effect-performed-inside",
     "    | false => record look later (k (later o)) (o :: acc) rest",
     "    | false => .call o (fun a => record look later (k a) acc rest)",
     ["record_runs", "toy_plan"]),
    ("the-plan-forgets-an-effect",
     "    | false => record look later (k (later o)) (o :: acc) rest",
     "    | false => record look later (k (later o)) acc rest",
     ["toy_plan"]),
    ("the-plan-in-another-order",
     "  | .ret a, acc, rest => rest acc.reverse a",
     "  | .ret a, acc, rest => rest acc a",
     ["toy_plan"]),
    ("taken-without-a-yes",
     "        | false => .ret r))",
     "        | false => asks r plan))",
     ["compose_runs"]),
    ("a-refused-question-read-as-yes",
     "    (no_is_no : ∀ o, yes (m.no o) = false)",
     "    (no_is_no : True)",
     ["compose_runs"]),
    ("a-look-that-writes",
     "    (quiet : ∀ o, look o = true → ¬ M.writes o c ∧ ¬ M.marks o c)",
     "    (quiet : ∀ o, look o = true → True ∧ ¬ M.marks o c)",
     ["looks_change_nothing"]),
]


def failing(text: str, source: str) -> set[str]:
    """The theorems inside which Lean reported an error."""
    names: list[tuple[int, str]] = []
    for number, line in enumerate(source.splitlines(), 1):
        found = re.match(r"\s*(?:theorem|example|def|inductive|structure)\s+(\S+)?", line)
        if found:
            names.append((number, found.group(1) or "example"))
    hit = set()
    for found in re.finditer(r":(\d+):\d+: error", text):
        at = int(found.group(1))
        owner = [name for number, name in names if number <= at]
        if owner:
            hit.add(owner[-1])
    return hit


def main() -> int:
    bad = 0
    source = (HERE / "Compose.lean").read_text()
    with tempfile.TemporaryDirectory() as tmp:
        for name, before, after, laws in MUTANTS:
            if source.count(before) != 1:
                print(f"FAIL {name}: its text occurs {source.count(before)} times")
                bad = 1
                continue
            mutant = source.replace(before, after)
            path = Path(tmp) / "Mutant.lean"
            path.write_text(mutant)
            done = subprocess.run([*LEAN, str(path)], capture_output=True, text=True)
            hit = failing(done.stdout + done.stderr, mutant)
            missed = [law for law in laws if law not in hit]
            if done.returncode == 0:
                print(f"FAIL {name}: survives")
                bad = 1
            elif missed:
                print(f"FAIL {name}: refused at {sorted(hit)}, not at {missed}")
                bad = 1
            else:
                print(f"ok   {name}: refused at {', '.join(laws)}")
    print("mutants ok" if not bad else "mutants FAILED")
    return bad


if __name__ == "__main__":
    sys.exit(main())
