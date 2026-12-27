#!/usr/bin/env python3
"""Mutants of the draft laws: each changes one definition in a copy of
Author.lean and must be refused by Lean, at the laws it names.

    python3 mutants.py            # run where `lake env lean` works: the proof image

Prints one line a mutant and exits 1 when one survives or misses a law it
names. A mutant counts as killed at a law only when Lean reports an error
inside that theorem; `instance` means a ground case of the Instances
section failed too, so the definition itself changed and not only a proof
script. Nothing is written beside the draft: the copies go to a temporary
folder (TMPDIR). The draft imports the proof project, so Lean runs in
`proofs/` (LEAN="lake env lean" by default) after `lake build
Writfold.Current Writfold.Policy Writfold.Plan`.
"""
from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROOFS = HERE.parents[2] / "proofs"
LEAN = os.environ.get("LEAN", "lake env lean").split()
DRAFT = "Author.lean"

# (name, before, after, the laws that must fail). `before` occurs once.
MUTANTS = [
    # Nobody vouches, and the record is the operator's.
    ("none-is-operator", "  | .none => .unwitnessed", "  | .none => .operator",
     ["no_witness_never_operator", "none_is_unwitnessed", "instance"]),
    # A harness's own call for a model is the operator's.
    ("harness-is-operator", "  | .harness => .model", "  | .harness => .operator",
     ["no_witness_never_operator", "marker_is_a_model", "instance"]),
    # A session's marker proves nothing, so a model inside it is unwitnessed.
    ("marker-is-unwitnessed", "  | .marker => .model", "  | .marker => .unwitnessed",
     ["marker_is_a_model", "none_is_unwitnessed", "instance"]),
    # The operator's own line is a model's.
    ("typed-is-model", "  | .typed => .operator", "  | .typed => .model",
     ["no_witness_never_operator", "marker_is_a_model", "instance"]),
    # A cover row that says an item does not apply is classed as meeting it.
    ("not-applicable-meets", " | .prepared => some .meets\n  | .waive | .coverNotApplicable | .skip",
     " | .prepared | .coverNotApplicable => some .meets\n  | .waive | .skip",
     ["sets_aside_iff", "meets_iff", "instance"]),
    # An acceptance is a word that meets, so by default anybody's counts.
    ("accept-meets", "  | .accept | .allowPush => some .decides\n  | .attest |",
     "  | .allowPush => some .decides\n  | .accept | .attest |",
     ["meets_iff", "decides_iff", "default_acceptance_needs_operator", "instance"]),
    # By default a model accepts a decision.
    ("default-takes-a-model-acceptance", "  | .decides => ⟨false, true, false⟩", "  | .decides => ⟨true, true, false⟩",
     ["default_only_operator_decides", "default_unwitnessed_as_model",
      "default_decides_needs_operator", "instance"]),
    # By default an acceptance nobody vouches for counts: a file edited by hand accepts.
    ("default-takes-an-unwitnessed-acceptance", "  | .decides => ⟨false, true, false⟩", "  | .decides => ⟨false, true, true⟩",
     ["default_only_operator_decides", "default_unwitnessed_as_model",
      "default_decides_needs_operator", "instance"]),
    # The consent to push is a word that meets, so by default anybody's counts.
    ("push-consent-meets", "  | .accept | .allowPush => some .decides\n  | .attest |",
     "  | .accept => some .decides\n  | .allowPush | .attest |",
     ["meets_iff", "decides_iff", "default_push_consent_needs_operator", "instance"]),
    # Letting a write through the secret finder has no class, so it counts whoever said it.
    ("secret-shape-unclassed",
     "  | .allowSecretShape | .publish | .withdraw | .void =>\n    some .setsAside\n  | .reopen | .lifecycleBack => some .reopens\n  | .coverUnsupported | .revise",
     "  | .publish | .withdraw | .void =>\n    some .setsAside\n  | .reopen | .lifecycleBack => some .reopens\n  | .allowSecretShape | .coverUnsupported | .revise",
     ["sets_aside_iff", "unclassed_iff", "instance"]),
    # Settling another session's claim has no class, so no project can ask for a person.
    ("settle-unclassed", "  | .propose | .dropOwn | .close => none\n  | .settle => some .settles",
     "  | .propose | .dropOwn | .close | .settle => none",
     ["settles_iff", "unclassed_iff", "instance"]),
    # Closing a run is classed as setting aside.
    ("close-sets-aside", "  | .propose | .dropOwn | .close => none", "  | .propose | .dropOwn => none\n  | .close => some .setsAside",
     ["sets_aside_iff", "unclassed_iff", "instance"]),
    # The consent to push has a key, so a project's line can open it.
    ("push-consent-has-a-key", "  | .allowSecretShape | .publish | .allowPush => false",
     "  | .allowSecretShape | .publish => false\n  | .allowPush => true",
     ["keyed_iff", "no_policy_opens_push_consent", "instance"]),
    # Publishing a held commit has a key.
    ("publish-has-a-key", "  | .allowSecretShape | .publish | .allowPush => false",
     "  | .allowSecretShape | .allowPush => false\n  | .publish => true",
     ["keyed_iff", "no_policy_opens_publish", "instance"]),
    # Every act reads the project's policy, key or none.
    ("key-ignored", "  closed c (if hasKey act then pol c else defaultTakes c)", "  closed c (pol c)",
     ["no_key_no_policy", "instance"]),
    # A key can open a settlement that carries no session.
    ("unwitnessed-settles", "  | .settles => { t with unwitnessed := false }", "  | .settles => t",
     ["no_session_settles_nothing", "instance"]),
    # The default takes an unwitnessed settlement.
    ("default-settles-unwitnessed", "  | .settles => ⟨true, true, false⟩", "  | .settles => ⟨true, true, true⟩",
     ["default_settles_not_unwitnessed"]),
    # A settlement has no key, so no project can ask for a person.
    ("settle-has-no-key", "  | .settle => true                                       -- settled_from",
     "  | .settle => false",
     ["keyed_iff", "witnessed_settlement_follows_key", "instance"]),
    # The ledger's void has no class, so it counts whoever wrote it.
    ("void-unclassed",
     " | .withdraw | .void =>\n    some .setsAside\n  | .reopen | .lifecycleBack => some .reopens\n  | .coverUnsupported",
     " | .withdraw =>\n    some .setsAside\n  | .reopen | .lifecycleBack => some .reopens\n  | .void | .coverUnsupported",
     ["sets_aside_iff", "instance"]),
    # A reopen is classed as setting aside.
    ("reopen-sets-aside", "  | .reopen | .lifecycleBack => some .reopens",
     "  | .reopen | .lifecycleBack => some .setsAside",
     ["sets_aside_iff", "reopens_iff", "instance"]),
    # By default a model's word sets an obligation aside: today's behaviour.
    ("default-takes-a-model", "  | .setsAside => ⟨false, true, false⟩", "  | .setsAside => ⟨true, true, false⟩",
     ["default_only_operator_sets_aside", "default_unwitnessed_as_model",
      "default_sets_aside_needs_operator", "instance"]),
    # By default an unwitnessed word sets aside: the first draft's default.
    ("default-takes-unwitnessed", "  | .setsAside => ⟨false, true, false⟩", "  | .setsAside => ⟨false, true, true⟩",
     ["default_only_operator_sets_aside", "default_unwitnessed_as_model",
      "default_sets_aside_needs_operator", "instance"]),
    # By default nobody sets aside, the operator neither.
    ("default-refuses-operator", "  | .setsAside => ⟨false, true, false⟩", "  | .setsAside => ⟨false, false, false⟩",
     ["default_only_operator_sets_aside", "default_takes_the_operator",
      "default_sets_aside_needs_operator", "instance"]),
    # By default an unwitnessed statement counts where a model's does not.
    ("default-meets-refuses-model", "  | .meets => ⟨true, true, true⟩", "  | .meets => ⟨false, true, true⟩",
     ["default_unwitnessed_as_model", "default_model_statement_counts", "instance"]),
    # `takes` ignores the policy for a model.
    ("takes-ignores-policy", "  | .model => t.model", "  | .model => true",
     ["takes_reads_policy", "default_only_operator_sets_aside", "instance"]),
    # A word that can only lower is filtered out.
    ("lowering-filtered", "  | none => true", "  | none => false",
     ["lowering_always_counts", "instance"]),
    # Every record counts whoever filed it: today's behaviour.
    ("author-unread", "  | some c => takes (author w) (inForce pol act c)", "  | some _ => true",
     ["default_sets_aside_needs_operator", "countsS_waived", "untaken_skip_closes_nothing", "instance"]),
    # The filter keeps everything.
    ("filter-keeps-all", "(l : List α) : List α := l.filter keep", "(l : List α) : List α := l",
     ["untaken_changes_nothing", "none_taken_is_empty", "kept_adds_nothing", "instance"]),
    # A waiver is judged by the policy for a word that meets.
    ("waiver-as-statement", "def actOf (f : Filed) : Act := if f.said.attested then .attest else .waive",
     "def actOf (f : Filed) : Act := if f.said.attested then .attest else .attest",
     ["countsS_waived"]),
    # An attestation is never filtered.
    ("attestation-unfiltered", "Bool := counts pol (actOf f) f.witness",
     "Bool := f.said.attested || counts pol (actOf f) f.witness",
     ["countsS_attested"]),
    # A skip closes its step whoever filed it: today's behaviour.
    ("skip-by-anyone", "  !(kept (counts pol .skip) skips).isEmpty", "  !skips.isEmpty",
     ["untaken_skip_closes_nothing", "instance"]),
    # A skip is judged by the policy for a word that meets.
    ("skip-as-statement", "  !(kept (counts pol .skip) skips).isEmpty", "  !(kept (counts pol .attest) skips).isEmpty",
     ["untaken_skip_closes_nothing", "instance"]),
    # A later keeping adds to the first: acceptances are kept after the rule began.
    ("later-keeping-adds", "  | some held => some held", "  | some held => some (held ++ k)",
     ["keeping_never_replaced", "held_stays", "instance"]),
    # A decision is kept by its ID alone, whatever its bytes are now.
    ("kept-by-id-alone", "Bool := k.lookup d.id == some d.digest", "Bool := (k.lookup d.id).isSome",
     ["changed_falls_out", "keeping_keeps_what_stood", "instance"]),
    # The keeping lists every decision, accepted or not.
    ("keep-everything", "  (ds.filter (·.accepted)).map (fun d => (d.id, d.digest))",
     "  ds.map (fun d => (d.id, d.digest))",
     ["keeping_keeps_what_stood", "instance"]),
    # An acceptance counts whoever made it and whether or not it was kept.
    ("unkept-accepts", "  d.accepted && (counts pol .accept d.witness || isKept k d)", "  d.accepted",
     ["unkept_unwitnessed_accepts_nothing", "instance"]),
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
    run = subprocess.run([*LEAN, str(path)], capture_output=True, text=True, cwd=PROOFS)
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
    source = (HERE / DRAFT).read_text(encoding="utf-8")
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp) / DRAFT
        if failed(source, copy):
            print("MUTANTS the draft itself does not check")
            return 1
        for name, before, after, laws in MUTANTS:
            if source.count(before) != 1:
                print(f"{name}: its text occurs {source.count(before)} times")
                bad += 1
                continue
            at = failed(source.replace(before, after), copy)
            missed = [law for law in laws if law not in at]
            if not at:
                print(f"{name}: SURVIVED")
                bad += 1
            elif missed:
                print(f"{name}: killed at {sorted(at)}, but not at {missed}")
                bad += 1
            else:
                print(f"{name}: killed at {sorted(at)}")
    print(f"MUTANTS {len(MUTANTS) - bad} of {len(MUTANTS)} killed at the laws they name")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
