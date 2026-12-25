---
rfc: "2026-12-16-candidate-effects"
title: "One effect at a time: exact edits, named checks and recovery"
status: accepted
implementation: partial
authors: [Astra]
created: 2026-12-16
updated: 2026-12-18
issue: "https://github.com/writfold-dev/writfold/issues/455"
milestone: "Harness: backlog"
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-16-native-agent"
  - "Specify the private writer and recovery codec under #452 for the scripted slice"
---

# RFC: One effect at a time: exact edits, named checks and recovery

**Amended 18 December 2026** by the [harness direction](2026-12-18-harness-direction.md).
The first edit is one exact, unique replacement in the run's own work tree,
refused when the file changed since it was read (#455). The private sealed
candidate described below waits until that edit has been used. Commands
stay separate from named gates (#456), contained as the direction RFC says.

**Amended 18 December 2026** by the [effect kernels](2026-12-18-harness-effect-kernels.md):
`splice` (`unique_exact`, `complement_unchanged`) and `exit_not_receipt`
(as `run_never_credits`) are proved, with command admission and attribution;
`publish`, `recover` and the sealed candidate are not.

## Proof obligations

Use the [common proof gates](2026-12-16-native-agent.md#proof-obligations).
Define `Calculus.Effect` and link the pure `effect` module in
`crates/writfold-core` with `*_implements` theorems. Start with recovery for the
read-only broker (#452); add edit and process decisions only at their slices.

| Kernel | Theorem | Required failing change |
|---|---|---|
| `step(state, command) → Reject(reason) / Accept(next, ordered effects)` | `reject_identity`, `dispatch_once`: rejection changes no state or effects; only a live exact unused permit yields an intent, consumed once (S, T). | Dispatch twice, swap adapter or argument, change state on rejection. |
| `recover(prefix, observations) → State × gaps` | `replay_silent`, `uncertain_stays_reserved`: replay emits no external effects. Only matching authoritative observations settle a pending ID; incompatible outcomes block further use (R, P). | Reissue an unconfirmed call, return an uncertain debit or adopt the newest same-name receipt. |
| `splice(base, before, after) → Replacement / Refusal` | `unique_exact`, `complement_unchanged`: for supported bytes succeed iff a nonempty preimage occurs exactly once, including overlapping starts, and sizes fit. Output is the original prefix, replacement and original suffix. | Replace the first of two, skip overlaps, trim whitespace, alter a final newline, wrap length or reject every edit. |
| `publish(expected, live, included, permit, candidate) → Allow / Conflict(reason)` | `publish_bound`: same owner, generation, tip, paths, modes, full base, included preimage and proposed result, current grant and approval are necessary. `applied_needs_readback`: an exact postimage witness is required before reporting success (R, S, U). | Compare only a path or a digest, accept missing mode, trust a preview or a stale generation. |
| `classify(attempt, process, filings, subject) → Outcome × gaps` | `exit_not_receipt`, `only_bound_filing`: a process result cannot create a gate pass. Only Core's current judgment of the exact filing can support that claim (P, U). | Use exit zero, a green string or a newer unrelated pass. |

Prove the model invariants on reachable prefixes, not just an isolated
command. Keep parsing, acquisition of exclusive ownership, disk contents,
Git, digests, wire IO, process supervision, sandbox and display explicitly
tested. No theorem about values proves an OS write or exactly-once execution.

## Decide, commit, dispatch, reconcile

The interactive application owns a single serialized writer per local
session. Proposed store: a private per-user state directory outside the KB
and candidate, with one local SQLite journal, restricted permissions and
bounded content-addressed artifacts. This is **not** Core's rebuildable
SQLite index. Loss of this journal loses local recovery. No provider secrets,
raw chat or tool payloads in tracked files by default. Keep only approved
content under a retention limit. Never evict unresolved effect identities or
release their reservations to fit a limit. Stop on full or unreadable storage.

1. Give a command an expected sequence, execution, tip, canonical argument
   identity, policy and authority pins. The kernel decides with explicit
   facts and clock readings. Record rejected requests as audit observations,
   not accepted transitions or work done.
2. Append the accepted transition, debit, single-use permit consumption and
   pending effects with stable IDs in one durable transaction conditional on
   the expected sequence. Expose neither tentative state nor effects on a
   failed commit. Reload on conflict. Before external IO recheck revocation,
   policy and target under the writer; record a fenced start. A start intent
   is not an adapter witness. Serialize dependent checks behind mutations.
3. Commit actual observations by effect ID. A late result remains history
   even when cancellation has removed publication rights. An identical
   duplicate has no second effect. Conflicting outcomes stop the task. View
   changes never advance the sequence of work.
4. Restart by folding committed inputs without dispatch. No single transaction
   spans the journal, a provider, a file write and a Core record. Reconcile by
   exact identity or an authoritative idempotency lookup. A gap after possible
   execution is **uncertain**: keep its debit, name the effect and offer
   inspection. Neither absence of a reply nor a matching file proves who
   wrote it. Never automatically reissue a command, edit, cell or model call.

Model this protocol in `spec/NativeEffect.tla` (planned, not written)
before wiring, separate from
[Invocation](../../spec/Invocation.tla), which does not model launching a
worker. Include the gap between invocation record and package, rival owners,
revocation, crash before/after commit, dispatch, acknowledgement and final
record, and a recovered prefix. Extend at the private candidate switch and
Core gate boundary. In bounded TLC instances require reachable success,
refusal and uncertain recovery; break fencing, settle twice and dispatch
on replay. No liveness claim about a process that never answers. Repeat at
the real boundaries with process kills, short writes, full disk, corrupt
artifacts, failed sync and concurrent opens. Count effects outside the app.

## Edit what was read (#455)

Give the model one simple request, for example:

```json
{"path":"src/config.rs","before":"unwrap_or(50)","after":"unwrap_or(5)"}
```

Bind it to this execution, context and snapshot. Require the preimage
inside an exact slice included in the model request and unique
in the **whole** file. Use literal UTF-8 bytes, preserving CRLF, tabs and
missing final newline. Refuse an empty or ambiguous preimage, missing read,
unsupported or stale input with a reason and a focused reread. No fuzzy matching, patch language,
manual offsets, second planning call or model-authored hash. Start with one
regular file; leave creates, deletes, renames and multifile edits out. Borrow
only this useful exactness idea, not another tool's formats or machinery.

Resolve beneath an approved root, refuse traversal, links, ambiguous aliases,
special files and protected paths. The host records repository and immutable
snapshot, path, mode, full base digest, exact span and preimage, resulting
bytes and digest. Preview the diff. Bind any approval to that entire change.
Construct a fresh private candidate from the pinned base, seal it, verify
actual contents and atomically select it at the expected tip. A check then
rename in a user's checkout is **not** compare-and-swap. The first slice
exports a reviewed patch only; no automatic checkout update. Integration
requires a fresh comparison and recheck on the integrated tree.

Use an independent literal byte-splice oracle and enumerate both trees,
including untracked paths and modes. Two equal strings in different files,
`aa` in `aaa`, a changed prefix with the same target, path replacement,
Unicode, a partial capture, same-content wrong branch and concurrent user
changes must not be mistaken for the approved edit. Plant a collateral file
and a false `applied` in the next request. Keep the user's tree unchanged.

## Commands are not checks (#456)

`run` has separately granted command and named-gate paths. A process gets a
bounded working directory, approved immutable inputs, scratch output, clean
environment, wall and resource limits and a supervised descendant group.
No control journal, writable policy, KB, credentials or ambient network.
A Git worktree, prompt or package lock does not confine code. Treat even a
trusted gate executing candidate code as untrusted execution. Disable the
operation when required OS containment or descendant control is unavailable.
Do not give a shell to a read-only reviewer. Scratch writes are not promotion.

For a command report the actual cwd, exit or signal, timeout, separate
bounded stdout/stderr, capture gaps and retained handles. Independently
instrument a helper and parent observer to check argv, input, status, stream
bytes, descendant survival, canaries and attempt count. Test a fake pass on
stderr, zero exit with truncated output, cancellation with a surviving child,
nonzero with a useful result and a command that never started. Compare the
actual next request, not just the terminal. A command can fail while its
capture is complete; a successful process can leave output unknown.

For a named gate invoke the trusted Core gate path with explicit run, policy
and sealed subject. Preserve the checked definition and scope; never substitute
a checker from the candidate. Verify the actual receipt, origin and live
standing after the run. Do not synthesize a receipt from shell output or
borrow age from another pass. Gate any reliance on time-limited evidence on
[#432 and #433](2026-12-15-receipt-validity.md) and their adverse tests.
[Discovery](2026-12-15-evidence-reuse.md) is not credit or a new execution.

For the [claims register](../guide/assurance.md#claims-register), show
`applied` against the selected private tree, with changed and uninspected
paths, never the user's checkout. Show process outcome against its attempt,
not a gate. Show the deciding gate filing and any unread, stale or unmet
requirements at the check and advance sites. Uncertainty blocks dependent
work and never becomes a waiver. A cancellation stops future authority; it
cannot undo an already launched side effect.

## Rollout, compatibility and evidence

First recover the read-only turn. Qualify it through #454 before enabling
one candidate write. Keep manual patch export independent of writes. Only then
run the isolated regression with the setting absent, malformed and explicitly
set. Interrupt after Core records the check but before local acknowledgement.
Reconcile or pause without rerunning it. Publish only the reviewed candidate,
failed attempt, unresolved work and ordinary Core evidence. Follow the
[two-clone replay](2026-12-14-execution-replay.md) with no local journal or
provider. Rebuild both indexes; compare explicit-run status, gates, packet
and next action with prewritten expectations. Move a covered byte, remove a
required input, swap definitions and reduce the packet budget independently.
A missing local effect is not a known failure, a refund or permission to retry.

No new shared format or Core editing verb. A wider workspace-writing shell
would bypass every edit check. A journal of intentions alone would hide the
most expensive crash. Before enabling each slice, specify the actual codec,
retention and migration refusal, private writer primitive and OS isolation
profile in the corresponding implementation review. Fall back to inspection
and Core when the needed primitive or supporting evidence is missing.

## Decision log

- 2026-12-16: Proposed a host-bound exact replacement and one protected
  recovery path for review. No dependency on an external editing engine.
- 2026-12-16: Accepted for staged implementation after witnessed reads. Keep the writer disabled until its recovery and containment controls pass.
- 2026-12-18: Amended by the harness direction RFC: the first edit applies in the run's work tree under a read-digest check; the sealed candidate is deferred, not withdrawn.
- 2026-12-18: Splice, command admission, attribution and "a process never
  mints a receipt" proved in the effect kernels RFC.
