---
rfc: "2026-11-21-reviewed-lookup-misses"
title: "Turn a reported lookup miss into a reviewable alias"
status: accepted
implementation: complete
authors:
  - astra
created: 2026-11-21
updated: 2026-12-03
issue: https://github.com/writfold-dev/writfold/issues/22
milestone: "v0.6.0"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Turn a reported lookup miss into a reviewable alias

## Proof obligations first

Extend the [find-next](2026-11-17-find-next.md) `writfold_core::find::propose` design: inputs are the actual ordered first five result IDs (not suggestions), the canonical ID the caller subsequently identified, whether the target is eligible for the aliases key, and whether the phrase already resolves exactly to a record. Return `Offer` or `NoOffer`, not a write operation.

- `proposal_only_after_miss`: an offer implies the named target was absent from the first five actual hits. A mutant checking only the first hit must break it on a rank-five target.
- `no_proposal_when_phrase_names_another`: no offer for a phrase already resolving exactly, including an ambiguous exact match. Dropping the collision check must fail the theorem.
- `offer_iff`: offer exactly for an eligible, identified target absent from the five, with no exact resolution. Mutants accepting unsupported targets or always refusing must fail. A suggestion is not evidence of either a hit or an identified target.
- At acceptance, `find::accept_alias(exact_owner, eligible_now, target_pin_matches) → Apply | AlreadyApplied | Refuse`. `apply_iff`: only an unclaimed phrase, still eligible under `propose`, on the unchanged target can be written; mutants ignoring the pin or recheck must fail. `retry_iff`: only exact ownership by this target alone, with the alias already present, returns `AlreadyApplied`; conflicting or ambiguous ownership always refuses. Mutants treating a collision as a retry must fail. `exact_owner` distinguishes an alias already present on this target from any other exact name. Pin the target bytes at proposal time; enforce the write precondition under the existing lock.

Prove on extracted Rust; drift check, `lake build`, axiom audit and mutants before wiring. Tested, not proved: loading ranked hits with the real lookup options, resolving IDs/aliases, queue codec and permissions, output, and the atomic edits. Use the existing write protocol; no independent authorisation to commit or push.

## Motivation

