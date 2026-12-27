#!/usr/bin/env python3
"""Planted mistakes for FollowedFlow.lean: each changes one definition in a
copy and must be refused by Lean at the laws it names.

    python3 mutants.py            # LEAN=lean by default

Prints one line a mutant and exits 1 when one survives or misses a law it
names. Nothing is written beside the draft.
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
    ("stale-step-counts-live",
     "def holds (s : Nat) : Trace → Bool\n"
     "  | [] => false\n"
     "  | .did t :: r => t == s || holds s r\n"
     "  | .moved t :: r => t != s && holds s r\n"
     "  | .cut :: _ => false",
     "def holds (s : Nat) : Trace → Bool\n"
     "  | [] => false\n"
     "  | .did t :: r => t == s || holds s r\n"
     "  | .moved _ :: r => holds s r\n"
     "  | .cut :: _ => false",
     ["stale_never_counts"]),
    ("cut-keeps-live-evidence",
     "  | .moved t :: r => t != s && holds s r\n"
     "  | .cut :: _ => false",
     "  | .moved t :: r => t != s && holds s r\n"
     "  | .cut :: r => holds s r",
     ["cut_forgets"]),
    ("durable-trusts-history-alone",
     "def stands (s : Nat) : Trace → Bool\n"
     "  | [] => false\n"
     "  | .did t :: r => t == s || stands s r\n"
     "  | .moved t :: r => t != s && stands s r\n"
     "  | .cut :: r => stands s r",
     "def stands (s : Nat) : Trace → Bool\n"
     "  | [] => false\n"
     "  | .did t :: r => t == s || stands s r\n"
     "  | .moved _ :: r => stands s r\n"
     "  | .cut :: r => stands s r",
     ["moved_turns_durable"]),
    ("durable-forgotten-at-cut",
     "  | .moved t :: r => t != s && stands s r\n"
     "  | .cut :: r => stands s r",
     "  | .moved t :: r => t != s && stands s r\n"
     "  | .cut :: _ => false",
     ["cut_never_turns_durable"]),
    ("waiver-passes-unwaived-step",
     "def guardW (owes waived : List Nat) (τ : Trace) : Bool :=\n"
     "  owes.all (fun s => waived.contains s || holds s τ)",
     "def guardW (owes _waived : List Nat) (_τ : Trace) : Bool :=\n"
     "  owes.all (fun _ => true)",
     ["no_waiver_is_guard", "waiver_names_what_it_passes"]),
    ("next-names-unallowed-parent",
     "      match firstUnmet τ (rows t) with\n"
     "      | none => some t\n"
     "      | some _ => nextStep rows fuel t τ",
     "      some t",
     ["nextStep_spec"]),
    ("merge-drops-second-child-invalidations",
     "  c₂ ++ invalidations reads files₂ watched ++ c₁ ++ invalidations reads files₁ watched ++ τ₀",
     "  c₂ ++ c₁ ++ invalidations reads files₁ watched ++ τ₀",
     ["spanning_gate_owed_after_merge"]),
    ("model-claim-counts-as-settled",
     "def Provenance.isSettled : Provenance → Bool\n"
     "  | .gate => true\n"
     "  | .operator => true\n"
     "  | .localNote => false\n"
     "  | .model _ => false",
     "def Provenance.isSettled : Provenance → Bool\n"
     "  | .gate => true\n"
     "  | .operator => true\n"
     "  | .localNote => false\n"
     "  | .model _ => true",
     ["model_write_step_keeps_settled", "claim_meets_learn_not_settled"]),
    ("second-model-run-settles-claim",
     "  | .modelSettle r q u, kb =>\n"
     "      { kb with entries := { fact := q, subject := u, atRev := kb.rev u, who := .model r } :: kb.entries }",
     "  | .modelSettle _ q u, kb =>\n"
     "      { kb with entries := { fact := q, subject := u, atRev := kb.rev u, who := .gate } :: kb.entries }",
     ["model_write_step_keeps_settled"]),
    ("local-note-meets-learn",
     "  | .passNote q u, kb =>\n"
     "      { kb with entries := { fact := q, subject := u, atRev := kb.rev u, who := .localNote } :: kb.entries }",
     "  | .passNote q u, kb =>\n"
     "      { kb with entries := { fact := q, subject := u, atRev := kb.rev u, who := .model 0 } :: kb.entries }",
     ["local_note_meets_nothing"]),
    ("settled-ignores-moved-bytes",
     "def entryFresh (kb : KB) (e : Entry) : Bool :=\n"
     "  e.atRev == kb.rev e.subject",
     "def entryFresh (_kb : KB) (_e : Entry) : Bool :=\n"
     "  true",
     ["moved_subject_stales_settled"]),
    ("reflection-proposal-rewrites-active-flow",
     "  | .proposeFlow r f, kb =>\n"
     "      { kb with proposals := { run := r, proposed := f } :: kb.proposals }",
     "  | .proposeFlow r f, kb =>\n"
     "      { kb with flow := f, proposals := { run := r, proposed := f } :: kb.proposals }",
     ["model_write_step_keeps_settled", "proposal_changes_no_flow"]),
]


def failing(text: str, source: str) -> set[str]:
    """The declarations inside which Lean reported an error."""
    names: list[tuple[int, str]] = []
    for number, line in enumerate(source.splitlines(), 1):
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
    source = (HERE / "FollowedFlow.lean").read_text(encoding="utf-8")
    with tempfile.TemporaryDirectory() as tmp:
        for name, before, after, laws in MUTANTS:
            if source.count(before) != 1:
                print(f"FAIL {name}: its text occurs {source.count(before)} times")
                bad = 1
                continue
            mutant = source.replace(before, after)
            path = Path(tmp) / "Mutant.lean"
            path.write_text(mutant, encoding="utf-8")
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
