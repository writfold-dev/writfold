#!/usr/bin/env python3
"""Mutants of the draft laws: each changes one definition in a copy of
Cut.lean and must be refused by Lean, at the laws it names.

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
    # The kernel as it was: a result brings only the one item before it.
    ("cut-as-it-was", "def cutAt (l : List Item) (keep : Nat) : Nat := latest l (want l keep)",
     "def cutAt (l : List Item) (keep : Nat) : Nat :=\n  if 0 < want l keep ∧ l[want l keep]? = some .output then want l keep - 1 else want l keep",
     ["cut_whole", "cut_latest"]),
    ("latest-any-place", "  | n + 1 => if whole l (n + 1) then n + 1 else latest l n", "  | n + 1 => n + 1",
     ["latest_whole"]),
    ("latest-gives-up", "  | n + 1 => if whole l (n + 1) then n + 1 else latest l n",
     "  | n + 1 => if whole l (n + 1) then n + 1 else 0",
     ["latest_max"]),
    ("want-keeps-fewer", "  if keep < l.length then l.length - keep else 0", "  if keep < l.length then l.length - keep + 1 else 0",
     ["want_keeps"]),
    ("depth-forgets-results", "  | .output :: t => depth (d - 1) t", "  | .output :: t => depth d t",
     ["grouped_append"]),
    ("grouped-takes-orphans", "  | .output :: t => decide (0 < d) && grouped (d - 1) t", "  | .output :: t => grouped (d - 1) t",
     ["cut_pairs"]),
    ("plan-takes-parted", "  if grouped 0 l = false then .parted\n", "  if False then .parted\n",
     ["plan_parted", "plan_cut_fits"]),
    ("plan-cuts-open", "  else if depth 0 l ≠ 0 then .open_\n", "  else if False then .open_\n",
     ["plan_open", "plan_cut_fits"]),
    ("plan-ignores-owed", "  else if budget < owed then .tiny\n", "  else if False then .tiny\n",
     ["plan_tiny", "plan_cut_fits"]),
    ("plan-owed-late", "  else if budget < owed then .tiny\n", "  else if budget + 1 < owed then .tiny\n",
     ["plan_tiny", "plan_cut_fits"]),
    # A cut before every request of a turn of large results.
    ("before-no-gap", "  else if due (reported + added) limit && decide (gap ≤ since) then .cut (decide (2 ≤ left))",
     "  else if due (reported + added) limit then .cut (decide (2 ≤ left))",
     ["cut_spaced", "summaries_spaced"]),
    ("before-gap-late", "  else if due (reported + added) limit && decide (gap ≤ since) then",
     "  else if due (reported + added) limit && decide (gap < since) then",
     ["over_limit_only_spaced", "appended_counts"]),
    ("before-no-due", "  else if due (reported + added) limit && decide (gap ≤ since) then",
     "  else if decide (gap ≤ since) then",
     ["cut_needs_due", "never_cut_unlimited"]),
    # The provider's last number alone: it lags by a whole response.
    ("before-reported-only", "  else if due (reported + added) limit && decide (gap ≤ since) then",
     "  else if due reported limit && decide (gap ≤ since) then",
     ["appended_counts", "over_limit_only_spaced"]),
    ("hard-reported-only", "  else if over (reported + added) hard then", "  else if over reported hard then",
     ["hard_always_tries"]),
    # No second mark: the gap holds a try back at the wall.
    ("before-no-hard", "  else if over (reported + added) hard then", "  else if false then",
     ["hard_always_tries"]),
    ("hard-zero-is-a-mark", "decide (0 < hard) && decide (hard ≤ context)", "decide (hard ≤ context)",
     ["never_cut_unlimited"]),
    ("hard-summary-unspaced", ".cut (decide (gap ≤ since) && decide (2 ≤ left))", ".cut (decide (2 ≤ left))",
     ["summaries_spaced"]),
    # The summary takes the turn's last request: nothing follows the cut.
    ("summary-takes-last", "limit && decide (gap ≤ since) then .cut (decide (2 ≤ left))",
     "limit && decide (gap ≤ since) then .cut (decide (1 ≤ left))",
     ["summary_leaves_one", "last_request_cuts_bare"]),
    ("hard-summary-takes-last", ".cut (decide (gap ≤ since) && decide (2 ≤ left))",
     ".cut (decide (gap ≤ since) && decide (1 ≤ left))",
     ["summary_leaves_one", "last_request_cuts_bare"]),
    ("before-spent-cuts", "  if left = 0 then .go\n  else if over", "  if False then .go\n  else if over",
     ["spent_never_cuts"]),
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
    source = (HERE / "Cut.lean").read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp) / "Cut.lean"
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
