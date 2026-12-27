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
DUE = "    if b.gave.isSome || b.said.isSome || b.held || b.waits || !s.draft.isEmpty || s.list then none"
TAKE = "(count { s with list := false, box := some { b with held := true, waits := true } } read,"
QUIET = "  | some sh => decide (sh + QUIET ≤ t) && past s.typed t"

# name, the text as it stands, the text with the mistake, the laws that must
# fail, and how often the text stands when not once: a case of `route` is
# written a second time in the equation that names it, and both change.
MUTANTS = [
    # Who gets a key.
    ("a-key-older-than-the-frame-answers", "  | some g => decide (g ≤ came)", "  | some _ => true",
     ["box_seen_first"]),
    ("time-gives-the-keyboard-with-no-frame",
     "  match b.gave with\n  | none => false\n  | some g => decide (g ≤ came)",
     "  match b.gave with\n  | none => true\n  | some g => decide (g ≤ came)", ["box_seen_first"]),
    ("a-frame-draws-the-keyboard-before-it-may", "    said := if ripe s b now then",
     "    said := if true then", ["said_when_ripe", "sound_step"]),
    ("the-word-gives-what-its-frame-did-not-draw",
     "        | some m => if m ≤ n then some now else none) }", "        | some _ => some now) }",
     ["word_gives_what_was_drawn"]),
    ("ctrl-g-gives-before-its-frame", "box := some { b with held := true, waits := true } } read,",
     "box := some { b with held := true, waits := true, gave := some read } } read,",
     ["route_gave"], 2),
    ("a-key-to-the-prompt-leaves-the-box-the-keyboard",
     "    gave := if keeps s b then b.gave else none }", "    gave := b.gave }",
     ["prompt_takes_back", "sound_settle"]),
    ("a-list-does-not-count", RIPE, RIPE.replace("!s.list && ", ""), ["sound_step"]),
    ("a-press-that-opens-no-list",
     "  | .press read => (settle { count s read with list := true }, .prompt)",
     "  | .press read => (settle (count s read), .prompt)", ["list_takes_the_keyboard"]),
    ("a-list-opens-and-the-box-keeps-the-keyboard",
     "def keeps (s : Ui) (b : Box) : Bool := b.held && !s.list",
     "def keeps (s : Ui) (b : Box) : Bool := b.held", ["sound_settle", "list_takes_the_keyboard"]),
    ("ctrl-g-over-a-list-leaves-it-open", TAKE, TAKE.replace("list := false, ", ""),
     ["sound_route"], 2),
    ("a-box-before-its-quiet-time", QUIET, QUIET.replace("sh + QUIET ≤ t", "sh ≤ t"),
     ["ripe_is_quiet", "ripe_at_due"]),
    ("the-last-key-does-not-count", QUIET, QUIET.replace(" && past s.typed t", ""),
     ["ripe_is_quiet"]),
    ("a-pause-in-typing-gives-the-box", "    waits := b.waits || !s.draft.isEmpty\n    held",
     "    waits := b.waits\n    held", ["typed_text_locks"]),
    ("a-box-over-a-draft-does-not-wait", "⟨id, none, none, false, !s.draft.isEmpty, none, none⟩",
     "⟨id, none, none, false, false, none, none⟩", ["asked_over_a_draft_waits"], 2),
    ("the-next-box-is-the-one-before-it",
     "(fresh { s with guard := went s now } id, .nothing)", "({ s with guard := went s now }, .nothing)",
     ["next_box_starts_again"]),
    ("another-key-than-the-one-pressed", "(s, .box b.id k)", "(s, .box b.id .down)",
     ["box_seen_first"], 2),
    ("ctrl-g-is-forgotten", TAKE, TAKE.replace("held := true", "held := false"),
     ["ctrl_g_gives"], 2),
    ("a-ctrl-g-older-than-the-box-gives",
     "  match b.shown with\n  | none => false\n  | some sh => decide (sh ≤ came)",
     "  match b.shown with\n  | none => false\n  | some _ => true", ["ctrl_g_was_seen"]),
    ("the-terminal-given-back-keeps-the-keyboard",
     "def again (b : Box) : Box := { b with drew := none, shown := none, said := none, gave := none }",
     "def again (b : Box) : Box := { b with drew := none, shown := none }", ["back_starts_again"]),
    ("a-box-that-ctrl-g-gave-starts-again-too",
     "def returned (b : Box) : Box := if b.held then b else again b",
     "def returned (b : Box) : Box := again b", ["stood_keeps_what_ctrl_g_gave"]),
    ("a-ctrl-g-box-answers-a-key-that-lay-unread",
     "  | .back now => ({ s with box := s.box.map again, guard := raise s.guard now }, .nothing)",
     "  | .back now => ({ s with box := s.box.map returned, guard := raise s.guard now }, .nothing)",
     ["back_starts_again", "unread_key_answers_nothing_after_the_return"]),
    ("an-enter-from-before-the-return-is-sent",
     "  | .back now => ({ s with box := s.box.map again, guard := raise s.guard now }, .nothing)",
     "  | .back now => ({ s with box := s.box.map again }, .nothing)",
     ["enter_older_than_the_return_is_dropped"]),
    # What the terminal shows and what the box has.
    ("an-old-ctrl-g-counts-as-a-key", "      if !seen b came then (early s read, .nothing)",
     "      if !seen b came then (count (early s read) read, .nothing)", ["old_ctrl_g_gives_nothing"]),
    ("the-enter-after-an-old-ctrl-g-is-sent",
     "def early (s : Ui) (read : Nat) : Ui := { s with guard := raise s.guard (read + HOLD) }",
     "def early (s : Ui) (read : Nat) : Ui := s", ["enter_after_an_old_ctrl_g_is_dropped"]),
    ("a-frame-that-draws-the-box-waiting-leaves-it-the-keyboard",
     "    gave := if ripe s b now then b.gave else none }", "    gave := b.gave }", ["drawn_step"]),
    # The Enter after a box went.
    ("a-doubled-enter-sends-the-draft",
     "  | some b => if lit b then some (now + QUIET) else s.guard", "  | some _ => s.guard",
     ["enter_after_a_box_is_dropped"]),
    ("a-frame-on-its-way-does-not-count",
     "def lit (b : Box) : Bool := b.gave.isSome || b.said.isSome",
     "def lit (b : Box) : Bool := b.gave.isSome", ["enter_after_a_box_is_dropped"]),
    ("an-enter-older-than-the-guard-sends", "    | some g => decide (came < g))",
     "    | some _ => false)", ["enter_after_a_box_is_dropped"]),
    ("an-enter-held-down-sends-when-the-second-is-over",
     "def bounced (s : Ui) (read : Nat) : Ui := { s with guard := raise s.guard (read + HOLD) }",
     "def bounced (s : Ui) (read : Nat) : Ui := s", ["held_enter_stays_dropped"]),
    ("the-guard-drops-letters-too", "  decide (k = .enter) && (match s.guard with",
     "  (match s.guard with", ["only_enter_is_guarded"]),
    # When a state changes by time alone.
    ("due-a-moment-late", "        | none => sh + QUIET", "        | none => sh + QUIET + 1",
     ["still_before_due"]),
    ("due-before-the-last-key-is-old", "        | some a => max (sh + QUIET) (a + QUIET))",
     "        | some a => min (sh + QUIET) (a + QUIET))", ["ripe_at_due"]),
    ("a-timer-for-a-box-that-waits", DUE, DUE.replace("b.waits || ", ""), ["locked_has_no_timer"]),
    ("no-timer-when-one-is-due",
     "      | some sh => some (match s.typed with\n        | none => sh + QUIET\n"
     "        | some a => max (sh + QUIET) (a + QUIET))", "      | some _ => none",
     ["alone_has_a_timer"]),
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
        for name, before, after, laws, *times in MUTANTS:
            if source.count(before) != (times[0] if times else 1):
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
