---
rfc: "2026-12-14-decision-drift"
title: "What was accepted and what the citations say, even past the fifth"
status: accepted
implementation: complete
authors:
  - codex
created: 2026-12-14
updated: 2026-12-15
issue: "https://github.com/writfold-dev/writfold/issues/422"
milestone: "v0.6.0-dev.78"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: What was accepted and what the citations say, even past the fifth

## Proof obligations first

Keep three questions separate. Which state did the author record? Does the
design still match the revision accepted? What do the available checks say
about the citations **in the file now**? None asks whether the author was
right. This is a read of one decision, not a new way to accept one.

### Pure boundary

In `crates/writfold-core/src/readings.rs`, extract these operations with
Charon/Aeneas. These are obligations, not results. Use `guard::Fact`
(`Met`, `Unmet`, `Unknown`) for both comparisons, **not** a combined score.

- `readings::binding(workflow: Workflow, recorded: Option<&[u8]>, present: Option<&[u8]>) -> Binding { matches: Fact, partial: bool }`.
  `Earlier` (missing version or 2), `V3`, `Other` (including an unresolved
  read). `None` recorded means absent; a present but invalid field is
  `Some([])`. Compare only V3 with both byte strings present and nonempty,
  by `pin::revision`: held → unchanged, moved → changed. Otherwise
  unavailable. Only `Earlier` with no recorded field is an expected absence;
  every other unavailable comparison is partial.
- `readings::evidence(seen: &[Option<Verdict>], cut: bool, details: usize) -> Evidence { current: Fact, empty: bool, partial: bool, fresh: usize, stale: usize, unknown: usize, unchecked: usize, omitted: usize }`.
  One entry per examined occurrence. `None` means unchecked; for `Some v`
  use `revision::current(v)` unchanged: fresh → yes; changed, gone, moved,
  renamed, expired → no; unverifiable, marked, due → unknown. Count the
  four disjoint classes (yes, no, unknown verdict, no verdict). `cut` means
  the universe may extend beyond the supplied entries. `details` counts
  occurrences selected for detail, not continuation lines or page rows.

Reuse `Premise.revision_spec`, `Premise.revision_held_iff`,
`Premise.revision_moved_resolved`, `Conform.pin_revision_implements` and
`Revision.current_spec`, `Conform.current_implements`,
`Conform.current_keeps_state`. Neither the lifecycle nor a display flag is
an input to either comparison. Use the existing `why::live` answer set
(accepted, applied, verified, landing) at all three sites; no new state,
transition, ranking or successor rule.

### Lean claims and calibration

Names below are under `Writfold.Core` in `proofs/Writfold/Drift.lean` and
`Conform/Drift.lean`. Quantify over **every** translated input, including
empty slices, arbitrary byte strings, `cut` with an empty prefix and
`details > seen.len()`. Prove `Drift.binding_total` and
`Drift.evidence_total` without premises, including loop/index arithmetic.
Make each `_spec` the full output equation against an independent Lean
model; derive the other claims from it. For `proofs/mutants.py` the exact
failure target of **every binding mutant** below is
`Writfold.Core.Drift.binding_spec` alone; for **every evidence mutant** it
is `Writfold.Core.Drift.evidence_spec` alone. The rows identify the
property each mutation violates, not additional build failures.

