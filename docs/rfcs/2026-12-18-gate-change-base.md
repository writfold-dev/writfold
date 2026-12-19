---
rfc: "2026-12-18-gate-change-base"
title: "A gate's change base: a declared base, handed over as one commit and pinned in the receipt"
status: accepted
implementation: complete
authors: [Fable]
created: 2026-12-18
updated: 2026-12-18
issue: "https://github.com/writfold-dev/writfold/issues/507"
milestone: "Reuse before run"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A gate's change base

A receipt goes stale exactly when one of its inputs moves. A check of "what
this change touches" has an input no receipt records today: the revision
the change is measured from. This RFC makes it a declared, recorded pin. It
comes from an adopter report
([#506](https://github.com/writfold-dev/writfold/issues/506), ask 1).

## Summary

- A mechanical or observed repository gate may declare `base = "<revision>"`.
  `{base}` in its `argv` then expands to one commit: the merge base of that
  revision and the judged commit.
- `gate run NAME --base REV` lets a caller that knows the change's target
  name it for that receipt.
- The receipt records the name and the commit. Every reader resolves the
  base again: a base that moved makes the receipt `stale`, and one that does
  not resolve to one commit is never current.
- The receiver may name its own base at `handoff check` (built in the second slice).
- Writfold does not compute the changed files. The command lists them from
  `{base}`.

Nothing changes for a gate without the key.

## Proof obligations

**Kernel.** `writfold_core::gate::base`, small. The base is one more pin
beside a gate's premises:

- `base::pin(recorded, resolved, present) -> Pin` is `pin::revision` over
  the recorded commit and the commit the base resolves to now (`resolved`
  is false when there is not exactly one).
- `base::evidence(receipt, definition, content, declared, recorded, pins)`
  joins that pin to the evidence where `gate::premise::evidence` joins
  premises: `same_definition` also needs `declared == recorded` (the
  definition declares a base exactly when the receipt records one), and
  `same_scope` is `pin::current_under` over the base pin and the premise
  pins.

**Theorems.**

- `base_held_iff`: the pin is `Held` exactly when the base resolved to one
  commit and it is the recorded one.
- `base_moved_never_current`, `base_unresolved_never_current`: evidence
  whose base pin is not `Held` is never current, whatever its outcome. An
  unresolved base is unknown (law U): never "moved", never held.
- `declared_base_requires_pin`: a definition that declares a base and a
  receipt that records none is not current, and the reverse. The pin is
  required by the definition, not by what the caller supplied, so a reader
  that leaves it out cannot get a current answer. This is the lesson of
  [#432](https://github.com/writfold-dev/writfold/issues/432) and
  [#433](https://github.com/writfold-dev/writfold/issues/433): a theorem
  over the pins supplied cannot see the pin a caller forgot.
- `base_only_withholds`: a base pin never changes an outcome and never
  makes current what was not.
- `no_base_unchanged`: with no base declared and none recorded,
  `base::evidence` is `premise::evidence`.
- `base_moved_during_run_unknown`: a base that resolves differently after
  the command than before gives `Outcome::Unknown` (the existing
  `gate::outcome` with `subject_moved`).
- Second slice, in `handoff`: `receiver_base_binds` (under a receiver's
  base, a required gate that declares a base is accepted only when its
  receipt's commit is the receiver's) and `no_receiver_base_unchanged`.

**Mutants.** `base-moved-reads-held` and `base-unresolved-reads-held`
(break the two `never_current` theorems), `declared-base-missing-reads-current`
(breaks `declared_base_requires_pin`), `receiver-base-ignored` (breaks
`receiver_base_binds`).

**Law.** The law premises obey (`Calculus.premised`, with law U for the
unresolved case): a receipt stands only while every pin it recorded is at
the value it recorded. No new law is expected. If the base cannot be stated
as an instance, the law is added to `proofs/Calculus` first. When the
calculus of [#435](https://github.com/writfold-dev/writfold/issues/435)
lands, the base is a required key of its `head` kind (an exact repository
and immutable commit, never a moving name), stated once for both.

**Tested and unproved.** Resolving a revision and a merge base through Git
(`git merge-base --all`: several answers, unrelated histories, a shallow
clone, an unknown name), the key and placeholder readers, the receipt
codec, the gate row.

**Referent.** `base=<name>@<commit>` is about one commit in the subject
repository: the merge base of the named revision and the judged commit. The
name is written in the definition or given by the caller, and is recorded;
it is never a convention such as `origin/HEAD`. The resolver must return
exactly one commit.

**Universe.** One pin. Its remainder is the unresolved case, printed on the
gate row with its reason.

**Site.** The gate judgment every reader shares. A base it cannot resolve
leaves the gate owed.

## Motivation

A gate that checks only the files a change touches needs the change's base.
The four placeholders are `{artifacts}`, `{gate}`, `{candidate}` and
`{source}`, so today the command works the base out for itself, usually as
a merge base with the default branch. Two things go wrong:

- **A wrong base, silently.** On a long-lived branch whose review targets
  another branch, the default branch gives the wrong merge base. The
  command checks many files the change never touched, or misses some, and
  the receipt reads `satisfied` either way. Only the caller knows the
  target.
- **A receipt that outlives its input.** The receipt binds the definition
  and the bytes in scope. If the change is retargeted or rebased so that
  its base differs while those bytes do not, the receipt still stands,
  although the check's answer was about another change set.

The second is a gap in "stale exactly when an input moves", not only an
inconvenience. The existing [changed-files recipe](../guide/research.md#one-unit-per-member-units--each)
has the same hidden input: its `--base origin/main` is text in `argv`.

## Behaviour

```toml
schema = "writfold-gate/1"
id = "changed-lint"
version = 1
class = "mechanical"
base = "origin/main"
argv = ["sh", "{gate}/check-changed.sh", "{base}"]
timeout_seconds = 120
scope = ["src/**"]
```

```text
$ writfold kb gate run changed-lint --base origin/release-2
gate changed-lint [satisfied] mechanical pass exit=0 at api@4be03f7897b6 base=origin/release-2@91c2d0a41f3e scope=… paths=12 @runs/run-…/gates/changed-lint-….json:1
```

- **The key.** `base` is one revision name: a ref or a commit id. It is
  accepted on mechanical and observed repository gates and refused on
  other classes and on candidate gates. It joins the definition digest
  only when written.
- **The placeholder.** `{base}` expands to the full id of the base commit.
  `{base}` without the key is refused, and so is the key with no `{base}`
  in `argv`: a pin the command is never handed would make receipts stale
  for nothing.
- **Resolution.** The base commit is the merge base of the named revision
  and the judged commit, in the subject repository, from local objects
  only. Nothing is fetched. Exactly one commit must answer. Otherwise
  `gate run` refuses, exit 3, nothing run or written:
  `not run: gate changed-lint needs a base, and origin/release-2 does not resolve to one commit here (unknown revision | several merge bases | no common history | history cut by a shallow clone)`.
- **The caller's word.** `--base REV` replaces the definition's name for
  this receipt. It is refused on a gate without `base`.
- **During the run.** The base is resolved before the command and again
  after it. A different answer makes the outcome `unknown`
  (`result.subject_moved`, note `the base changed while the command ran`).
- **The receipt.** One top-level key, written only for a gate that declares
  a base: `"base": {"given": "origin/release-2", "commit": "91c2d0a4…"}`.
- **Reading.** Every reader of a gate's state resolves the receipt's
  `given` name against the commit it judges and compares the result with
  the recorded commit. Moved: `stale`, with
  `why: no longer holds: base origin/release-2 [moved: was 91c2d0a41f3e, now 5d0e77c2a9b1]`.
  Unresolved: owed, with the reason. `gate run` makes it current again.
- **`gate verify`** re-runs the command at the recorded base commit.
- **The receiver (second slice).** `handoff check --base REV` and
  `handoff receive --base REV` name the base the receiver measures from. A
  required gate that declares a base is accepted only when its receipt's
  commit is the merge base of `REV` and the candidate; otherwise it is
  refused as `base-differs`. The origins trailer says whose word the base
  was. Without the flag the check answers as it does today, with the base
  judged as every reader judges it.

**What the pin claims, and what it does not.** The base was this commit
before the command, after it and now. It does not say the command used it.

**The changed files.** The command lists them itself, for example
`git diff --name-only {base} -- src`, or with
[`changed-scope.sh`](../guide/recipes/changed-scope.sh) called as
`--base {base}`, which also covers untracked and deleted files and says
whose word `complete` is.

## Design

- The definition reader gains the key, and `places` gains `{base}` with
  the same one-pass expansion as the other placeholders.
- `gate run` resolves the base beside the premises, before the command,
  and re-reads it after.
- The receipt codec writes and reads `base`. A receipt of a gate without
  the key is byte for byte what it is today.
- The shared judgment gains the pin through `base::evidence`. There is one
  call site; no reader resolves a base on its own.
- No run-level state, no index table and no new schema name:
  `writfold-gate/1` and `writfold-gate-receipt/1` each gain one optional
  key, as they did for premises.

## Compatibility and reversibility

No compatibility is owed (#486). A binary without the key refuses such a
definition, so the gate reads `[invalid]` and owed there, which fails
closed. Removing the key from a definition changes its digest, so its
receipts read `stale`; none is relabelled.

## Alternatives

- **Do nothing; the wrapper derives the base.** The receipt then has an
  input it never recorded. This is the gap.
- **An environment variable the caller sets.** It reaches the command
  today, since the environment is inherited, and it is the workaround
  until this ships. It is not recorded, so nothing goes stale.
- **`{changed}`: the changed files, filtered by `scope`, in `argv`.**
  Declined. Which files a change touches (renames, deletions, untracked
  files, the dirty tree) is the checker's question, the recipe answers it
  and names whose word it is, and a long list does not belong in `argv`.
  It reopens with the `paths` basis of
  [#437](https://github.com/writfold-dev/writfold/issues/437): a change
  set Writfold measured itself could be handed over as a file.
- **The named revision's tip, not the merge base.** Every fetch would then
  make every receipt stale, although a diff-based check's answer did not
  change. A check about the target's tip ("is this branch up to date") is
  about outside state and is an `observed` gate with `ages_as`.
- **A base recorded on the run.** One more place for the same fact, and a
  second writer. The receipt's own record and the receiver's flag cover
  the two parties who know a base.

## Evidence and tests

Kernel property tests beside `premise`'s. Integration tests: a branch
retargeted with the scope's bytes unchanged reads `stale`; two merge bases,
a shallow clone and an unknown name each refuse the run and leave a read
owed; a base moved while the command ran is `unknown`; a gate without the
key writes the same receipt bytes as before; removing the pin from the
shared judgment fails a test. A rehearsal of the changed-files recipe with
`{base}`. Proofs, unit and quality gates.

## Rollout

1. After receipt parity
   ([#432](https://github.com/writfold-dev/writfold/issues/432),
   [#433](https://github.com/writfold-dev/writfold/issues/433)): the kernel,
   its theorems, mutants and links, and the proofs gate.
2. The key, the placeholder, `--base`, the receipt and the shared
   judgment; the guide and the recipe.
3. The receiver's `--base`.

Milestone: Reuse before run. No release number is reserved.

## Unresolved questions

None before acceptance.

## Decision log

- 2026-12-18: Accepted under the owner's standing policy and blanket
  approval of this day, from the triage of
  [#506](https://github.com/writfold-dev/writfold/issues/506). Accepted: a
  declared base pinned in the receipt and judged in the shared kernel.
  Declined: a changed-file list computed by Writfold, a tip-bound base and
  a run-level base, each with its reason above.
