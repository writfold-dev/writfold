#!/usr/bin/env python3
"""Mutants of the draft laws of a place in the transcript: each changes one
definition in a copy of Place.lean and must be refused by Lean, at the
laws it names and at a ground case.

    python3 place_mutants.py      # LEAN=lean by default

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

CLIP = "  | w, g :: gs => if g.wide ≤ w then g :: clip (w - g.wide) gs else []"
DRAWN = "    ((rows.take r.h)[y - r.top]?).bind fun row => (row.take r.w)[x - r.left]?"
DIFF = "  if old x = new x then none else some (new x)"

# name, the text as it stands, the text with the mistake, the laws that must fail
MUTANTS = [
    # What reaches the terminal.
    ("a-glyph-past-the-width", CLIP, CLIP.replace("if g.wide ≤ w", "if 0 < w"), ["clip_cells"]),
    ("the-last-column-is-left-free", CLIP, CLIP.replace("if g.wide ≤ w", "if g.wide < w"), ["clip_fits"]),
    ("a-glyph-that-does-not-fit-is-skipped", CLIP, CLIP.replace("else []", "else clip w gs"),
     ["clip_is_a_beginning"]),
    ("a-row-longer-than-its-rectangle", DRAWN, DRAWN.replace("(row.take r.w)", "row"), ["drawn_inside"]),
    ("more-rows-than-its-rectangle", DRAWN, DRAWN.replace("(rows.take r.h)", "rows"), ["drawn_inside"]),
    ("a-change-of-style-is-not-written", DIFF,
     "  if (old x).glyph = (new x).glyph then none else some (new x)", ["patch_diff"]),
    ("every-cell-is-written-again", DIFF, "  if false then none else some (new x)",
     ["diff_same", "diff_is_a_change"]),
    # A place in the transcript.
    ("a-row-counted-to-the-block-before", "    if r < h then some (0, r)", "    if r ≤ h then some (0, r)",
     ["locate_sums"]),
    ("a-place-past-the-end", "def settleOff (len off : Nat) : Nat := min off len",
     "def settleOff (len off : Nat) : Nat := off", ["settle_in"]),
    ("copied-as-far-as-its-end-offset",
     "def copy {α : Type} (text : List α) (a b : Nat) : List α := (text.drop a).take (b - a)",
     "def copy {α : Type} (text : List α) (a b : Nat) : List α := (text.drop a).take b", ["copy_length"]),
    ("the-last-row-of-a-block-is-nowhere", "    if r < h then some (0, r)",
     "    if r + 1 < h then some (0, r)", ["locate_some"]),
    ("a-replaced-block-loses-the-place", "def settleOff (len off : Nat) : Nat := min off len",
     "def settleOff (len off : Nat) : Nat := 0", ["settle_same"]),
    ("a-selection-over-replaced-text-is-kept",
     "  if new.take old.length = old then some (a, b) else none", "  some (a, b)",
     ["changed_text_drops_the_selection"]),
    ("a-row-drops-a-letter", "  | n :: ns, t => t.take n :: cut ns (t.drop n)",
     "  | n :: ns, t => t.take n :: cut ns (t.drop (n + 1))", ["cut_joins"]),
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
    source = (HERE / "Place.lean").read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        for name, before, after, laws in MUTANTS:
            if source.count(before) != 1:
                print(f"FAIL {name}: the text to change occurs {source.count(before)} times")
                bad = 1
                continue
            hit = failed(source.replace(before, after), Path(tmp) / "Place.lean")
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
