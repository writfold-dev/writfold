#!/usr/bin/env python3
"""Mutants of the draft laws: each changes one definition in a copy of
Union.lean and must be refused by Lean, inside the law it names.

    python3 mutants.py            # LEAN=lean by default

Prints one line a mutant and exits 1 when one survives or misses its law.
Nothing is written beside the draft: the copies go to a temporary folder.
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

# (name, what it stands for, before, after, the law that must fail). `before` occurs once.
MUTANTS = [
    ("any-pass-passes", "one deciding pass is a pass, as when a name breaks the tie",
     "  (∃ r, Top has r) ∧ ∀ r, Top has r → r.out = Out.pass",
     "  (∃ r, Top has r) ∧ ∃ r, Top has r ∧ r.out = Out.pass",
     "fail_not_hidden"),
    ("every-receipt-decides", "no receipt is later than another",
     "def Top (has : Receipt → Prop) (r : Receipt) : Prop := has r ∧ ∀ q, has q → q.seq ≤ r.seq",
     "def Top (has : Receipt → Prop) (r : Receipt) : Prop := has r ∧ ∀ q, has q → True",
     "later_decides"),
    ("close-ignores-records", "a closed run is closed whatever arrived",
     "    ∀ i, record i → ∃ c, Head has c ∧ c.saw i",
     "    ∀ i, record i → True",
     "unseen_record_not_closed"),
]


def laws_hit(text: str, output: str) -> set[str]:
    lines = text.splitlines()
    hit = set()
    for m in re.finditer(r":(\d+):\d+: error", output):
        at = int(m.group(1))
        for line in reversed(lines[:at]):
            name = re.match(r"theorem (\w+)", line)
            if name:
                hit.add(name.group(1))
                break
    return hit


def main() -> int:
    source = (HERE / "Union.lean").read_text()
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        for name, stands_for, before, after, law in MUTANTS:
            if source.count(before) != 1:
                print(f"FAIL {name}: its text occurs {source.count(before)} times")
                bad = 1
                continue
            path = Path(tmp) / "Union.lean"
            path.write_text(source.replace(before, after))
            done = subprocess.run([*LEAN, str(path)], capture_output=True, text=True, check=False)
            hit = laws_hit(path.read_text(), done.stdout + done.stderr)
            if done.returncode != 0 and law in hit:
                print(f"ok   {name} ({stands_for}): refused at {', '.join(sorted(hit))}")
            else:
                print(f"FAIL {name}: wanted an error in {law}, got {', '.join(sorted(hit)) or 'none'}")
                bad = 1
    print("LEAN MUTANTS FAILED" if bad else "LEAN mutants ok")
    return bad


if __name__ == "__main__":
    sys.exit(main())
