#!/usr/bin/env python3
"""Planted mistakes for Lifetime.lean and OnPool.lean: each changes one
definition or drops one premise in a copy and must be refused by Lean at the
laws it names.

    python3 mutants.py            # LEAN=lean by default; check.sh sets LEAN_PATH

OnPool.lean imports Term (the harness calculus) and Lifetime: `sh check.sh
lean` compiles both and names where they are in LEAN_PATH.

Prints one line a mutant and exits 1 when one survives or misses a law it
names. A mutant is killed at a law when Lean reports an error inside that
theorem. Nothing is written beside the draft: the copies go to a temporary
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
    # The lifecycle.
    ("start-again",
     "    | .none => { h with stage := .live, started := h.started + 1 }\n    | _ => h",
     "    | .none => { h with stage := .live, started := h.started + 1 }\n"
     "    | .ended => { h with stage := .live, started := h.started + 1 }\n    | _ => h",
     ["step_ok"]),
    ("stop-rewrites-a-report",
     "    | .live => { h with stage := .ended, result := some ⟨.stopped, h.said⟩, ended := h.ended + 1 }\n    | _ => h",
     "    | .live => { h with stage := .ended, result := some ⟨.stopped, h.said⟩, ended := h.ended + 1 }\n"
     "    | .ended => { h with result := some ⟨.stopped, h.said⟩ }\n    | _ => h",
     ["step_keeps", "report_survives_stop"]),
    ("stop-drops-the-words",
     "result := some ⟨.stopped, h.said⟩, ended := h.ended + 1 }",
     "result := some ⟨.stopped, none⟩, ended := h.ended + 1 }",
     ["step_ok", "words_survive_stop"]),
    ("stop-settles-what-was-not-passed",
     "result := some ⟨.stopped, h.said⟩, ended := h.ended + 1 }",
     "result := some ⟨.settled, h.said⟩, ended := h.ended + 1 }",
     ["step_ok", "words_survive_stop"]),
    ("a-word-after-the-end",
     "    | .live => { h with said := some n }\n    | _ => h",
     "    | .live => { h with said := some n }\n    | .ended => { h with said := some n }\n    | _ => h",
     ["step_ok"]),
    ("told-twice",
     "    | .ended => { h with stage := .told, told := h.told + 1 }\n    | _ => h",
     "    | .ended => { h with stage := .told, told := h.told + 1 }\n"
     "    | .told => { h with told := h.told + 1 }\n    | _ => h",
     ["step_ok"]),
    ("told-while-live",
     "    | .ended => { h with stage := .told, told := h.told + 1 }\n    | _ => h",
     "    | .ended => { h with stage := .told, told := h.told + 1 }\n"
     "    | .live => { h with stage := .told, told := h.told + 1 }\n    | _ => h",
     ["step_ok"]),
    ("lost-is-live",
     "    | .live => { h with stage := .ended, result := some ⟨.lost, h.said⟩, ended := h.ended + 1 }",
     "    | .live => { h with result := some ⟨.lost, h.said⟩ }",
     ["step_ok"]),
    # Fuel.
    ("start-is-free",
     "set (set p.fuel parent (p.fuel parent - g)) p.next g, p.spent, p.granted⟩",
     "set (set p.fuel parent (p.fuel parent)) p.next g, p.spent, p.granted⟩",
     ["move_total"]),
    ("start-beyond-what-is-left",
     "(hp : parent < p.next) (hg : g ≤ p.fuel parent) :",
     "(hp : parent < p.next) (hg : True) :",
     ["move_total"]),
    ("returned-and-kept",
     "Move p ⟨p.next, set (set p.fuel child 0) parent (p.fuel parent + p.fuel child), p.spent,",
     "Move p ⟨p.next, set (set p.fuel child (p.fuel child)) parent (p.fuel parent + p.fuel child), p.spent,",
     ["move_total"]),
    ("request-not-counted",
     "Move p ⟨p.next, set p.fuel a (p.fuel a - 1), p.spent + 1, p.granted⟩",
     "Move p ⟨p.next, set p.fuel a (p.fuel a), p.spent + 1, p.granted⟩",
     ["move_total"]),
    ("request-with-none-left",
     "(ha : a < p.next) (hf : 0 < p.fuel a) :",
     "(ha : a < p.next) (hf : True) :",
     ["move_total"]),
    ("a-grant-forgets-the-children",
     "      Move p ⟨p.next, set p.fuel 0 (p.fuel 0 + n), p.spent, p.granted + n⟩",
     "      Move p ⟨p.next, fun i => if i = 0 then n else 0, p.spent, p.granted + n⟩",
     ["move_total"]),
    ("a-grant-is-not-counted",
     "      Move p ⟨p.next, set p.fuel 0 (p.fuel 0 + n), p.spent, p.granted + n⟩",
     "      Move p ⟨p.next, set p.fuel 0 (p.fuel 0 + n), p.spent, p.granted⟩",
     ["move_total"]),
    # The queue.
    ("drop-on-full",
     "    else b                                   -- refused: the sender is told",
     "    else { b with accepted := b.accepted ++ [m], waiting := b.waiting.drop 1 ++ [m] }",
     ["post_sound", "box_ground"]),
    ("delivered-and-still-held",
     "             returned := b.returned ++ b.held.filter (fun m => !pass m), held := [] }",
     "             returned := b.returned ++ b.held.filter (fun m => !pass m) }",
     ["post_sound"]),
    ("refused-at-delivery-is-dropped",
     "             returned := b.returned ++ b.held.filter (fun m => !pass m), held := [] }",
     "             held := [] }",
     ["post_sound", "box_ground"]),
    ("a-stop-forgets-what-was-held",
     "  | .drop => { b with returned := b.returned ++ b.held, held := [] }",
     "  | .drop => { b with held := [] }",
     ["post_sound"]),
    ("an-end-forgets-what-was-held",
     "      { b with returned := b.returned ++ (b.held ++ b.waiting), held := [], waiting := [],",
     "      { b with returned := b.returned ++ b.waiting, held := [], waiting := [],",
     ["post_sound"]),
    ("kept-at-the-end",
     "      { b with returned := b.returned ++ (b.held ++ b.waiting), held := [], waiting := [],\n"
     "               isOpen := false }",
     "      { b with isOpen := false }",
     ["post_sound", "box_ground"]),
    ("a-second-take-overwrites-the-held",
     "  | .take => if b.held = [] then { b with held := b.waiting, waiting := [] } else b",
     "  | .take => { b with held := b.waiting, waiting := [] }",
     ["post_sound"]),
    ("sent-to-the-ended",
     "    if b.isOpen = true ∧ b.waiting.length < bound then",
     "    if b.waiting.length < bound then",
     ["post_sound", "box_ground"]),
    ("newest-first",
     "      { b with accepted := b.accepted ++ [m], waiting := b.waiting ++ [m] }",
     "      { b with accepted := b.accepted ++ [m], waiting := m :: b.waiting }",
     ["post_sound"]),
    # wait.
    ("wait-one-returns-anyway",
     "  | .waitOne h k => if h = e then answers e k else none",
     "  | .waitOne h k => if h = e then answers e k else answers e k",
     ["wait_one_cannot_first"]),
    # Waiting.
    ("waits-upward",
     "    (down : ∀ i j, waits i j → depth i < depth j)\n    (live : List ι)",
     "    (down : True)\n    (live : List ι)",
     ["someone_free"]),
    ("owner-is-deeper",
     "(tree : ∀ j p, owner j = some p → depth p < depth j)",
     "(tree : ∀ j p, owner j = some p → depth j < depth p)",
     ["owner_waits_down"]),
]

# The same for OnPool.lean: a premise dropped, and the law must fail.
ON_POOL = [
    ("the-world-is-not-relied-on",
     "    (rely : ∀ w v, E w v → Q w v)",
     "    (rely : True)",
     ["pool_keep"]),
    ("a-line-is-not-guaranteed",
     "    (ours : ∀ i o a w, g i o = true → m.may w o = true → m.can o w a → Q w (m.apply o a w))",
     "    (ours : True)",
     ["pool_keep"]),
    ("scope-not-below-its-owner",
     "theorem narrow {owner : ι → Option ι} {g : ι → σ.Op → Bool}\n"
     "    (below : ∀ j p, owner j = some p → ∀ o, g j o = true → g p o = true)",
     "theorem narrow {owner : ι → Option ι} {g : ι → σ.Op → Bool}\n"
     "    (below : True)",
     ["narrow"]),
    ("a-scope-writes-the-cell",
     "    (unwritten : ∀ i o, g i o = true → ¬ M.writes o c) (unmarked : ∀ o, ¬ M.marks o c)",
     "    (unwritten : True) (unmarked : ∀ o, ¬ M.marks o c)",
     ["pool_frame"]),
    ("a-refusal-marks-the-cell",
     "    (unwritten : ∀ i o, g i o = true → ¬ M.writes o c) (unmarked : ∀ o, ¬ M.marks o c)",
     "    (unwritten : ∀ i o, g i o = true → ¬ M.writes o c) (unmarked : True)",
     ["pool_frame"]),
    ("the-world-moves-the-cell",
     "    (c : κ) (rely : ∀ w v, E w v → v c = w c)",
     "    (c : κ) (rely : True)",
     ["pool_frame"]),
    ("a-scope-writes-what-the-judge-asks",
     "    (unwritten : ∀ c, M.asks o c → ∀ i o', g i o' = true → ¬ M.writes o' c)",
     "    (unwritten : True)",
     ["verdict_fixed"]),
    ("tell-writes-what-the-judge-asks",
     "    (apart : ∀ c, M.asks o c → ¬ M.writes t c) (a : σ.Ans) (w : κ → ν) :",
     "    (apart : True) (a : σ.Ans) (w : κ → ν) :",
     ["tell_keeps_verdict"]),
    ("shown-differently",
     "    (same : (mine i ls₁).map Did.said = (mine i ls₂).map Did.said) :",
     "    (same : True) :",
     ["pool_local"]),
    ("another-term-at-the-start",
     "    (e₁ : ts₁ i = some t) (e₂ : ts₂ i = some t)",
     "    (e₁ : ts₁ i = some t) (e₂ : True)",
     ["pool_local"]),
    ("born-with-any-term-left",
     "    ts j = none → ∀ t', ts' j = some t' →",
     "    ts j = none → ∀ t', True →",
     ["born_projects"]),
    ("a-note-moves-the-handle-freely",
     "    (notes : ∀ o w, Reach (cell w) (cell (m.note o w)))",
     "    (notes : True)",
     ["handle_moves_forward"]),
    ("a-line-moves-the-handle-freely",
     "    (ours : ∀ i o a w, g i o = true → m.may w o = true → m.can o w a →\n"
     "      Reach (cell w) (cell (m.apply o a w)))",
     "    (ours : True)",
     ["handle_moves_forward"]),
]


def failing(text: str, source: str) -> set[str]:
    """The theorems inside which Lean reported an error."""
    lines = source.splitlines()
    names: list[tuple[int, str]] = []
    for number, line in enumerate(lines, 1):
        found = re.match(r"\s*(?:theorem|example|def|inductive|structure)\s+(\S+)?", line)
        if found:
            names.append((number, found.group(1) or "example"))
    hit = set()
    for found in re.finditer(r":(\d+):\d+: error", text):
        at = int(found.group(1))
        owner = [name for number, name in names if number <= at]
        if owner:
            hit.add(owner[-1])
    return hit


def main() -> int:
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        for file, mutants in (("Lifetime.lean", MUTANTS), ("OnPool.lean", ON_POOL)):
            source = (HERE / file).read_text()
            for name, before, after, laws in mutants:
                if source.count(before) != 1:
                    print(f"FAIL {name}: its text occurs {source.count(before)} times in {file}")
                    bad = 1
                    continue
                mutant = source.replace(before, after)
                path = Path(tmp) / "Mutant.lean"
                path.write_text(mutant)
                done = subprocess.run([*LEAN, str(path)], capture_output=True, text=True)
                hit = failing(done.stdout + done.stderr, mutant)
                missed = [law for law in laws if law not in hit]
                if done.returncode == 0:
                    print(f"FAIL {name}: survives")
                    bad = 1
                elif missed:
                    print(f"FAIL {name}: refused at {sorted(hit)}, not at {missed}")
                    bad = 1
                else:
                    print(f"ok   {name}: refused at {', '.join(laws)}")
    print("mutants ok" if not bad else "mutants FAILED")
    return bad


if __name__ == "__main__":
    sys.exit(main())
