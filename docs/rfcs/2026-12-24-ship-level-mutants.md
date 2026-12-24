---
rfc: "2026-12-24-ship-level-mutants"
title: "A ship-level release runs the mutants its changes affect"
status: accepted
implementation: in-progress
authors:
  - opus
created: 2026-12-24
updated: 2026-12-24
issue: https://github.com/writfold-dev/writfold/issues/365
milestone: "Release speed"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A ship-level release runs the mutants its changes affect

The owner chose option B of
[#365](https://github.com/writfold-dev/writfold/issues/365) on 24 December
2026. It follows [Release speed 2](2026-12-04-release-speed-2.md).

## Proof obligations

None: no decision the product makes changes. Which mutants a ship-level run
executes stays tauten's decision, by its proved `binding::fresh` and
`provenance` rules; this RFC changes which inputs a kill is bound to, and
when the full set must run.

## The level rule

| Release | Mutants |
|---|---|
| `-dev.N` | those the changes affect (ship level) |
| the last release of a milestone | all (full) |
| a stable tag | all (full) |
| any release once 10 ship-level releases follow the last full record | all (full) |
| any release after a full run that did not pass | all (full) |

Unchanged in every release: the whole Lean build, the axiom audit, the drift
check, and every new or changed mutant, which must break exactly the theorems
it names. A mutant that runs is always checked for exactness, at either level.

## What "affected" means

A kill is carried only when all of these are byte for byte what they were in
the run that observed it. Anything that cannot be bound is run.

- the mutant's `Mutant(...)` entry, and the rest of `proofs/mutants.py`;
- its claim's theorem files and everything they import, which holds the
  statement's own definitions;
- the translation the claim's function reaches;
- the Lean toolchain files, the gate's scripts, the proofs image's file, and
  the tools the gate reports (the image's `deps` stage ID, Lean, Charon,
  Aeneas).

Until now one more input counted: every Lean file that imports a translation
file the mutant changes (its import cone, #361). That one says whether the
mutant still breaks **no other** theorem. A ship run no longer asks it.

## Mechanism

cargo-tauten binds the cone to a mutant unless it is declared as `[[mutant]]`
in `proofs/claims.toml` without `direct`. So `scripts/claims_mutants.py`
writes one such entry per kernel mutant, from `proofs/mutants.py`, into a
marked part of `claims.toml`. tauten has no include for a second file. The
entries are never edited by hand: quality, the preflight, the claims step and
the release tests fail on a missing, extra or changed one. After a merge that
brought mutants, one command and a commit:
`python3 scripts/claims_mutants.py --write`. `mutants.py` still
applies the mutants and refuses any unnamed failing theorem.

The change cannot be made in `mutants.py`: it runs what tauten asks, and a
mutant skipped there would be recorded as observed.

## What the record says

A carried result has `source: "carried"` and `observed_at`, the commit of the
run that observed it; tauten never marks it observed, and a record with one
does not meet the full level. The wording is in
[tauten-adoption](../writfold/tauten-adoption.md).

## When the full set is due

`scripts/release cut` refuses a ship-level cut:

- of a stable version;
- with `--milestone-end`, which the person cutting passes for the last
  release of a milestone (no rule in the tree can tell which that is: every
  dev release has a GitHub milestone of its own);
- when no full record is in HEAD's history, or 10 releases recorded at ship
  level already follow the last one (`FULL_EVERY`);
- while `full-run-failed` is in the release output directory: a full claims
  run writes it when a mutant survives or breaks other theorems than it names.

A full run that was only stopped, or broke for an outside reason (a reboot, a
full disk, a timeout, a build that failed with no theorem failing), blocks
nothing: an urgent fix does not wait for it. It leaves `full-run-owed`, the cut
says a full run is owed and since when, and the limit of 10 still counts. Only
a full run that passes removes either file.

A full record is one at the full level whose every result was observed at its
commit. A full cut does not reuse a ship record of the same tree.

The calculus's core mutants keep their own rule (#390): tauten does not record
them, a ship run calibrates those whose entry or calculus cone changed, and a
full run all of them.

## The change-over

The entries change the text every mutant is bound to, so the first run after
this merges runs every mutant once. It merges in `join/91.2`: **dev.91.2 is
cut with `--full`, and that record is the one later releases carry from.** A
release cut from `main` before the merge is not affected.

## Control

`scripts/ship_control.py` (no Lean, a few minutes) records the real tree's
inputs with a gate that passes everything, then changes one input at a time
and asks `cargo tauten proofs --level ship --plan`. Observed on 24 December
with cargo-tauten 0.9.1, on the mutant `read-no-invocation`: carried with
nothing changed and after an edit to an unrelated Lean file
(`Writfold.lean`); run after an edit to its theorem's proof file, a file that
one imports, the statement's definitions, the translation, its entry,
`mutants.py`'s own code, the toolchain file, the image's file, or a gate
script. In two real ship runs under that gate the record said `carried` with
the commit, and `observed` after the gate reported another image ID. Run it
when the Tauten pin moves.

## Measurements

The same method as the control, replayed between real commits: record the
first tree, plan the second over it. Kernel mutants only; time at the 12 s
each that the claims step predicts with.

| Change | Would run | Of | Time | Under the old rule |
|---|---|---|---|---|
| dev.91.1 over the dev.91 record | 226 | 1,192 | 45 min | 1,132 (ran) |
| `join/91.2` over dev.91.1 | 246 | 1,199 | 49 min | 1,139 (planned) |
| the same with #1376 | 286 | 1,239 | 57 min | not planned |
| #1376 alone, over `join/91.2` | 196 | 1,239 | 39 min | not planned |

Each is a claim whose own inputs moved: all of its mutants run. dev.91.2
itself runs all of them, once (about 4 h 10 min with #1376).

## Cost

`proofs/claims.toml` grows from 277 KB to 523 KB (1,201 entries). No size
budget covers it, and the drift check does not read it.
`scripts/tauten-check` took 103 s with the entries, not more than without them
(159 s, the first run in a fresh worktree); `--plan` took 13 s.

## Not done

A tauten switch in `[gate]` that leaves the cone out at ship level, so that
the generated entries can go
([tauten#197](https://github.com/tauten-dev/tauten/issues/197)).

## Decision log

- 2026-12-24: the owner chose option B; written and implemented.