| Theorem | Required statement | Mutant and what it changes |
|---|---|---|
| `Drift.binding_spec` | Exact table above; changed iff V3 and two nonempty, unequal revisions; unchanged iff the same conditions with equal revisions | `drift-different-held` accepts unequal bytes; `drift-earlier-compares` compares across domains |
| `Drift.binding_unresolved` | Absent, empty, unreadable or wrong-domain input gives neither unchanged nor changed | `drift-absent-held` trusts a missing pin; `drift-unread-moved` calls missing material changed |
| `Drift.binding_partial_iff` | Partial iff unavailable and not the earlier-absent case | `drift-invalid-legacy` excuses a broken V3 binding; `drift-legacy-fault` penalizes earlier absence |
| `Drift.evidence_spec` | Exact four list counts, summing to length; `empty ↔ !cut ∧ seen = []`; `partial ↔ cut ∨ unknown > 0 ∨ unchecked > 0` | `drift-unchecked-fresh` counts a miss as fresh; `drift-due-stale` counts due as changed; `drift-cut-empty` calls a cut empty; `drift-cut-whole` omits cut from partial |
| `Drift.current_iff` | Met iff uncut, nonempty and every entry `Some Fresh`; Unmet iff a negative verdict occurs; otherwise Unknown | `drift-empty-current` admits an empty list; `drift-cut-current` trusts a fresh prefix |
| `Drift.witness_survives_gap` | A negative anywhere forces Unmet even beside a miss or cut, without clearing partial | `drift-gap-hides-stale` returns Unknown before counting a later failure |
| `Drift.detail_independent` | Omitted = length minus details (natural subtraction); varying details changes no other field | `drift-drop-tail` stops judging at details; `drift-omitted-zero` hides the balance |

Link both functions in `laws/laws.toml`, using the existing
[calculus](../writfold/laws.md), not a new lifecycle:

- `Conform.drift_binding_implements`: `factTri matches` equals
  `Calculus.settle Calculus.Tri.words resolved true comparison` (A/R),
  resolved exactly in the comparable case above, comparison yes for byte
  equality and no otherwise. Transfer `unresolved_never_judged`.
- `Conform.drift_evidence_implements`: `factTri current` equals
  `Calculus.universal false members` (U). Map each yes/no to a judged
  member with its answer, each unknown or miss to a remainder; append one
  remainder if cut. `partial` is the negation of `Calculus.whole` on their
  tags. Use `universal_yes_iff`, `universal_no_of_witness`,
  `remainder_never_whole` and `empty_never_yes`. A cut marker is not a
  counted citation.
- `Conform.drift_keeps_history`: for any `Calculus.Reading S`, refreshing
  with either result keeps state and manner (`Reading.refresh_keeps`, T).
  No judgment of truth, revocation, or automatic re-acceptance follows.

**Assumptions, tested not proved.** The adapter supplies a unique record at
one snapshot or reports that it could not. It validates digest syntax,
projects the same material as the writer,
enumerates the right occurrences exactly once, passes the actual effective
verdict or absence, signals every cut and counts selected details correctly.
The proofs cannot detect a caller passing only five entries with `cut=false`
or an author rewriting both material and pin. Neither the actor nor the
recorded digest is authenticated. SHA-256, Git, parsing, SQLite, cache identity,
clock, IO limits, grouping and text/JSON delivery are outside Lean. Exercise
them below, including a test that fails if the caller takes five first.

## Reproduction and motivation

In an isolated Git KB with the published Linux musl `writfold 0.6.0-dev.75`
(`700301580e20`), create `kb record decision --title Probe --target-source demo`
with a short `--why`, fill Research, two Alternatives and the Acceptance
gates table. Put six lines in Evidence, `⟦cite kind=proposal id=decision/r1 state=draft⟧`
through `r6`, each naming a different local draft. Run
`kb status ID --set proposed` and `kb status ID --set accepted --by ops`.
Commit. Change only r6's state to proposed. Observed:

| Command | Result before this change |
|---|---|
| `kb stale PATH` (decision file) | r6 `[changed]`, `checked=6 stale=1`, exit 2 |
| `kb why ID`, also `--json` | five fresh `cite` entries, no sixth or warning, `coverage=complete shown=1 omitted=0`, empty JSON counts, exit 0 |
| `kb context ID --budget-tokens 35` | only the accepted body fit; `omitted=1 stale=1`, cursor, exit 2 |
| `kb index rebuild`, then `kb why ID` | six cached verdicts retained; same five fresh and exit 0 |

