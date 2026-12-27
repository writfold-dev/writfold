#!/usr/bin/env python3
"""Mutants of the draft laws of the screen's one owner: each changes one
definition in a copy of Owner.lean and must be refused by Lean, at the
laws it names and at a ground case.

    python3 owner_mutants.py      # LEAN=lean by default

Prints one line a mutant and exits 1 when one survives, misses a law it
names, or fails no ground case of the Instances section (`instance`): the
definition itself must have changed, not only a proof script. Nothing is
written beside the draft: the copies go to a temporary folder.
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

RIPE = "  !s.list && (b.held || (!b.waits && s.draft.isEmpty && quiet s b t))"
DUE = "    if b.gave.isSome || b.held || b.waits || !s.draft.isEmpty || s.list then none"

# name, the text as it stands, the text with the mistake, the laws that must fail
MUTANTS = [
    # Who gets a key.
    ("a-key-older-than-the-frame-answers", "  | some g => decide (g ≤ pressed)", "  | some _ => true",
     ["box_seen_first"]),
    ("time-gives-the-keyboard-with-no-frame", "      else if has b pressed then (s, .box b.id k)",
     "      else if has b pressed || ripe s b pressed then (s, .box b.id k)", ["box_seen_first"]),
    ("a-frame-gives-what-it-does-not-say", "      if b.gave.isNone && ripe s b now then",
     "      if b.gave.isNone then", ["frame_when_ripe", "sound_step"]),
    ("a-list-does-not-count", RIPE, RIPE.replace("!s.list && ", ""), ["sound_step"]),
    ("a-press-that-opens-no-list",
     "  | .press read => (settle { count s read with list := true }, .prompt)",
     "  | .press read => (settle (count s read), .prompt)", ["list_takes_the_keyboard"]),
    ("a-list-opens-and-the-box-keeps-the-keyboard",
     "  (b.held && !s.list) || (!(b.waits || !s.draft.isEmpty) && !s.list)",
     "  b.held || !(b.waits || !s.draft.isEmpty)", ["sound_settle", "list_takes_the_keyboard"]),
    ("ctrl-g-over-a-list-leaves-it-open",
     "          (count { s with list := false, box := some { b with held := true, waits := true } } read,",
     "          (count { s with box := some { b with held := true, waits := true } } read,", ["sound_step"]),
    ("a-box-before-its-quiet-time", "  decide (b.shown + QUIET ≤ t) && past s.typed t",
     "  decide (b.shown ≤ t) && past s.typed t", ["ripe_is_quiet", "still_before_due"]),
    ("a-pause-in-typing-gives-the-box", "    waits := b.waits || !s.draft.isEmpty\n    held",
     "    waits := b.waits\n    held", ["typed_text_locks"]),
    ("a-box-over-a-draft-does-not-wait", "⟨id, now, false, !s.draft.isEmpty, none⟩",
     "⟨id, now, false, false, none⟩", ["shown_over_a_draft_waits"]),
    ("another-key-than-the-one-pressed", "      else if has b pressed then (s, .box b.id k)",
     "      else if has b pressed then (s, .box b.id .down)", ["box_seen_first"]),
    ("ctrl-g-is-forgotten",
     "          (count { s with list := false, box := some { b with held := true, waits := true } } read,",
     "          (count { s with list := false, box := some { b with held := false, waits := true } } read,",
     ["ctrl_g_gives"]),
    ("a-ctrl-g-older-than-the-box-gives", "        if pressed < b.shown then (count s read, .nothing)",
     "        if false then (count s read, .nothing)", ["old_ctrl_g_gives_nothing"]),
    # When a state changes by time alone.
    ("due-a-moment-late", "      | none => b.shown + QUIET", "      | none => b.shown + QUIET + 1",
     ["still_before_due"]),
    ("due-before-the-last-key-is-old", "      | some a => max (b.shown + QUIET) (a + QUIET))",
     "      | some a => min (b.shown + QUIET) (a + QUIET))", ["ripe_at_due"]),
    ("a-timer-for-a-box-that-waits", DUE, DUE.replace("b.waits || ", ""), ["locked_has_no_timer"]),
]


def owners(text: str) -> list[tuple[int, str]]:
    """Each declaration's first line and name, in order."""
    out = []
    for number, line in enumerate(text.splitlines(), 1):
        m = re.match(r"theorem (\w+)", line)
        if m:
            out.append((number, m.group(1)))
        elif re.match(r"(example|def|inductive|structure|abbrev|section|end)\b", line):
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
    source = (HERE / "Owner.lean").read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        for name, before, after, laws in MUTANTS:
            if source.count(before) != 1:
                print(f"FAIL {name}: the text to change occurs {source.count(before)} times")
                bad = 1
                continue
            hit = failed(source.replace(before, after), Path(tmp) / "Owner.lean")
            missed = [law for law in laws if law not in hit]
            if not hit:
                print(f"FAIL {name}: survived")
                bad = 1
            elif missed or "instance" not in hit:
                what = ", ".join(missed + ([] if "instance" in hit else ["a ground case"]))
                print(f"FAIL {name}: not refused at {what} (refused at {', '.join(sorted(hit))})")
                bad = 1
            else:
                print(f"ok   {name}: refused at {', '.join(sorted(hit))}")
    print(f"MUTANTS {'FAILED' if bad else 'ok'}: {len(MUTANTS)} mutants")
    return bad


if __name__ == "__main__":
    sys.exit(main())
