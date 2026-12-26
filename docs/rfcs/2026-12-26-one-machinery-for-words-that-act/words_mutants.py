#!/usr/bin/env python3
"""Mutants of the draft laws of words that act and lists that filter: each
changes one definition in a copy of Words.lean and must be refused by Lean,
at the laws it names and at a ground case.

    python3 words_mutants.py       # LEAN=lean by default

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

FREES_TAIL = "  | .quote => true\n  | .fold => true\n  | .closes => false\n  | .slash => false"
SHOWN = "  (sorted src n (cs.filter (hits src.mode n))).take kept"

# (name, before, after, the laws that must fail). `before` occurs once.
MUTANTS = [
    # The words of a draft.
    ("a-word-runs-into-the-next", "  | some t => (close cur i, false, some (t, i))",
     "  | some t => (close cur (i + 1), false, some (t, i))", ["step_facts", "step_stop"]),
    ("a-fold-inside-a-word", "  | .mention, .fold => false", "  | .mention, .fold => true", ["sep_no_letter"]),
    ("a-blank-inside-a-word", "  | .mention, .blank => false", "  | .mention, .blank => true", ["sep_no_letter"]),
    ("no-word-after-a-fold", FREES_TAIL, FREES_TAIL.replace(".fold => true", ".fold => false"), ["sep_frees"]),
    ("a-fold-opens-a-word", "  | .mark => none\n  | .fold => none", "  | .mark => none\n  | .fold => some .slash",
     ["sep_no_begin"]),
    ("the-scan-counts-from-the-start", "      if letter t k then ([], frees k, some (t, a)) else ([⟨t, a, i⟩], frees k, none)",
     "      if letter t k then ([], frees k, some (t, a)) else ([⟨t, a, i⟩], frees k && decide (i < 9), none)",
     ["step_shift", "step_sep"]),
    # The words that act.
    ("a-pasted-word-acts", "    if typed f.inert s && ended f.ks s then", "    if ended f.ks s then", ["act_some"]),
    ("a-word-inside-a-word-acts", "    if typed f.inert s && ended f.ks s then", "    if typed f.inert s then",
     ["act_some"]),
    ("a-blank-ends-a-pick", "  | .mention, .held => true", "  | .mention, .held => false", ["held_goes_on"]),
    ("a-pick-names-its-neighbour", "  (held.find? (fun h => h.1 == (s.beg, s.stop))).map (·.2)",
     "  (held.find? (fun h => h.1.1 == s.beg)).map (·.2)", ["taken_is_exact"]),
    ("a-paste-beside-a-word-counts", "decide (r.1 < s.stop) && decide (s.beg < r.2)",
     "decide (r.1 ≤ s.stop) && decide (s.beg < r.2)", ["touches_shares_a_byte"]),
    ("marks-of-another-list", "def marks (as : List Act) : List Span := as.map (·.span)",
     "def marks (as : List Act) : List Span := (as.drop 1).map (·.span)",
     ["marked_iff_acts", "effects_beside_marks"]),
    ("a-closed-word-lists", "      && !(closed == some (s.beg, s.stop))", "", ["shut_never_lists"]),
    ("a-closed-word-stays-closed-when-typed-on", "      && !(closed == some (s.beg, s.stop))",
     "      && !(closed.map (·.1) == some s.beg)", ["changed_word_lists_again"]),
    ("a-list-before-the-word", "    decide (s.beg < cursor) && decide (cursor ≤ s.stop)",
     "    decide (s.beg ≤ cursor) && decide (cursor ≤ s.stop)", ["listed_holds_cursor"]),
    # A pick.
    ("a-pick-eats-the-next-byte", "  text.take s.beg ++ row ++ text.drop s.stop",
     "  text.take s.beg ++ row ++ text.drop (s.stop + 1)", ["pick_keeps_after", "pick_length"]),
    ("a-pick-keeps-the-opener", "  text.take s.beg ++ row ++ text.drop s.stop",
     "  text.take (s.beg + 1) ++ row ++ text.drop s.stop", ["pick_length"]),
    # Matching.
    ("no-list-under-two-letters", "  | .inOrder, n, hay => sub n hay", "  | .inOrder, n, hay => sub n hay && decide (2 ≤ n.length)",
     ["narrowing"]),
    ("a-run-counts-from-its-second-letter", "  | h :: hs => pre n (h :: hs) || run n hs",
     "  | h :: hs => pre (n.drop 1) (h :: hs) || run n hs", ["run_narrow"]),
    ("letters-in-order-name-a-skill", "  if !holds mode n c.path then none", "  if !sub n c.path then none",
     ["hits_iff", "runs_have_no_order_class"]),
    ("a-beginning-counts-as-the-name", "  else if n == c.name then some .exact", "  else if pre n c.name then some .exact",
     ["exact_iff"]),
    ("the-cheap-look-wants-the-letters-in-front", "def quick (n hay : List Nat) : Bool := n.all (fun c => decide (c ∈ hay))",
     "def quick (n hay : List Nat) : Bool := n.all (fun c => decide (c ∈ hay.take 2))", ["quick_iff"]),
    ("the-cheap-look-counts-the-letters", "def quick (n hay : List Nat) : Bool := n.all (fun c => decide (c ∈ hay))",
     "def quick (n hay : List Nat) : Bool := n.all (fun c => decide (c ∈ hay)) && decide (n.length < hay.length)",
     ["quick_iff"]),
    # The order and the rows.
    ("a-beginning-before-the-name", "  | .exact => 0\n  | .first => 1", "  | .exact => 1\n  | .first => 0",
     ["exact_then_first"]),
    ("equal-keys-have-no-order", "decide (a.2.2 ≤ b.2.2)", "decide (a.2.2 < b.2.2)", ["le_total"]),
    ("the-longer-path-first", "(decide (a.2.1 < b.2.1) ||", "(decide (b.2.1 < a.2.1) ||", ["shorter_then_source_order"]),
    ("ties-by-arrival", "    | none => 7, if src.short && !n.isEmpty then c.path.length else 0, c.order)",
     "    | none => 7, if src.short && !n.isEmpty then c.path.length else 0, 0)", ["key_tells_apart"]),
    ("the-shorter-command-first", "    | none => 7, if src.short && !n.isEmpty then c.path.length else 0, c.order)",
     "    | none => 7, if !n.isEmpty then c.path.length else 0, c.order)", ["own_order_alone"]),
    ("the-shorter-first-with-no-letters", "    | none => 7, if src.short && !n.isEmpty then c.path.length else 0, c.order)",
     "    | none => 7, if src.short then c.path.length else 0, c.order)", ["no_letters_own_order"]),
    ("inside-before-the-start", "  | .pathFirst => 3\n  | .pathRun => 4", "  | .pathFirst => 4\n  | .pathRun => 3",
     ["at_the_start_before_inside"]),
    ("anywhere-counts-as-the-start", "  else if pre n c.path then some .pathFirst", "  else if run n c.path then some .pathFirst",
     ["at_the_start_means_it"]),
    ("no-bound", SHOWN, SHOWN.replace(".take kept", ""), ["shown_length"]),
    ("rows-as-they-came", SHOWN, "  (cs.filter (hits src.mode n)).take kept", ["lost_only_behind"]),
    ("rows-that-do-not-match", SHOWN, "  (sorted src n cs).take kept", ["shown_matches"]),
    ("the-count-is-of-the-rows", "def all (src : Source) (n : List Nat) (cs : List Cand) : Nat := (cs.filter (hits src.mode n)).length",
     "def all (src : Source) (n : List Nat) (cs : List Cand) : Nat := min 2 (cs.filter (hits src.mode n)).length",
     ["nothing_lost_within_bound"]),
    # Enter and the focus.
    ("enter-takes-the-first-row", "  | some (some id) => if id ∈ r.ids then pickOr named id else .stay", "  | some (some _) => ahead named r",
     ["enter_is_the_focus_shown"]),
    ("enter-on-a-row-that-is-gone", "  | some (some id) => if id ∈ r.ids then pickOr named id else .stay", "  | some (some id) => pickOr named id", ["unmoved_take"]),
    ("enter-on-rows-for-another-word", "    if r.word ≠ now then .wait", "    if false then .wait",
     ["enter_takes_from_rows"]),
    ("enter-past-a-list-that-showed-none", "    if r.ids.isEmpty then (if r.complete then .send else .wait) else .stay",
     "    if r.ids.isEmpty then (if r.complete then .send else .wait) else ahead named r", ["shown_none_stays"]),
    ("sent-while-the-source-looks", "    if r.ids.isEmpty then (if r.complete then .send else .wait) else .stay",
     "    if r.ids.isEmpty then .send else .stay", ["unmoved_send"]),
    ("sent-typed-ahead-while-the-source-looks", "    | none => .send\n  else .wait", "    | none => .send\n  else .send",
     ["ahead_send"]),
    ("typed-ahead-takes-the-first-so-far", "  if r.complete then\n    match r.ids.head? with",
     "  if true then\n    match r.ids.head? with", ["typed_ahead_waits_unfinished"]),
    ("a-named-row-is-taken-again", "if named = some id then .send else .take id", ".take id", ["pickOr_take"]),
    ("a-move-forgotten", "  | some to => if to ∈ r.ids then some to else none", "  | some _ => none",
     ["enter_is_the_row_moved_to"]),
    ("a-move-to-a-row-that-is-gone", "  | some to => if to ∈ r.ids then some to else none", "  | some to => some to",
     ["movedTo_mem"]),
    ("an-old-frame-counts", "  | some f => if f.word = now then some f.focus else none", "  | some f => some f.focus",
     ["focus_starts_first"]),
    ("the-focus-follows-the-first-row", "    | some (some id) => if id ∈ r.ids then some id else r.ids.head?",
     "    | some (some _) => r.ids.head?", ["focus_held"]),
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
    source = (HERE / "Words.lean").read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        for name, before, after, laws in MUTANTS:
            if source.count(before) != 1:
                print(f"FAIL {name}: the text to change occurs {source.count(before)} times")
                bad = 1
                continue
            hit = failed(source.replace(before, after), Path(tmp) / "Words.lean")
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
