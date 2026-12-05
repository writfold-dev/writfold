---
rfc: "2026-12-04-release-speed-2"
title: "Release speed 2: bind each mutant to its import cone, keep a new kernel out of the shared types file"
status: accepted
implementation: in-progress
authors:
  - opus
created: 2026-12-04
updated: 2026-12-05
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
(mutant workers on their own CPU sets),
[#364](https://github.com/writfold-dev/writfold/issues/364) (new and changed
mutants first, a plan before the gate),
[#388](https://github.com/writfold-dev/writfold/issues/388) (the split's
order), [#389](https://github.com/writfold-dev/writfold/issues/389) (theorem
files importing hubs),
[#390](https://github.com/writfold-dev/writfold/issues/390) (core mutants by
cone), [#400](https://github.com/writfold-dev/writfold/issues/400) (claims
bound to declarations their proofs do not use),
[#401](https://github.com/writfold-dev/writfold/issues/401) (a misfit found
only after a whole calibration) and
[#402](https://github.com/writfold-dev/writfold/issues/402) (a translation
file per Rust submodule), in the milestone "Release speed". It follows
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

### Narrower cones (#389, #390)

13. **A theorem file imports the files whose declarations it uses** (#389;
    rule 7 extended to theorem files). Most of what made cones wide was a
    theorem file importing a hub for one word or lemma: 27 of the other 28
    files under `Writfold/Conform/` imported `Conform/Words.lean` (14
    directly),
    which imported the translations of `policy`, `account` and `bind`, and
    files such as
    `Conform/Where.lean` imported `Conform/Life.lean` for `fitOf` alone, so
    every mutant reaching a hub's imports had every file importing the hub,
    and the calculus files those import, in its cone. The shared
    declarations now live in leaves that import only what they use:
    `Conform/Words.lean` keeps the dictionary words that read only types
    files and `Calculus.Word`, `Account` and `Evidence` (and gains
    `verdictTri`, `passageOf`, `endingTri`, `metTri`, `Admit.ofBool` and
    `Admit.keptTri`); a word over a type declared in a kernel's translation
    has its own leaf (`WordsPolicy`, `WordsBind`, `WordsPlan`, `WordsPin`,
    `WordsReferent`), as do the vocabulary and lifecycle words
    (`WordsVocab`, `WordsLife`), shared lemmas (`Resolve`, `Search`,
    `GuardMet`, `Complete`) and `Plan.lean`'s list function
    `leastFailing` (`Writfold/Least.lean`). Each theorem file's imports
    were then cut to the files its declarations use, read from Lean itself
    (the constants each declaration's type and value use, from the built
    environment), where that makes some cone smaller. Every declaration
    keeps its name, namespace and text: 4535 names before and after, 49
    moved, the axiom audit unchanged (3670 theorems, 1663 required claims).
    A new theorem file imports the smallest files it needs, never a hub for
    transitivity; a lemma it shares with a hub goes to a leaf both import.
