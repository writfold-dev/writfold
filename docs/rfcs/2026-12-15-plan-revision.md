---
rfc: "2026-12-15-plan-revision"
title: "Revise the remaining order without replacing the work"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-15
updated: 2026-12-15
issue: "https://github.com/writfold-dev/writfold/issues/110"
milestone: "v0.6.0-dev.80"
supersedes: []
superseded_by: []
blocked_on: []
---

# Revise the remaining order without replacing the work

## Proof obligations first

In `writfold-core`, before wiring either reads or writes:

- `route::permutation` checks the proposed sequence of original indices against
  the complete ordered list of (root instance, fixed) slots. Each index occurs
  exactly once, in its own root, with fixed slots unmoved. Closed steps and
  locked roots are fixed. `Calculus.replan_preserves_obligations` and
  `Calculus.historical_events_unchanged` give the permutation and fixed-point
  consequences. The elements are references to **whole** steps, not gate names.
  Prove the exact decision, its totality and its link to plain Lean. Mutate
  missing, extra or repeated work, crossing a root, moving fixed history and
  rejecting a valid reorder.
- `reroute::admit` checks a complete, flat, ordered, pinned inventory, an open
  run, unchanged policy, the exact expected parent, a valid permutation and an
  actual change. `Calculus.replan_requires_current_parent` applies both to
  preflight and to the locked decision. `reroute::next` takes the number of
  revisions left, children of the current tip, and whether all remaining
  ordinary events belong to the tip. Only one child may extend a tip. Finish
  only if none remain and no event is stranded. `Calculus.route_next_exact`
  rules out choosing between siblings. Prove exact specifications, totality
  and conformance, with mutants for each check including stale parents, forks,
  orphaned children and false completion. Link both operations in `laws.toml`.
- Review addendum: `Calculus.route_segment_exact` requires nondecreasing
  checkpoint boundaries and no repeated delivery binding at each step of
  a revised history (`reroute::segment`). `Calculus.route_inherit_exact`
  makes a returning parent inherit its last child's close, even at the first
  step of a splice (`reroute::inherit`). `Calculus.route_pending_exact`
  admits an interrupted splice only while its destination is reachable and
  refuses a close across it (`reroute::settled`). Prove exact decisions,
  totality and conformance before wiring. Mutate each check. Decoding and
  matching step, candidate and pin identities, locating returning parents,
  and collecting counts remain tested adapter facts. Checkpoint entries are
  append-only; proposal counts and KB hashes have no such order.
- Extend the RunGraph model for one-file publication, stale decisions, crashes,
  two revisions against one parent and a close in another clone. Exercise
  negative controls and reachability. No lock spans Git clones.
- Tested only: path-to-index bijection, root and fixed facts, enumeration of
  the full fold and policy cut, hashing, snapshot and event decoding, lock IO,
  read projections and rendering. Exercise the real CLI, lock races, kill
  points, fresh clones and the #421 replay. The proof of fixed history is not
  a proof of filesystem immutability, approval or suitability of the order.

## Problem and scope

