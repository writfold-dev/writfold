#!/usr/bin/env python3
"""Mutants of the draft laws: each changes one definition in a copy of
Border.lean and must be refused by Lean, at the laws it names.

    python3 mutants.py            # LEAN=lean by default

Prints one line a mutant and exits 1 when one survives or misses a law it
names. A mutant counts as killed at a law only when Lean reports an error
inside that theorem; `instance` means a ground case of the Instances
section failed too, so the definition itself changed and not only a proof
script. Nothing is written beside the draft: the copies go to a temporary
folder. The form is that of 2026-12-26-pictures-as-content/mutants.py.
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
    # A run that stopped on its budget passes.
    ("stop-ignored", "  decide (r.stop = .done) && decide (r.left = 0) && !r.owed.isEmpty &&",
     "  decide (r.left = 0) && !r.owed.isEmpty &&", ["complete_iff"]),
    # A run that left part of its frontier passes.
    ("left-ignored", "  decide (r.stop = .done) && decide (r.left = 0) && !r.owed.isEmpty &&",
     "  decide (r.stop = .done) && !r.owed.isEmpty &&", ["complete_iff"]),
    # An empty report passes: no list, or an empty one.
    ("empty-universe", "  decide (r.stop = .done) && decide (r.left = 0) && !r.owed.isEmpty &&",
     "  decide (r.stop = .done) && decide (r.left = 0) &&", ["complete_iff"]),
    # A report passes by leaving out the item it failed on.
    ("owed-unanswered", "  r.owed.all (fun k => r.items.any (fun i => decide (i.key = k))) &&\n", "",
     ["complete_iff"]),
    # An item nobody examined counts as examined.
    ("unexamined-counts", "  | .gone => false\n  | .notExamined => false\n  | .error => false\n\n/-- The outcome says",
     "  | .gone => false\n  | .notExamined => true\n  | .error => false\n\n/-- The outcome says",
     ["examined_iff"]),
    # A source that is gone leaves the gate owed: a second run changes nothing.
    ("gone-is-unknown", "  | .gone => .fail", "  | .gone => .unknown", ["fail_iff"]),
    # A copy past its lifetime counts, whatever the row calls it.
    ("stale-counts", "  examined i.outcome && (!copies i.outcome || i.fresh) &&", "  examined i.outcome &&",
     ["counts_iff"]),
    # A withheld body passes where the gate did not allow one.
    ("withheld-free", "(decide (i.outcome ≠ .withheld) || may)", "(decide (i.outcome ≠ .withheld) || true)",
     ["counts_iff"]),
    # Two rows for one key pass.
    ("dups-pass", "  dups (r.items.map (·.key)) || r.items.any (fun i => !sound i || decide (i.outcome = .error))",
     "  r.items.any (fun i => !sound i || decide (i.outcome = .error))", ["not_broken_iff"]),
    # A report under a name that does not hold its `started` is read as the newest.
    ("name-unread", "  if !r.titled then .error\n  else if broken r then .error", "  if broken r then .error",
     ["derive_whole_iff", "fail_iff"]),
    # A finding that must fail is dropped.
    ("finding-ignored", "  else if 0 < r.blocking then .violated\n", "",
     ["derive_whole_iff", "fail_iff"]),
    # A complete run hides its finding.
    ("whole-outranks-finding", "  else if 0 < r.blocking then .violated\n  else if anyGone r then .gone\n  else if complete r then .whole\n",
     "  else if complete r then .whole\n  else if 0 < r.blocking then .violated\n  else if anyGone r then .gone\n",
     ["derive_whole_iff", "fail_iff"]),
    # A finding leaves the gate owed, not failed.
    ("finding-is-unknown", "  | .violated => .fail", "  | .violated => .unknown", ["fail_iff"]),
    # A copy counts without its bytes being read against the digest.
    ("bytes-unread", "(i.named && i.bytes && i.dated))", "(i.named && i.dated))", ["copy_is_its_digest"]),
    # A copy counts without a record that names it.
    ("record-unread", "(i.named && i.bytes && i.dated))", "(i.bytes && i.dated))", ["copy_is_its_digest"]),
    # A copy counts with a time no record holds, or one after the clock.
    ("time-unread", "(i.named && i.bytes && i.dated))", "(i.named && i.bytes))", ["copy_is_its_digest"]),
    # A locator with a credential in it is taken.
    ("laden-taken", "  i.bare && (!copies i.outcome ||", "  (!copies i.outcome ||", ["laden_is_unsound"]),
    # The tool's word turns an incomplete run into a pass.
    ("claim-raises", "  | .incomplete => .unknown", "  | .incomplete => if r.claimed = .whole then .pass else .unknown",
     ["pass_iff"]),
    # A whole report passes whatever the tool said of it.
    ("claim-unread", "  | .whole => if r.claimed = .whole then .pass else .unknown", "  | .whole => .pass",
     ["pass_iff"]),
    # A body that was not stored says a copy is stored.
    ("withheld-copies", "  | .withheld => false", "  | .withheld => true",
     ["copies_iff", "withheld_has_no_copy"]),
    # A 304 for another validator confirms the copy.
    ("confirm-mismatch", "  | .notModified same => same", "  | .notModified same => true",
     ["confirmed_iff", "mismatch_confirms_nothing"]),
    # Today's behaviour: a 304 is a reuse.
    ("not-modified-is-reuse", "  | .notModified true => .confirmed", "  | .notModified true => .reused",
     ["confirmed_iff"]),
    # Today's behaviour: a confirmed copy keeps the time it was first fetched.
    ("confirmed-keeps-old-time", "  if confirms c then now else stored", "  if confirms c then stored else stored",
     ["confirmed_seen_is_contact"]),
    # A copy nobody asked the source about reports the run's clock.
    ("unasked-at-run-clock", "  if confirms c then now else stored", "  if confirms c then now else now",
     ["unasked_keeps_seen", "mismatch_confirms_nothing"]),
    # A reused row reports the run's clock.
    ("reused-row-at-run-clock", "  | .none => some stored", "  | .none => some now", ["row_now_iff"]),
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
    source = (HERE / "Border.lean").read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp) / "Border.lean"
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