14. **`scripts/mutant_cones.py` says what brought a file into each cone**
    (#389). For every Lean file changed since the record it prints, under
    the count, the reasons with their mutant counts: `import M` when the
    file itself imports what the mutant changed through `M` (a new theorem
    file importing a hub), `via F` when an importer `F` of what the mutant
    changed imports it (a calculus file held by the theorem files that
    import it), `changed` when it is the changed file.
    `--explain FILE` prints the same for any file. `scripts/release claims`
    prints it before the gate, as before.
15. **Each core mutant is bound to its own calculus cone** (#390). On a ship
    run `scripts/release claims` sets `WRITFOLD_CORE_MUTANTS` to what
    `laws/core_mutants.py --stale COMMIT` prints for the record's commit:
    every core mutant that is new, whose `CoreMutant(...)` entry differs by
    value, or whose import cone over the calculus (its mutated file, the
    calculus files importing it, and everything they import, rooted at
    `Calculus.lean`: tauten's rule for kernel mutants, the same
    `scripts/mutant_cones.py` code) changed shape or holds a file whose bytes
    changed; `all` when anything every core mutant reads changed (the Lake
    pins, `proofs/Dockerfile`, `proofs/gate.sh`, `proofs/lean_build.py`, or
    `laws/core_mutants.py` outside `CORE_MUTANTS` and `DERIVED`); `none`
    when the list is empty. `proofs/gate.sh` runs a list with
    `--only`. `DERIVED` and the other static checks feed no calibration and
    run on every gate run. A full run calibrates all of them.
16. **No calculus file is split** (#389's third proposal, measured). After
    decision 13, `Calculus/Instance.lean` and `Calculus/Where.lean` are in
    55 of 611 cones (341 at dev.68's tree); the 38 dev.67 mutants still
    bound by cone all had their cones widened by the new kernel's own
    theorem files too, so splitting `Instance.lean` frees none of them,
    and a core mutant below `Instance.lean` holds every calculus file that
    imports its file whatever the split. The calculus files in the most
    cones are the ones every link reads (`Word` 592, `Account` and
    `Evidence` 568, `Life` 452, `Referent` 433 of 611); rule 7 still
    governs edits to them, and `mutant_cones.py` names the theorem files
    that hold them.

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

### Claim inputs and misfits found late (#400, #401)

17. **What binds a claim to a declaration its proofs do not use** (#400).
    On dev.68, 476 kernel mutants re-ran because 232 of 374 claims gained
    `lean:gate.input.whole`, `.every`, `.every_loop`, `.every_loop.body` and
    `.outcome` as inputs. The audit's `uses` report says only the 5 claims
    about `gate.input` use them. The cause is cargo-tauten 0.6.0's mention
    rule 4 (`proofs/inputs.rs`, `mentioned_in`, unchanged through 0.8.0): a
    dotted name whose first part is not a translation namespace, or a name
    after a bare `.`, is read as field notation and binds every declaration
    any of its dotted suffixes ends. Writfold's proofs write
    `Calculus.whole` (a calculus definition; in `Calculus/Account.lean`, in
    the bound files of 197 claims, and `Writfold/Conform/Links.lean`),
    `v.whole`, `r.whole`, and `e.outcome` / `.outcome` (fields of Lean-side
    structures, in `Writfold/Gate.lean`, bound by 230): so every translation
    declaration ending in `whole` or `outcome` binds them all, and
    `gate.input.every` comes through `whole`'s text. Neither `Audit.lean`'s
    `USES` lines (they decide nothing; tauten only checks that what they
    name is bound) nor a shared types file is involved.

    Writfold does not narrow the rule itself: the binding is tauten's, and
    rewriting proof text to dodge the scanner (`open Calculus` and bare
    names) would tune proofs to a lexer and still leave field accesses.
    Instead:
    - `scripts/lean_bindings.py`, a replay of 0.6.0's `lean:` binding (its
      keys and fingerprints equal the recorded ones for all 374 claims of
      dev.68 and all 383 of dev.70), prints before the gate each declaration
      whose binding moved since the record, the claims holding it and the
      token, file and rule that bound it (`--explain DECL` for one name;
      `scripts/release claims` prints the 8 in most claims). It decides
      nothing.
    - Upstream, tauten is asked to narrow rule 4 to what field notation can
      resolve to: `e.f` resolves to `T.f` with `T` the head constant of
      `e`'s type, so a translation declaration `N.f` is reachable that way
      only when `N` is itself a declaration (a type); `gate.input` and
      `account` are Rust module paths, never types. `--narrowed` replays
      it. Its residual assumption is the one rule 4 already makes (no local
      or proof-file type named like a module path), and the `uses` control
      catches any miss as `unbound:uses:<decl>` (re-run every ship run).
    - Until it lands, a new kernel function whose last name part is a word
      the proofs use as a field or calculus name (`whole`, `outcome`,
      `held`, `met`) binds every claim that writes the word:
      `lean_bindings.py --explain` the name first (docs/writfold/aeneas.md).

18. **Mutants a change newly exposes a file to run first, and are tried
    before the gate when the file is an existing one** (#401). Lake does not
    build a file whose import failed, so a theorem behind a file that fails
    under a mutant is never checked under it. On dev.70, #389 made
    `Writfold/Conform/Referents.lean` import Store's translation directly
    instead of through `Writfold/Store.lean`; four store mutants then also
    broke its `claim_implements`, and the 67-minute run of 629 mutants
    recorded nothing. `python3 scripts/mutant_cones.py --exposed` computes,
    per mutant, the files Lake elaborates under it (the built files that
    reach a changed translation file through imports none of which declares
    a theorem the mutant breaks, from the record's `changed` and `broken`)
    at the record's commit and now, and lists the mutants under which an
    existing file is elaborated that was not, and separately those under
    which only new files are. `scripts/release claims` runs, first and
    stopping on a failure, the new and changed mutants (#364), then both
    lists. When the first list is not empty it tries it with the new and
    changed mutants alone first (`cargo tauten proofs try`, core mutants
    off), and does not start the gate unless every one gave its expected
    failing theorems. `claims --try` tries the same set. `cargo tauten
    proofs try --mutants` takes the names as separate arguments (a comma
    list is one name no claim lists); `scripts/release` refuses a name with
    a comma.

### A translation file per Rust submodule (#402)

19. **A Rust submodule is a translation file of its own** (`proofs/split.py`).
    A declaration's module is its Rust module path, read from Aeneas's doc
    comment (`[writfold_core::gate::input::every]` is `gate::input`), and
    `gate::input` is written to `Extracted/WritfoldCore/Gate/Input.lean`
    (its own discriminant enums to `Gate/Input/Types.lean`), importing only
    what its declarations name, as every module does. A parent's file
    imports a submodule's only when the parent's declarations name one of
    the submodule's: today no parent names its submodules except `ontology`
    (`ontology::search`), and 9 of the other 15 submodules import their
    parent's file, so "the parent imports the submodule" would be an import
    cycle for them; the umbrella
    `Extracted/WritfoldCore.lean` still imports every file, so an import of
    it keeps working. A submodule and its parent that name each other are
    one file named after the parent (`ontology` with `ontology::search`).
    The split refuses a module path component `types` (reserved for the
    types files), a module path that is a declaration's name (a nested
    function read as a module), and two module groups with one file name;
    every existing check (each declaration byte for byte, source order, the
    instance names, no module importing one written after it) runs
    unchanged. `laws/law_coverage.py` reads the functions of the files below
    `WritfoldCore/` at any depth.

    The theorem files that read a submodule's declarations import its file
    (14 files); 8 of them imported the parent's or a types file only for
    those declarations and now import the submodule's file instead
    (`Outbound`, `Recheck`, `Recorded`, `Direct`, `Round`, `GateInput`,
    `GatePremise`, `Adopt`), so a mutant of what they no longer import does
    not reach them. `Writfold.Core.Conform.outcomeOf_settle` moved from
    `Conform/AdmissionGuard.lean` to a leaf, `Conform/Settle.lean`, so that
    `Conform/Input.lean` (gate inputs) does not import the guard, prose,
    vale and invoke links for one lemma (decision 13).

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
- **Narrower imports narrow cones, not what is checked** (#389). Which file
  holds a declaration and what a file imports decide which cones hold it;
  tauten computes the cones from the imports as before, and Lean checks
  every import list (a file cannot use what it does not import), so a cone
  cannot leave out a file a mutant's build elaborates. No statement or proof
  changed text; the full build and the axiom audit report the same theorems.
- **A core mutant's reuse needs the same bytes it read** (#390). Its verdict
  is reused only when its entry is equal by value, every file of its calculus
  cone is byte-identical and the cone has the same files, and nothing every
  core mutant reads changed; otherwise it calibrates. A calculus file outside
  the cone does not import the mutated file, so it is not rebuilt (the
  passing build's output is copied, as above) and cannot fail under it.
  Every comparison is with the record's commit by content, so reuse is
  transitive across records; a full run calibrates every core mutant.
- **A file per submodule changes where declarations are, not what they
  say** (#402). Every declaration is still byte for byte Aeneas's, checked
  by the split on every extraction, the drift check compares a fresh split
  with the committed one, and Lean checks every import list, so a cone
  computed from the imports cannot leave out a file a mutant's build
  elaborates. The moved lemma keeps its name and text; the axiom audit
  reports the same theorems.
- **A replay decides nothing** (#400, #401). `scripts/lean_bindings.py`
  and `mutant_cones.py --exposed` only print and order; what re-runs is
  still tauten's `binding::fresh` over the inputs it computes, and every
  mutant a ship run selects still calibrates in the gate. The pre-check
  records nothing and only stops a run before it starts; a mutant it misses
  is calibrated in the gate as before, and its misfit fails that run as
  before.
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

Decisions 13 and 15, replayed on the last two release shapes (#389, #390).
Kernel mutants: tauten's cone rule (`scripts/mutant_cones.py`) over the
trees of each shape, with each mutant's recorded `changed`; dev.66 and dev.67
both under the canonical split (decision 12), dev.67 → dev.68 from the
canonical dev.67 tree (d906ca72) to dev.68's (86c4aaba). "After" applies the
same moves and import cuts to both trees of a shape, moving only
declarations the older tree has (a new file keeps what it declares), with
the claim-input re-runs (a claim's `lean:` or `proof:` input, or a new
mutant) taken from the two records and unchanged by the layout. Core
mutants: `laws/core_mutants.py --stale` between the two release commits.

| Shape | Kernel mutants, before | Kernel mutants, after | Core mutants, before | Core mutants, after |
|---|---|---|---|---|
| dev.66 → dev.67 (new kernel `instance`, two calculus files) | 349 of 603 (314 by cone, 35 by claim inputs or new) | 73 (38 by cone, 35) | 183 of 183 | 132 (5 new, 2 entries, 125 by cone) |
| dev.67 → dev.68 (gate inputs, a new calculus file) | 589 of 611 (110 by cone, 479 by claim inputs or new) | 576 (97 by cone, 479) | 200 of 200 | 81 (17 new, 64 by cone) |

On dev.67's shape the 38 left are mutants of `vocab`, `account` and the
types the new `instance` kernel reads: its translation and theorem files
import their modules, so the cones widen, and the calculus change is in the
same cones. On dev.68's shape 471 of the 479 belong to claims whose `lean:`
inputs moved with `gate.input`'s functions, which their proofs use, and the 97 by
cone hold the changed `Extracted/WritfoldCore/Gate.lean` through the
kernels' own translation imports (`delivery`, `pin`, `units`). Over the
dev.68 record, the median cone is 70 files instead of 145 (the sum over
mutants 49484 instead of 80819), and 27 of 129 calculus and theorem files
are in more than half the cones instead of 87 of 117.

Decisions 17 and 18, replayed (#400, #401). `lean:` inputs: the replica of
0.6.0's rule and the narrowed rule over the release trees, each claim's
inputs compared with the older record's claim; "no change" and the new
kernel shapes on today's tree (dev.70: 383 claims, 629 mutants) remove the
kernel's translation and theorem files (and the import lines naming them)
for the tree before, and take every input tauten binds (`lean:`, `proof:`,
the cone) from the two trees.

| Shape | Mutants re-run for `lean:` inputs, 0.6.0 rule | Narrowed rule |
|---|---|---|
| dev.66 -> dev.67 (new kernel `instance`) | 17 | 0 |
| dev.67 -> dev.68 (`gate.input` functions) | 476 | 4 |
| dev.70, no change | 0 of 629 (`cargo tauten proofs --level ship --plan` agrees: 383 fresh) | 0 |
| dev.70 with `instance`, `interpret`, `execution` added (dev.67's shape) | 73 in all: 46 by cone, 10 new, 17 `lean:` | 56: 46 by cone, 10 new |
| dev.70 with `gate.input` added (dev.68's shape) | 576 in all | 496, of which 484 by cone |

The `uses` control replayed on the gates' own reports: 0 used declarations
unbound under either rule, on the dev.66 tree (2433 theorems) and the dev.70
tree (2603); mean `lean:` inputs per claim 277.5 -> 171.4 and 179.5 -> 109.9.
On dev.68's shape the cone, not the binding, then dominates: `gate::input`
is a submodule, so its declarations go into the shared
`Extracted/WritfoldCore/Gate.lean`, in the cone of 484 mutants; a
submodule's own translation file is a follow-up for `proofs/split.py`
(decision 19).

`mutant_cones.py --exposed` between release trees, with the older record:

| Shape | Existing file newly elaborated | Only new files | The dev.70 misfits |
|---|---|---|---|
| dev.66 -> dev.67 | 0 | 278 of 594 | |
| dev.67 -> dev.68 | 0 | 282 of 603 | |
| dev.68 -> dev.69 | 0 | 269 of 611 | |
| dev.69 -> dev.70 | 42 | 254 of 616 | all four in the 42 |

Every mutant whose cone merely moved would be most of each run (509 to 607
of about 600 had a cone file change bytes; 278 to 576 gained a file), so
trying them before the gate would nearly double it. The 42 are the shield
case; the pre-check on dev.70 would have tried them and the 18 new or
changed mutants: about 4 to 5 minutes of extraction, build and audit (146 to
285 s in the dev.70 logs) and at most 60 mutants on 16 workers (about 4
minutes), instead
of a 67-minute run that recorded nothing. Keeping the passing calibrations
of a failed run (#401's second option) needs tauten to bind that cache to
the inputs; its side file is per snapshot commit, and the fix is a new
commit.

Decision 19, replayed (#402) on today's tree (v0.6.0-dev.71, its record:
383 claims, 629 mutants) with dev.68's shape, as above: the tree before is
today's without `gate::input`'s declarations and its two theorem files. With
the submodule files, each mutant's recorded `changed` is taken to its
submodule's file (113 of 639 results). Re-runs by both `lean:` rules, the
narrowed one being the rule once tauten narrows it (decision 17):

| dev.71 with `gate.input` added | 0.6.0 rule | Narrowed rule |
|---|---|---|
| one file per top-level module (before) | 576 (101 by cone alone) | 496, of which 484 by cone |
| a file per submodule | 518 | 229, of which 217 by cone |
| and `outcomeOf_settle` in a leaf | 511 | 153, of which 141 by cone |

The 141 left are the mutants whose cone holds a file the new kernel's
translation or theorem files import (`Gate.lean`, `Gate/Premise.lean`,
`Pin`, `Command`, and through `Writfold/GatePremise.lean` the plan premise
proofs): they gain `Gate/Input.lean`, `Writfold/GateInput.lean`,
`Writfold/Conform/Input.lean` and `Calculus/Inputs.lean`, which a real new
kernel's mutants bring in the same way. Cones over the dev.71 record (639
mutant results): median 69 files before, 55 after; sum 52902, 44399;
`Gate.lean` in 505 cones, 476; `Command.lean` 505, 153; `Verdict.lean` 520,
263; `Delivery.lean` 280, 196; `Guard.lean` 405, 325; `Plan.lean` 372, 315.
`mutant_cones.py --stats`: 239 Lean files and 96 translation modules before,
262 and 118 after; median cone per module 61, 54.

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
- 2026-12-04: decisions 13 to 16 added for #389 and #390 (same milestone).
  How reuse stays bound to identical inputs: kernel mutants are still bound
  by tauten's own rule (decision 1) to every byte of their cones; what
  changed is only which files a cone holds, computed by tauten from import
  lines Lean checks, and every moved declaration is the same text under the
  same name (4535 names, 3670 audited theorems, 1663 required claims, as
  before). Core mutants were bound to every calculus file and now to their
  own cone, compared byte for byte with the record's commit, with the
  entry compared by value and every input they share (the Lake pins, the
  image, `gate.sh`, `lean_build.py`, the rest of `laws/core_mutants.py`)
  forcing all of them; the soundness argument is the one kernel mutants
  and the copied build (#363) rest on. The explain mode decides nothing.
  The moves change the bytes of 29 theorem files and the umbrella and add
  12, and `proofs/gate.sh` changed, so the next claims run re-calibrates
  every mutant once. Checked in `writfold-proofs:tauten` (10 CPUs): `lake build
  Writfold Calculus Audit` (1995 jobs), axiom audit ok.
- 2026-12-05: decisions 17 and 18 added for #400 and #401 (same milestone).
  Nothing a claims run records changes: no gate input, no file under
  `proofs/` and no tauten pin moved, so the next ship run reuses as before.
  The `lean:` binding is tauten's rule and is narrowed only upstream: the
  narrowed field rule is asked of tauten with the replay's evidence (the
  `uses` control's 0 misses on two trees, the re-runs above); moving the
  pin to a tauten that has it changes every claim's `lean:` keys once (a
  full re-calibration) and is the owner's OK. Assurance of what lands here:
  `lean_bindings.py` is a replay checked against the records (keys and
  fingerprints equal for every claim of dev.68 and dev.70) and decides
  nothing; the pre-check and the wider first phase change only which
  mutants run first or whether a run starts, never what a passing run
  calibrates or records (decision 9's argument). Not done: a translation
  file per Rust submodule (dev.68's shape is then bound by cone), and a
  cache of a failed run's passing calibrations, which needs tauten.
- 2026-12-05: decision 19 added for #402 (same milestone). Assurance: no
  declaration changes text (the split's byte-for-byte check, and the drift
  check against a fresh split), only which file holds it and what the
  files import, which Lean checks; the moved lemma keeps its name. Checked
  in `writfold-proofs:tauten` (8 CPUs): drift clean (118 modules), `lake
  build Writfold Calculus Audit` (2030 jobs), axiom audit ok with the same
  3811 theorems and 1748 required claims and the same `AXIOMS` lines as
  before; 17 kernel mutants across modules (two of `gate::input`, and
  `gate::premise`, `gate`, `plan::round`, `plan::premise`, `plan::recheck`,
  `guard::call`, `guard::require`, `delivery::outbound`, `ontology`,
  `ontology::candidates`, `verdict::recorded`, `verdict::locate`,
  `command::direct`, `policy::repin`, `catalog`) each broke exactly their
  named theorems, each `changed` now the submodule's own file. `split.py`
  and 52 translation files changed, so the next claims run re-calibrates
  every mutant once.
