#!/usr/bin/env python3
"""Mutants of the draft laws: each changes one definition in a copy of
Splice.lean and must be refused by Lean, at the laws it names.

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
    # The half of the old rule that stays.
    ("stale-as-none", "| some d => if d = [] ∨ now = [] ∨ d ≠ now ∨ viewGen ≠ gen then some .stale else none",
     "| some d => if d = [] ∧ False then some .stale else none",
     ["view_is_current", "stale_never_applies", "lost_never_applies"]),
    ("same-generation", "d = [] ∨ now = [] ∨ d ≠ now ∨ viewGen ≠ gen", "d = [] ∨ now = [] ∨ d ≠ now",
     ["view_is_current", "stale_never_applies"]),
    ("other-bytes", "d = [] ∨ now = [] ∨ d ≠ now ∨ viewGen ≠ gen", "d = [] ∨ now = [] ∨ viewGen ≠ gen",
     ["view_is_current", "stale_never_applies"]),
    ("lost-is-current", "d = [] ∨ now = [] ∨ d ≠ now ∨ viewGen ≠ gen", "d ≠ now ∨ viewGen ≠ gen",
     ["view_is_current", "lost_never_applies"]),
    # The law as it was: no read, no edit.
    ("unread-refused", "  | none => none\n  | some d => if", "  | none => some .stale\n  | some d => if",
     ["no_view_as_current", "empty_batch_refused"]),
    # The bytes.
    ("first-of-many", "    | _ :: _ :: _ => .balked .ambiguous",
     "    | i :: _ :: _ => .done (text.take i ++ after ++ text.drop (i + before.length))",
     ["stepOne_done", "order_is_written"]),
    ("empty-before", "  if before = [] then .balked .empty\n", "  if False then .balked .empty\n",
     ["stepOne_done"]),
    ("keeps-before", "    | [i] => .done (text.take i ++ after ++ text.drop (i + before.length))",
     "    | [i] => .done (text.take i ++ after ++ text.drop i)",
     ["stepOne_done"]),
    ("skip-unmatched", "    | .balked why => .refused why n", "    | .balked _ => run bound es (n + 1) text",
     ["run_applied", "order_is_written"]),
    ("original-bytes", "    | .done text' => run bound es (n + 1) text'", "    | .done _ => run bound es (n + 1) text",
     ["run_applied", "order_is_written"]),
    ("empty-batch-applies", "  | none => if edits = [] then .refused .nothing 0 else run bound edits 0 text",
     "  | none => run bound edits 0 text",
     ["empty_batch_refused"]),
    ("no-size-bound", "  else if after.length > bound - text.length then .balked .size\n", "",
     ["stepOne_done"]),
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
    source = (HERE / "Splice.lean").read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp) / "Splice.lean"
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
