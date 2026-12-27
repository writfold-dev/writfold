#!/usr/bin/env python3
"""Mutants of the draft calculus: each changes one definition in a copy of
Term.lean and must be refused by Lean, at the laws it names.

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
    # The driver.
    ("runs-unjudged", "  | ran {o k w a ds r w'} : g o = true → m.may w o = true → m.can o w a →",
     "  | ran {o k w a ds r w'} : g o = true → True → m.can o w a →",
     ["sound"]),
    ("scope-ignored", "  | ran {o k w a ds r w'} : g o = true → m.may w o = true → m.can o w a →",
     "  | ran {o k w a ds r w'} : True → m.may w o = true → m.can o w a →",
     ["sound"]),
    ("refused-skips-note", "      Runs m g (k (m.no o)) (m.note o w) ds r w' →",
     "      Runs m g (k (m.no o)) w ds r w' →",
     ["progress", "drives_runs"]),
    # The plan shown beforehand, and fuel.
    ("bound-forgets-the-rest", "  | .call o k => p o ∧ ∀ a, Within p (k a)", "  | .call o _ => p o ∧ True",
     ["within_sound"]),
    ("cost-not-counted", "∀ a, Costs cost (k a) (n - cost o)", "∀ a, Costs cost (k a) n",
     ["costs_sound"]),
    # A world of cells.
    ("no-frame", "  frame : ∀ o a w c, ¬ writes o c → apply o a w c = w c", "  frame : True",
     ["frame_runs", "commute"]),
    ("no-note-frame", "  note_frame : ∀ o w c, ¬ marks o c → note o w c = w c", "  note_frame : True",
     ["frame_runs"]),
    ("no-note-locally", "  note_locally : ∀ o w v, (∀ c, marks o c → w c = v c) →\n    ∀ c, marks o c → note o w c = note o v c",
     "  note_locally : True",
     ["footprint"]),
    ("one-sided", "  (∀ c, M.writes o₂ c → ¬ M.reads o₁ c ∧ ¬ M.writes o₁ c ∧ ¬ M.asks o₁ c)", "  True",
     ["apart_symm"]),
    # Found in review: the verdict on a call reads cells too.
    ("verdict-reads-ignored", "¬ M.reads o₂ c ∧ ¬ M.writes o₂ c ∧ ¬ M.asks o₂ c) ∧",
     "¬ M.reads o₂ c ∧ ¬ M.writes o₂ c ∧ True) ∧",
     ["may_commute"]),
    # change.
    ("no-preimage", "(∀ x ∈ xs, held x.cell ∧ w x.cell = x.pre)", "(∀ x ∈ xs, held x.cell ∧ True)",
     ["change_cas"]),
    ("not-held", "(∀ x ∈ xs, held x.cell ∧ w x.cell = x.pre)", "(∀ x ∈ xs, True ∧ w x.cell = x.pre)",
     ["change_sound"]),
    ("named-twice", " ∧ Distinct (xs.map (·.cell))\n\n/-- A change:", " ∧ True\n\n/-- A change:",
     ["change_exact"]),
    ("writes-the-old", "  fun c => if c = x.cell then x.post else w c", "  fun c => if c = x.cell then x.pre else w c",
     ["foldl_put_mem"]),
    # Found in review: a move names its source and its target.
    ("move-one-cell", "  | .move src dst bytes => [⟨dst, absent, bytes⟩, ⟨src, bytes, absent⟩]",
     "  | .move _ dst bytes => [⟨dst, absent, bytes⟩]",
     ["move_two_cells"]),
    # Found in review: a move that removes its source first loses the bytes
    # when it is cut off.
    ("move-deletes-first", "  | .move src dst bytes => [⟨dst, absent, bytes⟩, ⟨src, bytes, absent⟩]",
     "  | .move src dst bytes => [⟨src, bytes, absent⟩, ⟨dst, absent, bytes⟩]",
     ["move_keeps_bytes"]),
    # A change that carries a rule.
    ("rule-not-applied", "  fun c => if c = x.cell then x.rule (w c) else w c", "  fun c => if c = x.cell then w c else w c",
     ["foldl_rput_mem"]),
    ("rule-without-want", "(∀ x ∈ xs, held x.cell ∧ x.want (w x.cell))", "(∀ x ∈ xs, held x.cell ∧ True)",
     ["rewrite_cas"]),
    # A process.
    ("no-box", "  ∀ w w', run w w' → ∀ c, ¬ box c → w' c = w c\n", "  True\n",
     ["exec_sound", "exec_is_some_change"]),
    # Knowledge: a look that shows the write generation tells the writer.
    ("look-shows-generation", "  can := fun _ w a => a = w.1", "  can := fun _ w a => a = w.2",
     ["digest_cannot_tell_writer"]),
    # The machine: what was shown is fed to the tool.
    ("answer-not-fed", "      Drives m g next dflt n (seen ++ [m.shows o a]) (m.apply o a w) ds r w' →",
     "      Drives m g next dflt n seen (m.apply o a w) ds r w' →",
     ["drives_runs"]),
    # Beside others: laws that silently assume that nobody else moves.
    ("frame-assumes-nobody-moves", "    (quiet : ∀ w v, E w v → v c = w c) :", "    (quiet : True) :",
     ["frame_beside"]),
    ("defined-assumes-nobody-moves", "    (still : ∀ w v, E w v → ∀ c, P c → v c = w c)", "    (still : True)",
     ["tool_defined_beside"]),
    ("alike-assumes-nobody-moves", "    (matched : ∀ w v w₁, R w v → E w w₁ → ∃ v₁, E v v₁ ∧ R w₁ v₁)", "    (matched : True)",
     ["cannot_tell_beside"]),
    ("beside-unjudged", "  | ran {o k w a ds t' w'} : g o = true → m.may w o = true → m.can o w a →",
     "  | ran {o k w a ds t' w'} : g o = true → True → m.can o w a →",
     ["sound_beside"]),
    ("machine-without-surroundings",
     "  | env {n seen w v ds n' seen' w'} : E w v → DrivesE m g E next dflt n seen v ds n' seen' w' → DrivesE m g E next dflt n seen w ds n' seen' w'\n",
     "",
     ["drives_steps"]),
    ("pool-line-out-of-scope", "  | ran {ts w ls ts' w'} (i : ι) {o k a} : ts i = some (.call o k) → g i o = true → m.may w o = true →",
     "  | ran {ts w ls ts' w'} (i : ι) {o k a} : ts i = some (.call o k) → True → m.may w o = true →",
     ["pool_projects"]),
    # Found in review: a digest from a command is no whole view.
    ("digest-is-whole", "def observed (gen : Nat) : Held := .named gen", "def observed (gen : Nat) : Held := .whole gen",
     ["observed_never_whole"]),
]

# Mutants whose definition has no ground case of its own.
NO_INSTANCE = {"no-frame", "no-note-frame", "no-note-locally", "one-sided", "verdict-reads-ignored",
               "frame-assumes-nobody-moves", "defined-assumes-nobody-moves", "alike-assumes-nobody-moves"}


def owners(text: str) -> list[tuple[int, str]]:
    """Each declaration's first line and name, in order."""
    out = []
    for number, line in enumerate(text.splitlines(), 1):
        m = re.match(r"theorem (\w+)", line)
        if m:
            out.append((number, m.group(1)))
        elif re.match(r"(example|def|inductive|structure|section|end|omit)\b", line):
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
    source = (HERE / "Term.lean").read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp) / "Term.lean"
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
            ground = "instance" in got or name in NO_INSTANCE
            state = "killed" if got and not missed and ground else "SURVIVED"
            bad += state != "killed"
            shown = ", ".join(sorted(got - {"-", "instance"})) or "nothing"
            print(f"{state:8} {name}: {shown}{'; instance' if 'instance' in got else ''}"
                  + (f"; missed {missed}" if missed else ""))
    print(f"MUTANTS {'ok' if not bad else 'FAILED'}: {len(MUTANTS) - bad} of {len(MUTANTS)} killed")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