The published reader did **not** explicitly say “all fresh”. At `38428775`,
[`why`](../../crates/writfold-kb/src/verbs/why.rs) takes five *before*
`Session::shown` and counts flags on those lines (even `recorded` can count).
`context` instead sorts non-fresh rows then truncates them, counting the
retained rows. Neither count describes the decision's evidence universe.
And [`write/decide.rs`](../../crates/writfold-kb/src/write/decide.rs)
already writes the acceptance pin; the readers never compare it.

## Behaviour and design

`kb why` attaches both readings to **each live answer**, after the existing
successor walk. `kb context` does so for its primary live decision only;
`kb status` (read) adds only the acceptance comparison for that primary.
Not for neighbours, drafts, trackers, secondary hits or writes. Keep the
answer and rationale even when they differ from what was accepted.
Illustrative continuations for the reproduction, before the five details:

```text
decision proposal/decision/… [accepted] Probe @PATH:6
  acceptance: unchanged @PATH:25
  evidence: cached stale scanned=6 fresh=5 stale=1 unknown=0 unchecked=0 omitted=1 cut=no @PATH:6
  next: first omitted @PATH:52; writfold kb stale PATH
```

In `more`, use labels `acceptance`, `evidence`, `next` with the same source
positions. Acceptance `status` is `unchanged|changed|unavailable`; include
`reason` when unavailable (`legacy`, `missing`, `invalid`, `unsupported`,
`unreadable` or `limit`). Show both revision IDs on mismatch (`recorded`,
`present`). Evidence `status` is `fresh|stale|unknown|none` (empty → none,
else the three-valued result), `basis=cached` including usable recorded
checks, integer counts as above and boolean `cut`. No citations is not
positive evidence. Fresh is only what the available verdicts said, not a
new observation or a claim about today's remote. Keep each detailed
verdict's provenance and the existing pinned-record continuations.

### Binding and scope of the read

- Read the decision once for material and rationale. Check its ID/path
  against the unique `claims` row and its bytes against `files.sha256` at
  the session pin. A behind index, duplicate claimant, read race or missing
  file supplies no resolved snapshot: unavailable, evidence cut, partial;
  never substitute another claimant or the successor's bytes. Preserve
  existing unknown/refused handling when no primary resolves at all.
- Parse with `writfold_sources::documents::parse_document`. Compare the
  recorded `accepted_revision` only to `MaterialIdentity::Design` from
  [`material_revision`](../../crates/writfold-sources/src/material.rs):
  `design-v3:` plus exactly 64 lowercase hexadecimal digits. `DesignRevision`
  alone accepts any nonempty string. Do not compare the whole-file Git blob,
  `updated`, a `binding_*` value or an unprefixed workflow-2 digest. The
  codec includes title, target source, preamble and ordered sections such
  as Evidence and Why, but not bookkeeping or the Decision log. A failed
  projection is not a mismatch and need not hide independent citation facts.
  Never mint a missing pin. The `decided:` line's existing `updated`/`created`
  fallback is not proof of when acceptance occurred; do not use it to bind.
- Read indexed occurrences by `(path, ord)` in file order, including repeats
  and malformed tokens, excluding illustrative ones. Use `Session::shown`
  once each (checked-kind aging, store fallback, recorded provenance);
  map an unrecognized or unreadable verdict to `Unverifiable`, no cached
  observation to `None`. A fault in the effective view or a failed
  enumeration is a cut, never an empty success.
  Do not start checkers, fetch or refresh checks. For `--at COMMIT` compare
  only material and binding from that tree; keep the existing **no citation
  verdicts** rule, no current cache, no evidence roll-up or new penalty for
  not checking, and no command implying `stale` can check that past tree.

### Three different limits

