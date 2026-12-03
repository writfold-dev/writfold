---
rfc: "2026-12-03-record-revisions"
title: "Record revisions and replacement: a citation of a record at the revision it read, and a replaced record's successor"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-12-03
updated: 2026-12-03
issue: "https://github.com/writfold-dev/writfold/issues/256"
milestone: "v0.6.0-dev.65"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Record revisions and replacement

A citation of a KB record names the record, not the revision that was
read, so a decision rewritten under the same `accepted` state still reads
`fresh` wherever it is cited. A replaced record names its successor in
`superseded_by`, but nothing says when that chain has a gap, a cycle or a
branch, and `status` can name a "live successor" that is itself
superseded. This RFC lets a `kind=record` or `kind=proposal` citation pin
the revision it read, with the pin Writfold already has (the premise pin
of #257: the Git blob of the record's file), makes `stale` say whether the
record moved since with the verdict words it already has, and makes every
reader keep a record's state and the reading's currency apart, give the
route to the text that was read (`--at COMMIT`, #43) and name a replaced
record's successor only when the chain tells one.

**No new law, no second pin format, no new verdict word.** A pinned
citation is the premise pin written in a token (`blob=`, a field every
citation token already parses). The route to the old text is `--at
COMMIT`. The kernels are proved and linked to `Calculus.settle` (law A),
`Calculus.Reading.refresh` (law T), `Calculus.resolve` (law R),
`Calculus.account` and `Calculus.universal` (law U).

## Proof obligations (calculus first)

Proved and calibrated on this RFC's branch before any verb was wired. The
theorems are in `proofs/Writfold/Revision.lean` and
`proofs/Writfold/Conform/Revision.lean`.

### The laws it touches

Nothing under `proofs/Calculus` changes.

| Law | What it says here | Where it is discharged |
|---|---|---|
| A (asset boundary) | a verdict about a cited revision needs that revision compared; a present revision that cannot be read supports no verdict | `Calculus.settle` through `revision_cited_implements`; `Calculus.unresolved_never_judged` through `cited_unread_unknown` |
| R (referents) | the text of a record at a revision is a referent: the present file when the pin holds, else a commit of this clone that holds it, else unresolved; a revision not in the clone is unknown, never the successor's text | `Calculus.resolve` through `old_implements`; `Calculus.resolve_one_mem` through `old_never_successor`; `Calculus.unresolved_unknown` through `old_unresolved_unknown` |
| T (transitions) | state and currency stay two fields: a reading's currency comes from the citation's verdict alone and never changes its state or manner; `superseded` is final in `Life.decision` (`final_stays`), so a replaced record never reads as its own current answer | `Calculus.Reading.refresh_keeps` through `current_implements`, `current_keeps_state`; `Calculus.Life.final_stays` with `replaced_never_itself` in `superseded_never_itself` |
| U (universal words) | "the current successor" claims every link of the chain resolved; a chain with a gap, a cycle, a branch or a cut walk has a link left over and tells no successor | `Calculus.account` through `hop_implements`; `Calculus.universal` through `successor_implements`; `Calculus.remainder_never_whole` through `successor_gap_never_told` |

### Kernels

All in `crates/writfold-core/src/revision.rs`, pure and IO-free, named one
by one in the Charon `start_from` list.

- **`revision::cited(state: Option<Option<bool>>, pinned: Pin) -> Verdict`.**
  `state` is the fact a state comparison observes (`None` gone,
  `Some(None)` no status, else whether the cited state is the present one;
  no `state=` counts as equal, as today). `pinned` is `pin::revision`
  (reused unchanged) of the cited blob against the record's present one.
  Away from the cited state the answer is `verdict::observed` of the state,
  as today; at it, `Held` is `Fresh`, `Moved` is `Changed`, `Unreadable`
  (or `Aged`, never produced) is `Unverifiable`. Link: `implements =
  "Calculus.settle"`, `revision_cited_implements`.
- **`revision::current(said: Verdict) -> guard::Fact`.** Whether a reading
  still holds: `Met` for fresh, `Unmet` for changed, gone, moved, renamed
  and expired, `Unknown` for unverifiable, marked and due: the existing
  dictionary `verdictTri`. The record's state is not an input. Link:
  `implements = "Calculus.Reading.refresh"`, `current_implements`.
- **`revision::old(pinned: Pin, in_clone: bool) -> Old`.** Where the cited
  revision's text is read: `Here` when the pin holds; else `Earlier` when a
  commit of this clone holds it at the record's path; else `Unresolved`.
  Link: `implements = "Calculus.resolve"`, `old_implements`, over the
  candidates "the present file" (level 1, only when held) and "a commit of
  this clone" (level 0); the successor is never a candidate.
- **`revision::hop(link: Hop) -> account::Member`.** One link of a
  replacement chain: `Judged` when it named one ID that exactly one record
  answers (`One`), `Remainder` for `Missing`, `Branch`, `Revisit` and
  `Cut`. Link: `implements = "Calculus.account"`, `hop_implements`.
- **`revision::successor(links: &[account::Member]) -> Successor`.** No
  link: `Itself`; every link judged: `Told`; otherwise `Unknown`. It calls
  the proved `account::whole` (reused unchanged). Link: `implements =
  "Calculus.universal"` (empty universe allowed: a record that is not
  replaced is its own answer), `successor_implements`.
- **Reused unchanged:** `pin::revision` (the premise pin), `account::whole`,
  `verdict::observed`, and `decision::step` (the decision table, whose
  `superseded` row is final, linked to `Calculus.Life.way`).

**Why kernels and not the shipped ones alone.** `pin::revision` already
compares revisions, but a citation's verdict combines it with the state
comparison, and the combination is a decision (`changed` from the state
must survive a held pin; an unreadable revision must not hide a state
change). The chain walk in `why` and `status` stopped silently at a gap
and followed the first of two records that claim one ID; whether a
successor is told is a universal word and belongs to law U.

### Theorems

All proved; every `total` claim is hypothesis-free.

| Theorem | Statement |
|---|---|
| `Revision.cited_spec` | `revision.cited s p ⦃ v => v = citedOf s p ⦄`: at `some (some true)`, `Held ↦ Fresh`, `Moved ↦ Changed`, `Aged`, `Unreadable ↦ Unverifiable`; elsewhere `observedOf (.State s)` |
| `Revision.cited_held_refines` | `revision.cited s .Held ⦃ v => v = observedOf (.State s) ⦄`: a held pin is today's answer for every state |
| `Revision.cited_unresolved` | at the cited state an unreadable revision is `Unverifiable` |
| `Revision.cited_fresh_needs_held` | `v = .Fresh → s = some (some true) ∧ p = .Held` |
| `Revision.cited_changed_told` | `v = .Changed → s = some (some false) ∨ (s = some (some true) ∧ p = .Moved)` |
| `Revision.cited_total` | `revision.cited s p ⦃ _ => True ⦄` |
| `Revision.current_spec`, `current_met_iff` | the table; `Met ↔ v = .Fresh` |
| `Revision.old_spec`, `old_here_iff`, `old_unresolved`, `old_total` | the table; `Here ↔ p = .Held`; `p ≠ .Held → old p false = Unresolved` |
| `Revision.hop_spec`, `hop_judged_iff` | the table; `Judged ↔ h = .One` |
| `Revision.successor_spec` | `Itself` when no link, else `Unknown` when `Remainder ∈ links`, else `Told` |
| `Revision.successor_gap_unknown` | `Remainder ∈ links → Unknown`, whatever the links before it |
| `Revision.successor_told_iff`, `successor_itself_iff` | `Told ↔ links ≠ [] ∧ Remainder ∉ links`; `Itself ↔ links = []` |
| `Revision.replaced_never_itself`, `successor_total` | `links ≠ [] → s ≠ Itself`; total |
| `Conform.revision_cited_implements` | `v = Calculus.settle verdictWords (revisionResolved s p) true (revisionSaid s p)` |
| `Conform.cited_unread_unknown` | the cited state and an unreadable revision give `verdictWords.unknown` (`unresolved_never_judged`) |
| `Conform.current_implements` | for every reading `r`, `Reading.refresh r (factTri f) = { r with current := verdictTri v }` |
| `Conform.current_keeps_state` | the refreshed reading's state and manner are `r`'s (`Reading.refresh_keeps`) |
| `Conform.old_implements` | `o = routeOf (Calculus.resolve (texts p c))` |
| `Conform.old_never_successor` | `Calculus.resolve (texts p c) ≠ .one .successor` |
| `Conform.old_unresolved_unknown` | `p ≠ .Held → Calculus.about (Calculus.resolve (texts p false)) j = .unknown` |
| `Conform.hop_implements` | `memberOf m = Calculus.account (hopRead h) false false` |
| `Conform.successor_implements` | `successorTri s = Calculus.universal true (chainAccount links)` |
| `Conform.successor_gap_never_told` | `Remainder ∈ links → successorTri s ≠ .yes` (`remainder_never_whole`) |
| `Conform.superseded_never_itself` | `Life.decision.change .superseded t a = .refused` and, for a chain with a link, `s ≠ Itself` |

### Mutants

Each must break exactly the theorem named (calibrated with
`proofs/mutants.py --only …`).

| Mutant | Site | Breaks |
|---|---|---|
| `cited-revision-unread-fresh` | an unreadable revision reads `Fresh` | `cited_spec` |
| `cited-revision-unread-changed` | an unreadable revision reads `Changed` (law A) | `cited_spec` |
| `cited-moved-fresh` | a moved revision reads `Fresh` | `cited_spec` |
| `cited-pin-hides-state` | the pin decides on a changed state too | `cited_spec` |
| `current-unknown-met` | an untold verdict reads current | `current_spec` |
| `old-unresolved-earlier` | a revision no commit holds reads `Earlier` (law R) | `old_spec` |
| `old-moved-here` | the present file stands in for a moved revision | `old_spec` |
| `hop-gap-judged` | a missing link counts as resolved (law U) | `hop_spec` |
| `successor-skips-whole` | a chain with a link left over tells a successor | `successor_spec` |
| `successor-broken-itself` | a broken chain reads as the record itself | `successor_spec` |

### Tested and unproved

- Reading `blob=` from a `kind=record` or `kind=proposal` token (the token
  parser, unchanged) and lower-casing it.
- Finding the record a citation names (the index: by `path=`, or
  `proposal/<id>`), hashing its work-tree file (`git hash-object`, the
  premise pin's own helper), and finding a commit that holds the cited
  blob at the record's path (`git log --all --find-object`, one spawn,
  `writfold_runtime::git::kb_revision_commit`, unit-tested on its parser).
- Walking `superseded_by` (`crates/writfold-kb/src/revision/chain.rs`):
  the list, `proposal/` prefixing as `why` always did, the `claims` count,
  the bound of 16 links.
- Rendering the `record:`, `old:`, `successor:` and `via:` lines and their
  JSON keys.
- `crates/writfold-kb/tests/record_revisions.rs`: a pinned citation of an
  accepted decision whose text moved reads `changed` with `revision a → b`,
  a `record: … [accepted] !stale` line (JSON `status: accepted`, `current:
  no`), an `old:` line whose `--at` route answers with the cited record;
  a pinned citation of a proposed record reads `current: yes`; a blob no
  commit holds reads `[unresolved]` and the `old:` line never names the
  successor; an unpinned citation reads exactly as before; a chain with a
  gap, a cycle and a branch each read `successor unknown` in `status`, and
  `why` does not answer through a gap. Replacing `revision::pinned`'s call
  with the unpinned verdict fails the first test.

### Claims register

| Word | Referent (chosen by) | Universe | Remainder printed as | Theorem |
|---|---|---|---|---|
| `changed` on a pinned record citation | a KB record at the blob the token pins (the index: `path=`, or `proposal/<id>`; the file's blob in the work tree) | the record's state and its file's bytes | `unverifiable (the present revision of PATH cannot be read here)` | `revision_cited_implements` (`Calculus.settle`) |
| `current` (`record:` line, `!stale`) | the cited record's reading (the citation's verdict) | the one citation | `!unknown`, `current: unknown` | `current_implements` (`Calculus.Reading.refresh`) |
| `old: … at COMMIT` | the cited revision's text (the present file, then a commit of any ref of this clone that wrote the blob at the record's path) | this clone's refs | `old: <blob> [unresolved]`; never the successor | `old_implements` (`Calculus.resolve`) |
| `live successor`, `successor:` | the last record of the `superseded_by` chain (the index's `claims`) | every link of the chain, at most 16 | `successor unknown: <why>`, `!successor-unknown` | `successor_implements` (`Calculus.universal`) |

**Site:** `kb stale` (judges and prints), `why` (cached verdict, its
`cite:` lines and its chain), `status` (the chain). Nothing is refused; a
citation only reads stale.

## Motivation

Shipped: a `kind=record` or `kind=proposal` citation compares its `state=`
with the record's status (`changed` when they differ, `gone` when the
record is); a plan step and a gate can pin a record's revision (premise
pins, dev.52, dev.57) and adopt a moved one (dev.58); `--at COMMIT` answers
from the KB's files at a commit (dev.61). What is missing: a citation in
prose (a decision's rationale citing another decision, a status file
citing the decision a project follows) still says only "this record, in
this state". A rewritten rationale under the same state, the case premise
pins were built for, is invisible there. And a replaced record's chain is
walked without saying when it is broken.

