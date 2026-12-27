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
    ("any-grant-grants", "one head that grants is enough, as when a name or a count breaks the tie",
     "(∃ r, Head has r) ∧ ∀ r, Head has r → r.rank = 0",
     "(∃ r, Head has r) ∧ ∃ r, Head has r ∧ r.rank = 0",
     "nothing_hidden"),
    ("every-record-decides", "nothing a record saw is answered by it",
     "def Head (has : Rec → Prop) (r : Rec) : Prop := has r ∧ ∀ q, has q → ¬ q.saw r.id",
     "def Head (has : Rec → Prop) (r : Rec) : Prop := has r ∧ ∀ q, has q → True",
     "later_decides"),
    ("unknown-grants", "a receipt that did not read counts as a pass",
     "  | Out.unknown => 1",
     "  | Out.unknown => 0",
     "only_pass_grants"),
    ("withdrawal-grants", "a withdrawal weighs what an allowance weighs",
     "  | Said.withdraws => 1",
     "  | Said.withdraws => 0",
     "withdrawal_stands"),
    ("count-the-files", "the steps done are the `done` files",
     "  (steps.filter (fun s => recs.any (fun d => d.step == s))).length",
     "  recs.length + 0 * steps.length",
     "second_done_counts_nothing"),
    ("close-ignores-records", "a closed run is closed whatever arrived",
     "    ∀ c, CHead has c → ∀ i, record i → c.saw i",
     "    ∀ c, CHead has c → ∀ i, record i → True",
     "unseen_record_not_closed"),
    ("some-close-covers", "the deciding closes saw every record between them",
     "    ∀ c, CHead has c → ∀ i, record i → c.saw i",
     "    ∀ i, record i → ∃ c, CHead has c ∧ c.saw i",
     "unseen_record_not_closed"),
    ("unseen-frees-the-key", "a run closed unseen lets a second run take its key",
     "def freesKey (r : Reads) : Bool := r == Reads.closed",
     "def freesKey (r : Reads) : Bool := r != Reads.isOpen",
     "unseen_keeps_key"),
    ("lower-number-is-sight", "a record without `saw` is taken to have seen every lower number",
     "def OldSaw (all : List Old) (r q : Old) : Prop := q.seq + 1 = r.seq ∧ Alone all q",
     "def OldSaw (all : List Old) (r q : Old) : Prop := q.seq < r.seq ∧ Alone all r",
     "old_saw_is_true"),
    ("series-cut-to-present-bytes", "the series is the receipts about the present bytes only",
     "def Series (all : List Old) (about : Old → Bool) : List Old := all",
     "def Series (all : List Old) (about : Old → Bool) : List Old := all.filter about",
     "old_saw_is_true"),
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