1. **Work.** Per answer in existing result order use `W = impact::work()`
   (`WRITFOLD_KB_WORK`, default 100,000) independently for at most W decision
   files and W raw citation entries total. Limit new material reads to 4 MiB
   per file (bounded read with one byte of lookahead). Fetch by indexed path
   and ordinal, at most remaining room plus one per file, **before** filtering
   illustrative rows; inspect the extra row only for overflow. No full
   `effective::cites` allocation, `COUNT(*)` of the tail or second scan via
   `cached_verdicts` for the decision. Preserve dossier results separately;
   neither dossier nor graph neighbours can satisfy this account. Beyond a
   limit say `limit` for unexamined material and `cut=yes` for incomplete
   evidence. Counts then describe the examined prefix only; print `unscanned=unknown`
   (JSON `null`), not a guessed total. A known stale witness still stands.
2. **Detail.** Keep `why`'s first five; keep `context`'s severity-ordered
   non-fresh detail rows, at most five across home files. Count selected
   details for the decision only. `evidence.omitted` is scanned minus those
   selected, not unchecked, not the unscanned tail. When details are omitted
   or the scan stops, name the file and first omitted line if known. Read
   the file for **all tokens**, including fresh ones. To inspect non-fresh
   rows run `writfold kb stale PATH` explicitly (shell-quote the path; may
   run configured checkers and update the cache), paging with its cursor.
   `--cached` avoids checker starts but is not a cache refresh. For a work
   cut retry by exact ID with a larger W. Never re-run `why` expecting its
   cursor to reveal citation six.
3. **Page.** The summary and recovery line belong to the decision row group
   before budgeting, not to a later page of details. Keep the existing
   trailer `omitted`, `cursor` and `needs` for whole rows only. In text and
   `trailer.counts` carry nonzero `acceptance_changed`, `acceptance_unavailable`,
   `stale`, `evidence_unknown`, `unchecked`, `evidence_omitted`, `evidence_cut`
   across the answer, before paging (`evidence_cut` counts cut files).
   Count each decision's stale occurrences once, not flags or receipt labels;
   preserve separate dossier contributions without double counting. If no
   group fits, a single bounded note gives the first affected file and retry
   by ID or source path, even above the maximum budget.

Use the [shared exit contract, §§3.1 and 11.4](../writfold/kb-v1-design.md):
a known change or stale witness flags exit 2; invalid/missing V3 binding,
unsupported comparison, failed read, unknown/unchecked evidence or work cut
sets partial and exits 2, even with a witness. A legacy record without a
binding still answers `[accepted]`, explicitly `unavailable (legacy)`;
that absence alone does not change exit 0. Neither display omission nor
zero citations alone makes a complete read partial. Keep other reasons for
2, errors (1) and refusals (3). Exit 0 is not a trust decision.

### Claims register and IO acceptance

