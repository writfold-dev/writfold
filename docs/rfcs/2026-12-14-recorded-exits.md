---
rfc: "2026-12-14-recorded-exits"
title: "Compare adjacent recorded loop exits, not attempts at progress"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-14
updated: 2026-12-15
issue: "https://github.com/writfold-dev/writfold/issues/111"
milestone: "v0.6.0-dev.79.1"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Compare adjacent recorded loop exits, not attempts at progress

## Summary and motivation

[The replay inventory and grooming](https://github.com/writfold-dev/writfold/issues/111#issuecomment-7704281390)
found that two rounds can cite **one** failed receipt. A round is not a
command invocation. Compare two recorded observations of one mechanical
exit gate, not all the work between them. This is a kernel only. It does
not adopt [draft #114](https://github.com/writfold-dev/writfold/pull/114).

## Proof obligations

In `crates/writfold-core/src/exits.rs`, extract three functions. Prove
`*_spec` and `*_total` for each over the translation, and link each by
`*_implements` to plain Lean in `Calculus/Exits.lean`:

- `delta(&[u8], &[u8]) -> Delta` implements `exitDelta`: `Same` iff
  nonempty and equal, `Changed` iff both present and unequal, otherwise
  `Unknown` (`exit_delta_exact`). Prove `deltaOf_onto`.
- `outcome_delta(Delta, Outcome, Outcome) -> Delta` implements
  `exitOutcome`: `exit_outcome_exact` requires the same definition and
  two known results. Two failures agree; pass and fail differ.
- `compare(Option<&Observation>, Option<&Observation>) -> Option<Comparison>`
  implements `compareExits`. `exit_pair_exact` requires both observations,
  consecutive body rounds starting no earlier than round two, identical
  nonempty context and two explicit references. `exit_fields_exact` keeps
  reference reuse separate from subject, inputs, definition and outcome.
  No word here authorizes an action.

Kernel mutants must break the corresponding spec: count empty bytes as
same or invert equality; compare through a changed checker, equate doubts
or miss a changed outcome; admit round one, a gap, another context or a
missing reference, misreport reuse, or substitute the wrong source for a
named field. Core mutants break the corresponding laws by treating a
missing value as comparable, dropping the checker condition, relaxing
adjacency or confusing the reference with the subject.

No printed word, site or claims-register row changes. The universe is
one gate at two specified boundaries. `None` is an unknown pair, never
permission to skip back to an older record. A future reader must show
both round numbers, both sources and any unresolved remainder. Parsing,
file and Git IO, projection and rendering are **not** proved or built
here. Before wiring, test those boundaries against recorded events after
restart, including missing/corrupt files, conflicting references, changed
pins, reused evidence and a spent loop. Register the site then.

## Design and behaviour

[`plan again`](../../crates/writfold-kb/src/plan/again.rs) writes the
[`until`](../../crates/writfold-kb/src/plan/until.rs) a body **began on**:
gate, displayed standing and optional evidence path. Use the body round
number, not a timestamp, receipt sequence or raw splice ordinal. The first
possible pair is rounds 2 and 3. Do not invent a first or terminal snapshot,
attribute work to the preceding body, or infer a receipt from a standing.
The caller retains both observations and every receipt; `compare` borrows.

Support only intact, explicitly referenced mechanical command receipts
for repository subjects, not KB record or run-record checks, statements,
waivers or prose.

The caller must validate the history, resolve one immutable receipt per
reference, check run, gate, subject and evidence binding, and supply
unambiguous canonical encodings. Missing, corrupt, unsupported, ambiguous
or unbound observations are `None`. A path alone is **not** a content pin:
`until` stores no receipt digest. A valid self-digest does not authenticate
history or prove what bytes were present then. Conflicting reads of one
reference cannot be supplied as two valid observations. Establishing these
facts is an assumption, not a capability claimed for today's reader.

| Input | Meaning and comparison |
|---|---|
| context | Run, loop parent, pinned body and include closure, exit gate, subject repository and scope declaration. Require the same tuple; a repository basename alone is insufficient. |
| receipt | Canonical identity of the referenced receipt in that run. Equal means reuse, not two failures. Distinct references are not proof of independent execution. |
| subject | Recorded scope content digest, not HEAD or dirty count. |
| inputs | Declared premise IDs and recorded blob revisions in declaration order, not display paths. A known empty list has a nonempty encoding. |
| definition | Recorded definition digest, including checker `inputs` and scripts. The receipt does not give separate digests for each checker input. This is the supported contract, not a pin of the entire environment. |
| outcome | Recorded `gate::Outcome`, not stdout, exit-code detail or the gate's current standing. A changed or unknown definition withholds outcome comparison. |

An absent premise list means a known empty inventory only if the caller
can establish that none were declared. An empty field is unknown, not the
digest of an empty subject. Keep independently known dimensions even if
another is unknown. Session, clock, logs, incidental edits and prose
feedback are not inputs. A changed field is not improvement; identical
results do not rule out a useful retry.

## Compatibility, alternatives and rollout

No CLI, schema, write protocol or admission change. The existing
[loop bound](2026-11-21-loops.md) alone still limits rounds. A score or
stall gate would turn recorded equality into an unsupported judgment.
In dev.77 add the laws, kernel, extraction, links, audit and mutants and
test the cases above, including boundary arithmetic and a flaky rerun.
The proofs gate must pass before any later reader or report is wired.
Reverting this slice changes no stored data.

## Addendum: binding a future report to its sources (#111)

### Proof obligations before capture or reporting

Keep `compare` and its laws above. It cannot tell whether the caller gave
it the right bytes. Before wiring, extract the following additional pure
operations in `crates/writfold-core` and link them in `laws/laws.toml` to
plain Lean in `Calculus/Exits.lean`:

- `capture_exit` implements `captureExit`. Prove `exit_capture_exact`:
  the subject candidates, typed judgment and selected filing yield a
  witness iff uniquely bound and current as below, never by display text.
- `bind_exit` implements `bindExit` (laws R and P). From the requested
  run, loop, body rank and gate, history facts, boundary and candidate
  filings, return an optional observation. Prove `exit_binding_exact`:
  exactly one supported, intact match under the checks below, or `None`;
  conflicting pins for one reference invalidate both, even if one reads today.
- `exit_inputs` implements `exitInputs`. Prove `exit_inputs_exact`: the
  ordered ID/blob pairs are known iff the declaration and revisions match
  one-to-one, including known zero. Prove `bound_exit_fields`: every field
  comes from that boundary or its own pinned receipt; missing order alone
  withholds inputs, not other fields. Composition with `compareExits` cannot
  bridge a missing boundary or count references as invocations.

Require `*_spec`, `*_total` and `*_implements`, both kernel and calculus
mutants (drop a binding, accept duplicates, sort away order, borrow the
other receipt's blob, equate absent with empty), and the proofs gate first.
Parsers, Git and file reads, hashing, encoding and rendering stay tested,
not proved. Register the reporting site before wiring: informational only,
one named gate at two specified body starts. Show both ranks, splice paths,
references and pins where present, and each unresolved source or dimension
with its reason, even for no pair (law U). No new verdict or action here.

### What survives a restart at `38428775`

**No pair can be bound from today's files alone.** They can show that two
splices *name the same path*, not which receipt content each observed.

- [Event parsing](../../crates/writfold-kb/src/plan/event.rs) checks the
  run, filename and canonical self-digest. Resolve the full parent step
  path in the [fold](../../crates/writfold-kb/src/plan/fold.rs), its
  `repeat` body and declared exit gate. Count [body uses](../../crates/writfold-kb/src/plan/rounds.rs)
  under that parent in expansion order, including the static first use.
  `next_ordinal` includes other templates too; `places` reads the suffix,
  not the rank. Require a complete, unambiguous history: check all sibling
  slots for gaps and collisions **before** filtering; reject invalid files,
  conflicting closes, disorder or over-bound history. Never compact a hole.
  Match the exact `again` body splice and one `until` item for the gate,
  not the first displayed child, another loop or a `done.met` entry.
- [`again::body`](../../crates/writfold-kb/src/plan/again.rs) reopens the
  first body snapshot but [resolves nested includes anew](../../crates/writfold-kb/src/plan/template.rs).
  [Check snapshots](../../crates/writfold-kb/src/plan/fold/snapshots.rs)
  and reconstruct each splice's exact reachable, acyclic closure, one
  digest per name. Compare body name/digest and the sorted name/digest map,
  not source labels. An unchanged top does not imply unchanged context.
- [`judge::evidence`](../../crates/writfold-kb/src/plan/judge.rs) can return
  a statement, cover or receipt. [`gate::state`](../../crates/writfold-core/src/gate.rs)
  selects the newest current receipt or, failing that, a stale bound one.
  [`until`](../../crates/writfold-kb/src/plan/until.rs) saves only gate,
  display standing and optional path. [Policy pins](../../crates/writfold-kb/src/plan/pin_write.rs)
  cover splice names and newly named definitions, not exit readings;
  `records.kb` [excludes runs](../../crates/writfold-kb/src/plan/records.rs).
  The [splice guard](../../crates/writfold-kb/src/plan/recheck.rs) rechecks
  placement, not the judged receipt. Neither today's winner nor a repin
  reconstructs that judgment.
- [`receipt::parse`](../../crates/writfold-kb/src/gate/receipt.rs) verifies
  the canonical `digest` but discards it; it checks a gate filename prefix,
  not a content address. `filed` also checks retained files. Replacing a
  receipt at that path with a different valid one for the same run and
  gate need not break **either** self-digest. And [`judge_gate_for`](../../crates/writfold-kb/src/gate/judged.rs)
  compares `subject.repo` as a name: [`locate`](../../crates/writfold-kb/src/gate/subject.rs)
  can fall back to a basename. Two unrelated clones can share it and even
  share a commit. No historical repository identity follows.
- A [command receipt](../../crates/writfold-kb/src/gate/run/command.rs)
  records `definition.scope` (ordered patterns), `subject.scope` (before
  the command, including dirty bytes), [`definition.digest`](../../crates/writfold-kb/src/gate/def.rs)
  and `result.outcome`. They describe **that receipt**, not live inputs at
  `again`. [`premises::check` and `capture`](../../crates/writfold-kb/src/gate/premises.rs)
  give sorted IDs to the digest and pre-command capture. This is
  the [gate's canonical set order](2026-12-02-premise-pins.md), not the
  original TOML order. Neither it nor the digest recovers a permutation.
  [Parsing](../../crates/writfold-kb/src/plan/premise.rs) maps absence to
  an empty vector, not proof of a known empty declaration at that exit.
  Step `premise=`, done blobs and later adoptions are different evidence.

Offline check with released dev.75: `fix#1/converge` repeated `attempt`
with `use=prep`. Inserting `plan use other` after body two gave body ranks
2, 3, 4 at ordinals 2, 4, 5. The first two cited one failed `fixed`
receipt. Editing `prep` changed only the nested template pin; reversing
`TASK-2, TASK-1` before the next check left the same sorted premise rows
and definition digest. After a scoped edit and rerun, copying that new
receipt over the earlier path yielded no invalid row in `gate status`.

### Smallest prospective binding

Use optional, digest-covered facts in the existing two writes, not a new
log or a historical backfill. [#429](https://github.com/writfold-dev/writfold/issues/429)
tracks this prerequisite for the report. The comparator alone changes
neither format.

1. At command capture add a repository key to the receipt. At judgment
   derive it independently for the selected subject. Initially require
   one unambiguous [declared repository](../../crates/writfold-kb/src/declared/mod.rs)
   matching the name and an exact remote URL or declared mirror. Key by
   canonical name and digest of the declared primary URL, never a local
   path or raw remote credentials. Missing or competing matches and
   all `repo:` scopes (no store identities) are unsupported. This trusts
   declarations and clone configuration; it does not authenticate a host.
2. At `plan again` carry the **same read** from `Judged` into the splice:
   alongside the evidence path pin the verified canonical receipt SHA-256,
   repository key, effective definition digest, scope patterns and premise
   IDs in source order (capture before sorting, explicit `[]` for none).
   Use the parent exit gate's definition at this judgment, not the body's,
   the first policy pin or a later lookup. This witnesses exit declaration
   order, not command-time spelling or what a checker read. Capture only
   for a current checked mechanical repository command: `Satisfied`,
   `Failed` or `Unknown` from [current evidence](../../crates/writfold-core/src/gate/premise.rs),
   never a stale fallback, `subject.record`, statement, checklist, delivery
   or run-record. Lack of a witness must not block a round. The observation
   is at judgment, not a freshness promise through publication.
3. Read one trusted immutable Git tree. Resolve only the exact canonical
   KB-relative `runs/<run>/gates/<filename>.json` entry, no aliases,
   traversal, links or duplicate keys. Require intact event, receipt and
   retained evidence, exact run, gate, class, repository key, declaration
   of scope, definition and receipt pins, and consistent checked outcome.
   A missing or conflicting binding gives `None`; never try another file.
   A trusted history and collision-resistant digests are assumptions, not
   protection against rewriting both records together.
4. Encode the context tuple above and `(run, canonical path)` reference
   separately as tagged canonical JSON arrays. A digest validates the
   reference; it does not replace it. Equal references mean reuse; different
   ones, even with different `seq`, salt or digest, say nothing about
   independent execution. Join the **exit** IDs to that receipt's
   `(record, blob)` rows by exact ID, emit pairs in exit order, never zip
   by position. Duplicate, missing or extra rows or malformed blobs invalidate
   the observation. Encode known zero as `[]`; if only the order is unknown,
   pass zero bytes for inputs, never the sorted order instead. Keep checker
   `inputs` in the definition only. Across exits a scope declaration change
   breaks context; a checker-only change keeps the pair but withholds the
   outcome delta. `Outcome::Unknown` never establishes agreement.

### Compatibility and tests before wiring

Keep both `/1` formats readable, old bytes untouched. Test old readers
ignoring additions under the full self-digest, and new readers on old,
mixed and interrupted writes: missing binding means `None`, not a deduced
pin. Preserve status, exit codes, advancement and spent-loop behaviour.
Extend [loop tests](../../crates/writfold-kb/tests/plan_loop.rs) and the
[two-clone replay pattern](../../apps/writfold/tests/kb_execution_replay.py):
reopen by run with rebuilt indexes, assert both sources and exact unknowns,
no checker calls or tracked writes. Repeat the example above; vary one
fact at a time: same basename, wrong gate/run, missing snapshot, duplicate
slot or `until`, changed closure, stale or waived exit, replaced or corrupt
receipt, missing retained file, reordered/empty/changed premises, changed
checker versus subject, reused failure versus a distinct flaky rerun.
Include a satisfied gate while another exit is owed and a spent loop with
no terminal splice. A later live edit must never rewrite the reading.

## Addendum: a named pair in one commit (#429, #111)

### Further proof obligations before wiring

- `exit_history::slot` implements `exitSlot`. Prove `exit_slot_exact`:
  a slot is valid iff its positive ordinal equals the one-based expansion
  position, even for another template. A valid slot is selected iff it is
  a body at the requested body rank. Reject a gap or collision *before*
  filtering; neither the slot number nor a timestamp is a body rank.
- `exit_history::history` implements `exitHistory`. Prove
  `exit_history_exact`: a readable, ordered fold, no conflicting closes or
  bad slots, exactly one loop and one gate, within the round bound, and an
  intended repeat are all necessary. An intact pair at the bound is legal.
- `exit_history::partial` implements `exitPartial`. Prove
  `exit_partial_exact`: a comparison is complete iff present and all four
  dimensions are known. A change alone does not make the report partial.

Require extracted `*_spec`, `*_total`, `*_implements`, negative mutations
for a bypassed hole, body rank replaced by slot, ignored conflicts or
limits and unknown counted as complete. As for existing `plan again`,
expansion, parsing snapshots and counting occurrences are tested adapters.
Use the existing fold, validating exact reachable snapshot maps and all
siblings, including the first static use. Preserve the separate binding,
capture and input laws above in their own modules.

### Read contract and serialization

`kb plan compare LOOP --gate G --round N --run RUN --at COMMIT` compares
body starts N−1 and N only (N ≥ 2). Require all arguments, including an
explicit run and immutable KB view. No live fallback or automatic choice
of a different pair. A first body has no observation. This answers a
historical question; use `plan status` separately for today's obligations.

A supported command writes `subject.repository_key` as a SHA-256 over a
tagged canonical name and declared primary URL, not a local name or a
credential-bearing URL. Both the name (including declared aliases) and
exact remote matches must uniquely select the same declaration. The
optional `until[].witness` stores `receipt` (canonical filing digest),
`repository_key`, `definition`, `scope` and `premises` (ordered IDs).
Both additions participate in their enclosing digest. Neither creates a
new file or changes gate selection. A conflict between the requested
observations' pins on one reference defeats both.

One `plan-compare` row names `run`, `id` (loop path), `gate`, `prior`
and `current` (each with `round`, `splice`, `evidence`, `pin`, `outcome`,
`reason`; unavailable locators and unbound outcomes are null), `reused` (boolean or null), `subject`, `inputs`,
`definition`, `outcome` (`same`, `changed`, `unknown`) and a nullable
`reason`. Give an explanation for each unknown. An incomplete report exits
2, a complete report 0 even on change or reused failure. Bad syntax exits
1, a refused Git snapshot 3. A page cannot split the pair. Test interrupted
writes, legacy readers, unsupported evidence and rebuilds across clones
separately from the pure comparisons. Nothing here changes loop admission.

## As built for dev.79.1

The integrated proof record `a036efd0` precedes the adapters. `gate/capture`
uses the local clone's literal remotes, not global configuration or a network
check. Unsupported includes, rewrites, worktree configuration and multiple
URLs per remote withhold the optional key. `plan/comparison` checks the
recorded fold, not today's policy, and joins at most 4,096 premises per
list; overflow is `premises-limit`, never a truncated observation.

The [capture faults](../../crates/writfold-kb/tests/exit_capture_faults.rs)
exercise both writes and replacement after judgment. The [cold-clone
fixture](../../apps/writfold/tests/kb_exit_comparison/cases.py) reads an
11-body history and perturbed commits, including a different nested snapshot
and duplicate or jointly repinned records. The dev.79 binary and candidate
agreed on ordinary status and spent refusal on both writers' histories;
the candidate withheld the pair from dev.79. This tests the boundary,
not remote authenticity, independent invocations or progress.

### Review: obligations on the projection

No new decision or change to live admission. `exit_history_exact` assumes
an ordered expansion. Count disorder at a recorded repeat if its preceding
expanded steps still have a current (open) step, using the existing proved
`plan::current` on that prefix. Do not require the body just started to
have closed. `capture_exit` assumes the effective command and its filing;
validate redundant command fields and the exact declared retained-name
inventory (including explicit missing names) from the same read before
supplying it. Reject duplicate or contradictory inventory entries on replay.
The repository identity input is a nonlocal remote spelling, never a local
filesystem path. These are tested parsing, enumeration and IO obligations,
like exact Git names (including non-blob entries) in the historical fold.

## Decision log

- 2026-12-15: Accepted the named historical read and slot/coverage laws
  under the standing rule. Dev.77 was not tagged. #421 shipped in dev.78;
  the remaining work targets dev.79.1, before replanning.

- 2026-12-14: Accepted by default under the owner's standing rule, limited
  to this observational kernel for #111. No acceptance of the broader draft.
- 2026-12-14: Named the kernel `exits`, not `attempt`, to describe its
  evidence and preserve the shared Lean discriminant order. The extracted
  module and links build in isolation. Gate and mutant calibration pending.
- 2026-12-14: Binding addendum accepted by default under the same rule
  (#111, #429). Existing paths are insufficient. Require prospective evidence
  and proofs before reporting; no adapter, schema or kernel change here.
- 2026-12-14: The comparator passed the ship-level proofs gate at `52746061`
  (record `a903e86a`). The first missing-reference mutant failed translation;
  the calibrated version returns a spurious pair with all fields unknown
  and is rejected by `Writfold.Core.Exits.compare_spec`. This result covers
  the comparator only. The binding operations and report are still pending.
