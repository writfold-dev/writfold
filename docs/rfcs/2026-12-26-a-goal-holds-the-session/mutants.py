#!/usr/bin/env python3
"""Mutants of the draft laws: each changes one definition in a copy of
Goal.lean and must be refused by Lean, at the laws it names.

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
    ("model-sets", "  | .operator => true\n  | .model => false", "  | .operator => true\n  | .model => true",
     ["opened_by_operator", "others_change_nothing"]),
    ("file-sets", "  | .host => false\n  | .file => false\n\ndef byHost", "  | .host => false\n  | .file => true\n\ndef byHost",
     ["opened_by_operator", "others_change_nothing"]),
    ("set-at-zero", "if byOperator w && decide (0 < n) then", "if byOperator w then",
     ["opened_by_operator"]),
    ("more-by-host",
     "      if byOperator w then .open { g with granted := g.granted + n, left := g.left + n } else s",
     "      if byOperator w || byHost w then .open { g with granted := g.granted + n, left := g.left + n } else s",
     ["host_keeps_the_terms"]),
    ("finish-by-host", "    | .open _ => if byOperator w then .ended (if r then .said else .dropped) else s",
     "    | .open _ => if byOperator w || byHost w then .ended (if r then .said else .dropped) else s",
     ["word_ends_by_operator"]),
    ("settle-adds", "left := if n ≤ g.left then n else g.left } else s", "left := n } else s",
     ["host_keeps_the_terms"]),
    ("stale-receipt-counts", "def proves (e : Evidence) : Bool := decide (e.fact = .met) && e.fresh",
     "def proves (e : Evidence) : Bool := decide (e.fact = .met)",
     ["reached_needs_receipt"]),
    ("unknown-counts", "def proves (e : Evidence) : Bool := decide (e.fact = .met) && e.fresh",
     "def proves (e : Evidence) : Bool := decide (e.fact ≠ .unmet) && e.fresh",
     ["reached_needs_receipt"]),
    ("witness-by-anyone", "    | .open _ => if byHost w && proves e then .ended .reached else s",
     "    | .open _ => if proves e then .ended .reached else s",
     ["others_change_nothing", "reached_needs_receipt"]),
    ("claim-ends", "  | .claim => s\n\ndef isOpen",
     "  | .claim =>\n    match s with\n    | .open _ => .ended .reached\n    | .none => s\n    | .ended _ => s\n\ndef isOpen",
     ["others_change_nothing", "claim_changes_nothing", "reached_needs_receipt"]),
    ("end-cleared-by-anyone", "    | .ended _ => if byOperator w then .none else s", "    | .ended _ => .none",
     ["others_change_nothing", "ended_until_operator"]),
    ("fuel-starts-again", "  | .open g => g.left\n  | .none => turn", "  | .open g => turn\n  | .none => turn",
     ["goal_fuel_is_left"]),
    ("turn-overdraws", "      if want ≤ g.left then want else g.left)\n  | .none => (s, 0)",
     "      want)\n  | .none => (s, 0)",
     ["turn_open"]),
    ("owes-nothing", "  | .open _ => !proves e && !waiting", "  | .open _ => false",
     ["open_unreached_never_settles"]),
    ("owes-while-waiting", "  | .open _ => !proves e && !waiting", "  | .open _ => !proves e",
     ["waiting_is_not_owed"]),
    ("stop-passes-a-refusal", "  | .deny, false => .deny", "  | .deny, false => .pass",
     ["goal_only_refuses", "no_goal_same_stop"]),
    ("stop-ignores-the-goal", "  | .pass, true => .deny", "  | .pass, true => .pass",
     ["goal_only_refuses", "open_unreached_never_settles"]),
    ("stop-bound-plain", "  | .open _ => goal\n  | .none => plain", "  | .open _ => plain\n  | .none => plain",
     ["goal_sets_stop_bound"]),
    ("start-at-zero", "  | .open g => decide (0 < g.left)\n  | .none => true", "  | .open g => true\n  | .none => true",
     ["no_start_at_zero"]),
    ("start-after-end", "  | .none => true\n  | .ended _ => false", "  | .none => true\n  | .ended _ => true",
     ["no_start_after_end"]),
    ("goal-starts-a-turn", "def wake (task : Bool) (s : State) : Bool := task && mayStart s",
     "def wake (task : Bool) (s : State) : Bool := (task || isOpen s) && mayStart s",
     ["goal_starts_nothing"]),
    ("idle-with-a-goal", "  else .held (reason g last)", "  else .idle",
     ["open_never_idle", "stopped_says_why"]),
    ("waiting-at-zero", "  else if wakes && decide (0 < g.left) then .waiting", "  else if wakes then .waiting",
     ["spent_says_allowance", "waiting_can_start"]),
    ("reason-forgets-zero", "  if g.left = 0 then .allowance\n  else match last with",
     "  if g.left = 0 ∧ last = .spent then .allowance\n  else match last with",
     ["spent_says_allowance"]),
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
    source = (HERE / "Goal.lean").read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp) / "Goal.lean"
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