A design experiment failed. The next steps are `implement`, `investigate`,
`review`. Investigate first without pretending implementation was skipped,
starting a new run, erasing a failed receipt or editing a pinned template.
This follows [the owner's narrow triage](https://github.com/writfold-dev/writfold/issues/110#issuecomment-7144026597),
not the broader draft in #114. A revision changes the route, not the scope.
No contracts, amendment authority, scheduler, new standing or acceptance rule.

## Behaviour

`plan status` exposes the full `sha256:` parent of the current route. Supply
that exact token and **every** open path, in the new order:

```sh
writfold kb plan revise --run "$run" --parent "$parent" --by reviewer \
  --reason 'Reproduce the failure before attempting the fix' \
  --step change#1/investigate --step change#1/implement --step change#1/review
```

A missing coordinate is usage, not a request to pick the current run. A stale,
empty, unchanged, incomplete or ambiguous proposal writes nothing. The initial
operation is a permutation of pending steps within flat root templates only.
Keep every root boundary, locked slot, done and skip in place. Refuse to revise
a graph with nested splices, includes or loops. `plan use` adds work; `skip`
remains explicit. Neither is implicit in a revision. `plan set` still refuses
a different second plan. A changed task is an edit to a pinned premise, not
a declaration that a gate failed. Existing `repin`, stale checks, gate scopes,
run-record windows, strict handoff and administrative closure remain distinct.
Reordering cannot certify a step or invalidate an otherwise applicable receipt.

## Design

- One create-new, digest-covered `writfold-plan-revision/1` file in the plan
  directory. Keep run, previous tip (null initially), parent, policy cut,
  ordered remaining paths, reason, by and recorded time. Name it by content
  so two different proposals both survive a Git union. Never use time or
  directory order to choose. IDs and names are not signatures.
- Domain-separate the parent over the run, previous tip and complete sorted
  inventory of ordinary event bytes and policy pins at the cut. The splice
  digest binds validated snapshots. Keep the pin cut so a later repin cannot
  rewrite an earlier decision. Exclude today's gate verdicts and working
  templates. Compare again under the existing KB lock before publishing;
  an intervening same-current revision must not be invisible to a writer.
- Ordinary plan events after a revision name its digest (`writfold-plan-event/2`).
  Reconstruct the parent using the events in their original epochs, not the
  final closed set. Replay every revision from genesis, with the same route
  checks as the writer and the recorded policy, before computing step windows.
  Keep later splices attached to their parent. The end of the chain may have
  new work, closes or repins without invalidating old revisions.
- No current route on malformed revisions, forks, missing ancestors, changed
  basis or competing old-epoch closes. Diagnose the obstruction; do not claim
  completion, permit a plan write or recommend a next step from either side.
  The actor must reconcile the tracked history explicitly. Do not conceal
  outstanding work by treating an unreadable plan as an empty plan.
- `parent` refers to the full recorded route, not a task or subject digest.
  `revised` names one source file and its before/after order, actor and reason.
  Report gaps on status and propagate failed route lookups to dependent reads.
  Register these words and the refusal site alongside implementation.

### Recorded bytes and trust boundary

`parent` is `sha256:` plus the lowercase SHA-256 of the compact canonical
JSON array `["writfold:plan-parent:1",run,tip,events,pins]`. `tip` is null
at genesis, otherwise the preceding revision's full digest. Each list is
sorted by basename and holds `[basename,hex]` pairs, with bare lowercase
SHA-256 of the raw file bytes. `events` contains ordinary events accumulated
through that epoch. `pins` is the prefix in sequence order **before** sorting
by basename. Preserve file bytes across clones, including line endings.

The revision keys are `schema`, `run`, `previous`, `parent`, `policy` (pin
count), `steps` (open paths in destination order), `by`, `reason`, `recorded`
and `digest`. The digest covers the canonical object without `digest` and
names `revise-<hex>.json`. A `/2` event's top-level `route` is the full
revision digest, also covered by the event digest. `/1` has no such member.
A raw event edit invalidates an existing parent even when the event's own
canonical digest still holds. Earlier decisions bind their own policy prefix;
new repins do not retroactively supply a different lock list.

These checks assume trusted Git history. Replacing all the evidence together,
or removing the last revision and every reference to it, cannot be detected
from the resulting tree alone. Historical replay does not infer past live
policy, run state or authenticated approval from today's checkout.

## Compatibility, alternatives and rollout

Unrevised runs retain their existing event format. Upgrade all participants
before revising: an older reader cannot understand the new route. A mutable
replacement template would change historical paths; a new contract would
duplicate existing policy. Unrestricted replacement and dropping even bare
steps remain out. Preserve the pre-wiring proof receipt, exercise two-clone
replay and gate the release on `main`.

## Implementation evidence

The two pre-wiring records are `7f894469` (permutation, admission and
traversal) and `7f0e0965` (review addendum). `spec/RunGraphRevision.tla`
models publication and recovery; the Rust and CLI tests exercise real files:

- `apps/writfold/tests/kb_plan_revise/`: failed `unit`, stale premises, two
  readers after rebuild, successive cuts, forks, corruption and later loops.
- `crates/writfold-kb/tests/plan_revision_faults*`: interruption, lock-time
  changes and guarded gate, withdrawal and closure publication.
- `crates/writfold-kb/tests/plan_revision_merge*`: merge genuine events
  without editing their digests. Reject double bindings and backwards
  windows, while accepting distinct candidates and compatible windows.
- `crates/writfold-kb/tests/plan_revision_readers*`, `agent_bound`,
  `runs_idle` and `hook_start`: an unread route is not an empty plan,
  a same-mode report cannot migrate, a revision counts as activity and a
  paged prefix cannot establish completion. The execution view omits the
  unread run scope rather than projecting step edges from a guessed route.

## Decision log

- 2026-12-15: Accepted under the owner's standing rule for the narrowed #110.
  A route change is a complete, nontrivial reordering, not deletion or implicit
  scope approval. Retain explicit skip and splice history.
- 2026-12-15: Accepted the review addendum. A revision cannot make one
  delivery discharge two steps or let a merge credit a checkpoint twice.
  A pin left by an interrupted splice must remain retryable, not be buried
  by an advance, skip or policy change.