## Behaviour

Built in v0.6.0-dev.65 (as-built notes below). Outputs are shapes taken from the tests; commits and line numbers vary.

### Pinning a record citation

A `kind=record` or `kind=proposal` token may carry `blob=`, the Git blob of
the record's file it read (`git hash-object PATH`, or `git rev-parse
HEAD:PATH`):

```text
Writes are batched ⟦cite kind=proposal id=decision/2026-03-02-batch-ledger-writes state=accepted blob=1e78d437…⟧.
```

### What `stale` says

While the record's file has that blob and its state is the cited one, the
citation is fresh, as before. When the text moves and the state does not:

```text
cite proposal:decision/2026-03-02-batch-ledger-writes [changed] at c49b4bbacf2d revision 1e78d437 → 350b3858 @harbor/STATUS.md:15 !changed
  record: proposal/decision/2026-03-02-batch-ledger-writes [accepted] @proposals/decision/2026-03-02-batch-ledger-writes/proposal.md:5 !stale
  old: 1e78d437 at d5db758bda80: writfold kb status proposal/decision/2026-03-02-batch-ledger-writes --at d5db758bda80
```

- The verdict words are the existing ones: `changed` (another state, as
  before, with its `state a → b` detail; or the cited state and another
  revision, `revision a → b`), `gone` (no record), `unverifiable` (the
  record has no status, or its file cannot be hashed here).
- `record:` is the record's state now in brackets, separate from whether
  the reading is current: `!stale` when it is not, `!unknown` when that
  cannot be told, nothing when it is. In JSON the entry has `status` (the
  state) and `current` (`yes`, `no`, `unknown`).
- `old:` gives the route to the revision that was cited: the newest commit
  of any ref of this clone that wrote that blob at the record's path, and
  the `--at` answer that reads it. When no commit here holds it the line
  reads `old: <blob> [unresolved]: no commit of this clone holds it at
  PATH`; it never offers the successor's text. JSON: `status` `earlier` or
  `unresolved`, `blob`, and `commit` when found.
- `successor:` follows when the record is superseded: the told successor
  and its state, or `successor: unknown: <why>` flagged
  `!successor-unknown`.

`why` adds the `record:` line (and `old:`, `successor:` when they apply)
under each `cite:` line of a pinned record citation, from the verdict
`stale` cached, so a proposed record that is fresh reads
`record: … [proposed]` with `current: yes` beside an accepted one that is
`!stale`. An `--at` answer shows none of them (it shows no verdict).

### A replaced record's chain

`why` and `status` walk `superseded_by` with the kernel. A told chain reads
as before (`via: live successor X [accepted]` in `status`, `via: supersedes
Y` in `why`). A chain that does not tell a successor:

```text
  via: successor unknown: proposal/decision/2026-01-10-single-writer names proposal/decision/2026-05-01-nowhere, which no record answers !successor-unknown