[#19](https://github.com/writfold-dev/writfold/issues/19) supplied `find --eval` and a control set, not real misses. [#41](https://github.com/writfold-dev/writfold/issues/41) supplies an aliases key, not evidence that a particular alias helps. [#22](https://github.com/writfold-dev/writfold/issues/22) needs a way to connect the phrase someone actually tried to the record they eventually cited, without retaining every search or attaching one session's miss to another session's record. This draft refines the input/retention boundary; it does not reopen the accepted lexical plan or authorise the deferred semantic tier.

## Proposed behaviour

After finding the record, the caller explicitly reports the pair, for example `writfold kb propose alias HBR-101 --phrase 'slow ledger flush'`. Ordinary `find`, hooks, `cite make` and checkpoints neither record phrases nor infer which earlier lookup a citation answered. No transcript import. The command looks up the phrase again: this is a **reported miss, reproduced against the current KB**, not a claim about a previous revision. Reproduce an ordinary unscoped `find` with five actual hits; exclude suggestions. A scoped, context-specific or no-longer-reproducible miss is not an automatic alias candidate.

A qualifying pair enters the local proposal queue, never the record. Report the canonical target, phrase, observed KB pin, and first-five IDs in `proposals show`. A nonqualifying pair explains why and queues nothing (exit 2); an unknown or ambiguous target is refused (exit 3). Preserve existing usage and I/O errors. Repeating the same target/phrase is idempotent. Do not silently publish raw queries via `.writfold/proposals/.tracked`: these proposals are local-only, including when that marker exists; reject `--tracked` for this form. Existing proposal kinds keep their current behaviour.

`proposals accept` rechecks eligibility and collisions against the current KB, and rechecks the target bytes on the normal write path. It edits only the target's existing alias representation from #41, preserving all other fields. Changed eligibility, a changed target or a new conflicting alias refuses without modifying either record or queue. If a retry sees this exact alias already on this target only, report it already applied and clear the pending entry without duplicating the alias. `drop` changes no record. Neither path edits the evaluation set.

## The miss log is a reviewed input, not telemetry

Use the existing `find --eval` JSONL shape: `{"query":"slow ledger flush","expect":["HBR-101"],"note":"real miss: caller identified target"}`. Show a copyable row for a reported pair. Saving a row to a private eval file or committing a redacted row to `.writfold/queries.jsonl` is a deliberate, separate human action; there is no new tracked history format or automatic write. The pending proposal is clone-local and removable; even unaccepted reported misses can be kept in the reviewed file. Old binaries can evaluate these rows. Never equate training on an accepted phrase with an independent ranking improvement: report held-out wording separately. #27 still requires real remaining meaning-only misses and a separate owner decision.

## Alternatives, tests and rollout

Automatically joining the last lookup to the next citation is simpler for the caller but wrong with parallel sessions and creates a private search history. Editing aliases directly loses the refusal/review step. The manual fallback remains valid: keep reviewed eval rows and edit the aliases field in Git.

After #41 and owner acceptance: prove the kernel; exercise rank five vs six, an ambiguous alias, and a suggested/non-hit row through the real query adapter; then exercise two concurrent sessions, a target changed since proposal, an existing tracked-queue marker, retry after write and before queue removal, and loss of the local queue in a second clone. The original query must not appear in tracked files before explicit acceptance or deliberate eval-file editing. Document the new call and exit outcomes when actually exercised. No benchmark pilot or dependency. Mining body acronyms or mention lines is a separate input, not a claimed result of this design.

- 2026-11-21: draft for owner review. Is explicit reporting plus opt-in retention sufficient, instead of passively recording searches? No format or new verb accepted here.

## As built (v0.6.0-dev.63)

This section amends the proposal above where the code differs; the rest stands as written.

**Proof obligations.** The kernel is `writfold_core::miss` (not `find::propose`), proved in `proofs/Writfold/Miss.lean`:

- `miss::propose(hits, target, eligible, exact) → Offer | Named | Found | Ineligible`. `hits` are the numbered records of `find`'s actual rows in order (suggestions dropped by the caller); the kernel itself looks at the first `FIRST = 5`. The target is always identified: an unknown or ambiguous target is refused by the caller (exit 3) before the kernel, so the kernel takes no "identified" input. `exact` is the number of records the phrase resolves to exactly, so one and several are both a collision. The non-offers say why, for the caller's message; each is a non-offer for the theorems.
- `proposal_only_after_miss`, `no_proposal_when_phrase_names_another` and `offer_iff` as stated above (`offer_iff`: `Offer` iff eligible, `exact = 0` and the target not in the first five). The two theorems about the first five unfold `FIRST` themselves, so the mutant `miss-first-row-only` (`FIRST = 1`) breaks them on a rank-five target, not only a lemma. Mutants: `miss-one-exact-offered`, `miss-ambiguous-offered` (the collision check weakened), `miss-unsupported-offered`, `miss-always-refuses`.
- `miss::accept(owner, eligible_now, pin_matches) → Apply | AlreadyApplied | Refuse` with `owner : Nobody | This | Other` (the `exact_owner` above: `This` is the target alone through this alias; the target by its own ID, another record or several are `Other`). `apply_iff` and `retry_iff` as stated; mutants `alias-pin-ignored`, `alias-recheck-ignored`, `alias-collision-retried`.
- Law R: `propose` is linked to `Calculus.nameable` (`proofs/Calculus/Referent.lean`: the phrase's resolution is `none`, the thing was not shown first, it can carry a name), with `nameable_unresolved`, `nameable_unshown` and `nameable_ambiguous_never` (core mutants `nameable-ignores-resolution`, `nameable-ignores-shown`); `found` and `accept` are declared out.

**Behaviour.**

- `writfold kb propose alias TARGET --phrase PHRASE [--session ID] [--local]`. `--tracked` is refused (exit 1), as is any record option. The phrase is one line with no comma, bracket or quote (it is written into a front-matter list).
- Eligible means a Markdown record: the `aliases` key of #41 is front matter. A JSON record (an asset, whose `aliases` came later with `record asset`) is `ineligible` and the message says to edit it in Git.
- A non-qualifying pair answers the target's row with `phrase`, `first` and `eval` lines, the trailer word `offer` (`named`, `found` or `ineligible`) and exit 2; nothing is queued. An offer answers the proposal's row (trailer `offer=offer`, exit 0).
- The proposal is an ordinary `writfold-proposal/1` file of kind `alias` in the local queue, whatever the marker says. Its ID is the digest of the target and the phrase only, so the same pair from any session is one proposal; it also keeps the target's path, the SHA-256 of its bytes, the KB pin and the first five IDs. `proposals list` summarises it as `alias "PHRASE" for TARGET`; `proposals show` adds `phrase`, `first`, `pin` and `eval` lines instead of `call`. It has no run.
- `proposals accept` answers the target's row with the trailer word `accept` (`applied` or `already-applied`); a refusal is exit 3 and keeps the record and the queue. The write is one `Replace` of the target expecting the bytes recorded at proposal time, under the existing lock, so a change between the check and the write is refused too. The new value appends the phrase to the list as written (`aliases: [a, PHRASE]`), or adds `aliases: [PHRASE]` at the end of the front matter; `updated` is not touched.
- Exercised by `crates/writfold-kb/tests/alias_proposals.rs`: rank five against rank six through the real `find`, a phrase that names a record, a JSON target, an unknown target, a repeated pair from a second session, the tracked marker (no file in the work tree), a target changed since the proposal, a new owner of the phrase, and a retry after the write and before the queue's removal. Not exercised: two processes reporting at the same instant (the queue's create-new link is the existing proposal protocol) and a second clone (the queue is in the Git directory, so a clone has none).

## Decision log

- 2026-11-21: accepted under the owner's standing acceptance of RFCs (owner, 21 November: proceed, review and amend later). #4 and #41 have landed on main (v0.6.0-dev.12).
- 2026-12-03: implemented in v0.6.0-dev.63 (#22) as amended in [As built](#as-built-v060-dev63): the kernel is `miss::propose` and `miss::accept` with an identified target and a count of exact owners, linked to `Calculus.nameable` (law R); only Markdown records are eligible.
