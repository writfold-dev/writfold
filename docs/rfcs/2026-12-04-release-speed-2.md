---
rfc: "2026-12-04-release-speed-2"
title: "Release speed 2: bind each mutant to its import cone, keep a new kernel out of the shared types file"
status: accepted
implementation: in-progress
authors:
  - opus
created: 2026-12-04
updated: 2026-12-04
issue: https://github.com/writfold-dev/writfold/issues/361
milestone: "Release speed"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Release speed 2

Issues: [#361](https://github.com/writfold-dev/writfold/issues/361) (cone
binding, cargo-tauten 0.6.0),
[#362](https://github.com/writfold-dev/writfold/issues/362) (the shared
`Types.lean`), [#363](https://github.com/writfold-dev/writfold/issues/363)
(mutant workers on their own CPU sets) and
[#364](https://github.com/writfold-dev/writfold/issues/364) (new and changed
mutants first, a plan before the gate), in the milestone "Release speed". It follows
[Release speed](2026-11-22-release-speed.md) and
[the split translation](2026-11-22-split-translation.md).

## Proof obligations

None: no decision the product makes changes. Which mutants a ship-level
claims run re-calibrates stays tauten's decision, by its proved
`binding::fresh` over the inputs it records; this RFC changes which inputs
those are, by changing what the gate reports and where files live. The
translation's module layout changes; every declaration stays byte for byte
what Aeneas wrote (the split's own check), and Lean checks each module names
only what it imports.

## Measurements

From the claims logs and the records in `proofs/claims.json` (detail in
#361 and #362):

| Release | What changed | Mutants run | Claims step |
|---|---|---|---|
| dev.62 | one calculus file, 6 core mutants | 575 | 7782 s |
| dev.63 | new kernel `miss` | 583, then 584 | 7709 s + 7236 s |
| dev.64 | one calculus file, 10 core mutants | 584 | 7246 s |
| dev.65 | new kernel `revision`, host at load 85 to 110 | 594 | 16535 s |

On dev.62 and dev.64 no claim's inputs moved and every mutant still ran.
Three causes: cargo-tauten 0.2.x binds an exact mutant (every Writfold
mutant: `mutants.py` refuses an unexpected failure) to every Lean file,
`Audit.lean` included; a `CoreMutant(...)` added to `proofs/mutants.py`
changed the text every kernel mutant is bound to; and cargo-tauten 0.6.0
would bind every non-Lean file under `proofs/` (`laws.toml` changes every
release) to every claim.

## Decisions

1. **cargo-tauten 0.6.0** (tools image, `toolchains.lock.json`). An exact
   mutant is bound to the import cone of the translation files it changed:
   the files the mutant stage builds (`[gate] mutant_roots`) that import a
   changed file, the changed files, and everything they import.
2. **The mutant stage builds `Writfold`**, not the default targets:
   `proofs/mutants.py` runs `lake build Writfold` plus each translation module
   the mutant changed (so a changed module type-checks even if no theorem
   file imports it), and `[gate] mutant_roots = ["Writfold.lean"]`. `Audit`
   imports `Writfold`, so it cannot elaborate under a mutant that is killed;
   no verdict depended on it.
3. **The gate reports what tauten needs to bind and to check.** Per mutant,
   `changed` (translation files that differ from `proofs/Extracted`) and
   `rebuilt` (Lean files whose Lake trace changed, or that failed); before the
   `tools` stage, the tool identities (the ID of the proofs image's `deps`
   stage, and the Lean, Charon and Aeneas versions); after the audit,
   `USES` lines from `Audit.lean` (the extracted declarations each
   theorem's checked proof uses).
4. **The laws registry and the core mutants leave `proofs/`** for `laws/`:
   `laws.toml`, `laws_page.py`, `law_coverage.py`, `test_law_coverage.py`,
   `glossary.toml`, `unclaimed.txt`, `claims_coverage.py`, `wf_cases.py`, and
   a new `laws/core_mutants.py` holding `CoreMutant`, `CORE_MUTANTS`,
   `DERIVED`, `calibrate_core` and the calculus checks. Nothing in a claim's
   verdict reads them: law coverage is its own gate stage and runs every
   time; core mutants are named by no claim.
5. **Core mutants get their own stage** (`proofs/gate.sh`, after the kernel
   mutants). `scripts/release claims` runs every core mutant on a full run
   and whenever the calculus, the Lake pins, the gate scripts
   (`proofs/gate.sh`, `proofs/Dockerfile`, and `proofs/lean_build.py`, the
   build-output reading both mutant kinds share) or `laws/core_mutants.py`
   changed since the commit the record was made at; otherwise only their
   static checks run, which also check `Audit.lean`'s calculus claims. Unset, the gate runs them all. The
   quality gate's stale-record check now includes `laws/core_mutants.py`, so a
   changed core mutant cannot land without a claims run.
6. **A new kernel module edits no existing translation file**
   (`proofs/split.py`). A discriminant enum whose last component another enum
   of the crate shares stays in the shared `Types.lean`, in Aeneas's order;
   any other goes to its module's own `<Module>/Types.lean`. The split now also
   checks, on every extraction, that every discriminant instance gets the name
   it has in Aeneas's single file (a static model of Lean's
   `mkUnusedBaseName` over what each split file imports), and refuses by name
   otherwise.
7. **Shared calculus files are edited only for their own definitions.** A file
   in more than half the cones (today `Calculus/Referent.lean`, in the cone of
   528 of 584 mutants) takes a new law only when the law is about its own
   definitions; otherwise the law goes in a new file or the file of its own
   subject. `scripts/release claims` prints, before the gate starts, each
   changed Lean file with the number of mutants whose cone holds it
   (`scripts/mutant_cones.py`, a replay of tauten's documented rule that
   decides nothing).

12. **The split's output does not depend on Aeneas's order** (#388,
    `proofs/split.py`). Aeneas writes each declaration just before its first
    use while walking modules by name, so a new module moves another's
    unchanged declarations (v0.6.0-dev.67: `instance` reordered
    `Vocab.lean` and `Vocab/Types.lean`, in 500 of 594 cones, and swapped
    two imports of `Ontology.lean`). The split writes a module's
    declarations by Rust source position (Aeneas's `Source:` comment, then
    the text), each after every declaration of its file it names; enums that
    share a last component keep Aeneas's relative order, which their
    instance names depend on. Imports and the umbrella are listed by name,
    and module groups are found in name order. The check refuses a file
    that writes a declaration before one it names, besides the byte-for-byte
    and instance-name checks. Replayed on dev.67 (Aeneas's single files for
    dev.66 and dev.67, re-split): only `Instance.lean`, `Instance/Types.lean`
    and the umbrella differ, and 349 of 603 mutants re-run instead of 520.
    The rest are #389 (a calculus change and new theorem files importing
    hubs, both in the same 327 cones) and #390 (core mutants by cone).

### Scheduling and order (#363, #364)

8. **Each mutant worker runs on its own CPU set** (`proofs/lean_build.py`).
   The usable CPUs (the affinity, cut to the cgroup quota) are shared out
   in contiguous, disjoint sets of `WRITFOLD_MUTANT_WIDTH` (default 2): 16
   workers of 2 on 32 cores. Every subprocess of a calibration (Charon,
   Aeneas, Lake and its `lean` processes) starts under `taskset` on the
   worker's set, with `LEAN_NUM_THREADS` its width, so the total is
   bounded by the CPUs the container may use, translator threads included.
   `WRITFOLD_MUTANT_JOBS` overrides the worker count, `WRITFOLD_MUTANT_PIN=0`
   runs unpinned (the shape before). Each mutant prints a stamp,
   `[t s] name: extract a s, build b s, total c s`.
9. **New and changed mutants run first and stop the run on a failure.**
   `python3 proofs/mutants.py --changed` lists, against the committed
   record, the mutants a claim names that no recorded claim named, those
   whose `Mutant(...)` differs from `proofs/mutants.py` at the record's
   commit, and those of a claim whose entry differs from the record's.
   `scripts/release claims` passes them as `WRITFOLD_MUTANTS_FIRST`
   (through `proofs/tauten-gate.sh`; `--first a,b` by hand). They run
   first; once one fails, no mutant not yet started is started, each is
   printed `NOT-RUN`, and the stage fails. If they all pass the rest run as
   before, every one even after a failure.
10. **A plan before the gate.** `scripts/release claims` prints the host
    load, runs `cargo tauten proofs --level ship --plan` (no gate, nothing
    written) and stops on its exit 1, then prints the mutants to run and the
    predicted duration (12 s a mutant). `scripts/release claims --try` runs
    only the new and changed mutants through `cargo tauten proofs try`, on
    the working tree, and records nothing.
11. **Core mutants start from the passing build**, as kernel mutants have
    since #95: the scratch project copies `proofs/.lake/build`, so Lake
    rebuilds only the mutated calculus file and what imports it.

## Assurance: what is preserved

- **Reuse needs identical inputs.** A kill is reused only when tauten's
  `binding::fresh` finds every recorded input byte-identical: the paths and
  bytes of the mutant's cone, its `Mutant(...)` entry and the rest of
  `proofs/mutants.py`, its claim's `lean:` and `proof:` inputs, the
  toolchain pins and `[gate]` table, every gate file left under `proofs/`
  (`gate.sh`, `lean_build.py`, `tauten_gate.py`, `tauten-gate.sh`, `extract.sh`, `split.py`,
  `Dockerfile`, the Lake files), and the tool identities. A run whose
  reported tools differ from the record's stops and asks for a full run.
- **What the cone rests on**, and its controls: Lean module isolation and
  item-local extraction (tauten's named conditions `LEAN.module-isolation`,
  `EXTRACT.item-local`). `rebuilt` checks the first on every run: a file Lake
  rebuilt outside the cone makes that mutant unbound, so it re-runs on every
  ship run until its cone is shown. `USES` checks the narrowed mention rule
  (a scanner, tested, not proved): a declaration a proof uses that the scanner
  did not bind makes the claim re-run on every ship run.
- **What moved out of the bound inputs.** `laws/` is not an input of any
  claim. Its files decide no claim's verdict: the law-coverage stage and the
  core-mutant stage still run in the gate, and the quality gate runs the law
  checks on every commit. A core mutant was never a claim's input in a way
  that mattered (none is named by a claim); it changed every kernel
  mutant's `mutant:` input by sharing a file.
- **Order and CPU sets decide no verdict** (#363, #364). Each mutant
  calibrates in its own scratch copy with the same commands and the same
  pass condition (the named theorems fail, no other does, the translation
  type-checks); `taskset` and `LEAN_NUM_THREADS` change only where and how
  wide it runs. A step past the 1800 s limit is a `FAIL` line (reported
  `survived`), never a kill.
- **A stopped run records nothing it did not calibrate** (#364). A mutant
  not started after a first-run failure is printed `NOT-RUN`: it gets no
  `TAUTEN-PROOFS` mutant line, `proofs/mutants.py` exits non-zero, and
  `proofs/tauten_gate.py` reports the `mutants` stage `fail` whenever a
  `NOT-RUN` line appears, whatever the exit status. tauten reads a missing
  mutant line as not killed (`mutant-survived`), so no claim that names one
  is `proved` and `proofs/claims.json` is not written. The kills it did
  observe go only to tauten's side file for the same snapshot commit. A
  passing run has run every selected mutant, in whatever order, and prints
  the same `PROOF_CALIBRATIONS` count and kill lines as before. A mutant
  `--changed` misses is not skipped: it runs in the second phase.
- **Core mutants from the passing build** (#363): a calculus file the
  mutated one does not reach (transitively) cannot fail under it, and Lake
  rebuilds every file that does, by its traces; the pass condition (exactly
  the named theorems fail) is unchanged. It is the argument kernel mutants
  have rested on since #95.
- **Every stage still runs on every release**: extraction, drift, the full
  `lake build` (default targets, `Audit` included), the axiom audit,
  totality and law coverage. Core mutants run whenever what they read
  changed. A stable tag still needs a full-level record
  (`cargo tauten proofs --check-record --require-level full`).

## Predicted effect

A replay of the rule over the trees (`scripts/mutant_cones.py`, and the
dev.64 and dev.65 claims commits re-extracted with the new split; a
mutant's `changed` approximated by its module's translation file):

| Release shape | Mutants re-run |
|---|---|
| version, docs or `laws.toml` only | 0 of 594 |
| calculus file only (dev.62, dev.64) | 0 kernel mutants; every core mutant |
| new kernel (dev.65: `revision`) | 213 of 604 (196 by cone, 17 new or with changed proof files); 589 with the old layout |
| dev.65 under the new split: files changed | `Revision.lean`, `Revision/Types.lean`, two new theorem files, `Writfold.lean`, the umbrella, `Audit.lean`; `Types.lean` byte-identical |

The first ship run after the move re-runs everything once (new inputs, tool
identities, the version 3 record); the owner runs
`scripts/release claims --full` for it.

## Still to measure (acceptance of #361 and #362)

On recording runs: a calculus-only commit at most 5 min, a version-only bump
at most 4 min, one function edit re-running only the mutants that reach it,
a gate-file edit re-calibrating everything, ship against full on one commit,
and no `unbound:` input in the version 3 record. Recorded in
`docs/writfold/tauten-adoption.md` as they are measured.

## Decision log

- 2026-12-04: accepted by the standing rule; implemented on a branch for #361
  and #362 together, so the one full re-calibration covers both. The pin
  move changes the tools image ID, the cargo-tauten executable digest and
  the observation digest in `toolchains.lock.json`, which the owner OKs
  before merge.
- 2026-12-04: decision 12 added for #388 (same milestone). Assurance:
  every declaration is still byte for byte what Aeneas wrote, and Lean's
  elaboration (`lake build`, the axiom audit) is still the check that each
  names only what precedes it or is imported; only the order of whole
  declarations and of import lines changes, and the instance names are
  checked against Aeneas's single file as before. The canonical split of
  dev.67 built and passed the audit in the proofs image. `split.py` is a
  gate input of every claim, so the next claims run re-calibrates every
  mutant once.
- 2026-12-04: decisions 8 to 11 added for #363 and #364 (same milestone).
  Assurance: ordering and fail-fast change which mutants a failing run
  starts, never what a recorded run contains. A run that stops early
  fails (`NOT-RUN` forces the `mutants` stage to `fail`, and a mutant with
  no line is not killed for tauten), so it can record no claim it did not
  fully calibrate; a passing run has calibrated every selected mutant. The
  CPU sets and the core mutants' copied build change scheduling and what
  Lake rebuilds, not any pass condition. The gate files changed, so the
  next claims run re-calibrates every mutant. Measured at `--cpus 6`
  beside a full calibration (host load 72 to 115; table in
  `docs/writfold/aeneas.md`): 58 to 61 s a mutant unpinned, 10 to 11.5 s at
  3 × 2 pinned, so the default width is 2. With a deliberately wrong first
  mutant, the run stopped at 34 s with 4 mutants `NOT-RUN` and exit 1.