```

- a gap: a superseded record names no successor, or one that no record
  answers;
- a branch: it names two or more, or two or more files claim the one it
  names;
- a cycle: it names a record already on the chain;
- a cut walk: more than 16 links.

`why` then never answers through that chain: the record where the walk
stopped is listed among the records that are not accepted, flagged
`!successor-unknown`, and the answer is `unknown` (exit 2) unless another
candidate answers.

### What an existing setup can notice

- A citation without `blob=` reads exactly as before, everywhere.
- `status` of a superseded decision whose chain is broken now reads `via:
  successor unknown: …` instead of `via: live successor X` naming the last
  record reached (which was itself superseded, or one of two records
  claiming an ID). **fix.**
- `why` no longer answers through a successor that two files claim (it
  followed the first by path); the record before the branch is flagged
  `!successor-unknown`. **fix.**
- A pinned citation an older binary reads is judged by its state only.

## Design

- **The pin is the premise pin.** The cited revision is the blob of the
  whole record file, as for a premise: any byte moves it, including the
  `updated:` line. Comparing the state only is what an unpinned token does.
- **No new token field.** `blob=` is already parsed for every kind; for a
  code citation it is the blob at `rev=`, for a record citation the blob
  of the record's file. The token format and citation grammar are
  unchanged.
- **The route is `--at`.** A commit is found with `git log --all
  --find-object=<blob> -- <path>` (the raw diff's new blob at the path),
  so the route names a commit `--at` can answer from. A blob that is in
  the clone but was never at that path is unresolved: the route is the
  record's, not any file's.
- **No protocol change.** Nothing is written; no TLA+ model is needed.

## Compatibility and reversibility

Additive for tokens without `blob=`. Removing the feature leaves tokens
whose `blob=` an older binary ignores, and `status`/`why` reading chains
as they did before (silent at a gap). The kernels are pure and can be
removed with their claims.

## Alternatives

- **A new field (`rev=` with a commit).** A second pin format; the issue
  and the grooming ruled it out. A commit is also not what was read: two
  commits can hold the same bytes.
- **Follow the successor when the cited revision is missing.** Law R: a
  revision that is not here is unknown; answering with the successor would
  claim the cited text was the successor's.
- **Count corroboration, scope predicates, RDF (`prov:wasRevisionOf`).**
  Out of scope (the issue's "Out"); the PROV reading stays the register's
  `prov` column of the decision sort.

## Rollout

| Milestone | Ships |
|---|---|
| dev.65 | this RFC; the five kernels, their claims and ten mutants; `blob=` on record citations judged by `stale`; the `record:`, `old:`, `successor:` lines in `stale` and `why`; the chain kernel in `why` and `status` (built) |
| later | `cite make` for a record (prints a pinned token); the same lines in `brief` and `context`; #139's declared contradictions |

## As built (v0.6.0-dev.65)

- `crates/writfold-kb/src/revision/mod.rs` judges and renders;
  `stale/mod.rs` hands the state comparison's verdict to
  `revision::pinned` for a token with `blob=`; `verbs/stale.rs` and
  `verbs/why.rs` append `revision::lines`.
- `crates/writfold-kb/src/revision/chain.rs` walks the chain; `why::follow`
  and `status` call it.
- `crates/writfold-runtime/src/git/kb_revision.rs` finds the commit.
- **Left for later:** a verb that prints a pinned record token (today one
  writes `blob=` by hand from `git hash-object`); the lines in `brief`,
  `context` and session start; a chain walk in `find` and `impact`.

## Unresolved questions

None blocking. Owner question (on #256): whether `cite make` should print
pinned record tokens by default.

## Decision log

- 2026-12-03: drafted for #256, calculus first: five kernels proved and
  ten mutants calibrated before wiring. Accepted under the standing
  acceptance of 21 November 2026. Chosen against the issue text: the pin
  is the premise pin in a token (`blob=`), not a new revision field; the
  route to the old text is `--at`; state and currency are shown as a
  `record:` line under the citation rather than by changing the verdict
  row's own status. `cite make` for records, and `brief`/`context`, are
  left for a later slice.