Add to the [register](../guide/assurance.md#claims-register) on wiring:

| Word | Referent and resolver | Universe and remainder | Site and posture |
|---|---|---|---|
| acceptance comparison | resolved decision file at session pin, writer's material codec | one recorded design and one projection; unavailable with reason | `why`, primary `context`/`status`; diagnostic only |
| evidence currency | that file's occurrences, effective reader at session time | all non-illustrative citations; unknown, unchecked, omitted and cut on summary and trailer | `why`, primary `context`; report gaps, never authorize |

Exercise text **and** JSON with exit codes in `crates/writfold-kb/tests`
(`decision_states.rs`, `earlier_records.rs`, `record_revisions.rs`,
`golden.rs` and a focused `decision_drift.rs`):

- Real proposed → accepted write; unchanged immediately, after `updated`,
  actor/log edits and applied/verified bookkeeping; changed on title, target,
  rationale or token edits. Test changed + all fresh, unchanged + stale,
  changed + stale + unchecked, earlier absence + stale, no citations.
  Check original actor, pin, state and log bytes survive every read.
- Earlier absent versus V3 absent, blank, malformed hex, unsupported version,
  duplicate field/claim, oversized or unreadable file, mismatched snapshot.
  No unsupported binding silently becomes legacy or changed. Test `--at`
  before and after a material edit against a contrary work tree and cache.
- Reproduce above; separately seed only the first five checks. Six fresh
  → omitted 1, exit 0; sixth changed → stale 1, omitted 1, exit 2; sixth
  unchecked → unchecked 1, omitted 1, partial exit 2. Also exercise a due
  or unverifiable sixth, recorded fresh without false stale, malformed,
  repeated and illustrative tokens, six stale details and a separate dossier.
  Use a checker spy to show passive reads never execute it.
- Test exact W and W+1, a stale prefix before a cut, two decisions sharing
  W, exact row fit, a page without details, no fit and cursor recovery.
  Assert lookup bounds and run the suggested recovery. Rebuild with cache
  retained and repeat in a fresh clone without it: same material verdict,
  missing checks explicitly unchecked, never fabricated parity. Replacing a
  token at the same ordinal must not reuse its old check.

## Compatibility, rollout and handoff

No new write, record, token, index authority, protocol or TLA+ change. Older
binaries simply lack these warnings. Raising five or rechecking on every
read would respectively move the bug or change the passive reader contract.
For dev.78 land the kernels, register links, regenerate the laws and assurance
tables and pass the proofs gate (drift, `lake build`, axiom audit, calibrated
mutants) **before wiring**. Then wire the shared read, test the boundaries,
update the JSON, feedback, earlier-record and changes guides and qualify
quality and unit on `main`. No benchmark programme.

**Next: [#139](https://github.com/writfold-dev/writfold/issues/139)** needs
its own proof-first decision. Feed it the resolved decision ID, path and
snapshot before the row cut. A material digest is **not** an endpoint blob.
Its declared-conflict notice and scan remainder must survive independently
of these two readings and of the other body's rank or budget. Neither a
fresh reading nor a `disputed` link status by itself establishes agreement
or contradiction. It owns relation semantics, scope, origin and missing
endpoints; test one body with all three signals. No conflict scan, lesson
admission, or `find` expansion here. The [30 November split](https://github.com/writfold-dev/writfold/issues/139#issuecomment-7292808812)
puts replacement and pinned history in [#256](2026-12-03-record-revisions.md),
not a second resolver. [#369](https://github.com/writfold-dev/writfold/issues/369)
keeps token authoring and broader revision continuations.

## Decision log

- 2026-12-14: Accepted for #422 under the standing owner policy. Reuse the
  writer's projection and the passive verdict reader; separate work, detail
  and page limits. [PR #142](https://github.com/writfold-dev/writfold/pull/142)
  is draft background only; this decision does not adopt its proposals.
- 2026-12-14: Use `readings` as the Rust module name. Calling it `drift`
  changed Aeneas's shared discriminant order for two unrelated `Verdict`
  types. Keep the `Drift` proof names and all obligations unchanged.
- 2026-12-14: The joint gate recorded 404/404 claims (`6e9db6fc`) before
  wiring. `verbs/decision*` now separates comparison, passive evidence and
  selected detail. All 17 CLI cases in `apps/writfold/tests/decision_drift/`
  passed with the disputes adapter, including the sixth citation, exact-fit
  retry, changed snapshot and historical locators without present verdicts.
  The occurrence query test checks the indexed seek and raw lookahead.
- 2026-12-15: Reproduced a concurrent refresh changing the evidence and
  trailer under a prior session's pin. Read the stored pin, indexed facts
  and scope counts in one transaction. A moved or unreadable pin gives
  `index-pin-unavailable`, partial coverage and no contested verdict. This
  is a tested database boundary, not a filesystem snapshot guarantee.
- 2026-12-15: The checked-kind lookup inside `Session::shown` could scan
  and sort the citations for each token even with bounded enumeration.
  Schema 8 adds a raw-token index. Seek the exact occurrence first, then
  reuse fallback positions for unchanged database views. Preserve the
  checker, occurrence and receipt ordering. The SQL plan, invalidation,
  duplicate occurrences and schema 7 cache carry-over are tested, not proved.
