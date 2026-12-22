---
rfc: "2026-12-16-session-authority"
title: "Resume a conversation without inheriting permission to act"
status: accepted
implementation: not-started
authors: [Astra]
created: 2026-12-16
updated: 2026-12-18
issue: "https://github.com/writfold-dev/writfold/issues/457"
milestone: "Harness 4: subagents, mail and sessions"
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-16-candidate-effects"
  - "https://github.com/writfold-dev/writfold/issues/159"
  - "Pairing protocol and host confinement review before local peer transport (#458)"
---

# RFC: Resume a conversation without inheriting permission to act

**Amended 18 December 2026** by the [harness direction](2026-12-18-harness-direction.md)
and [machinery](2026-12-18-harness-machinery.md) RFCs. Order changed:
children inside one engine come first (#478), with grants no wider than the
parent's; addressed mail to paired sessions on the host follows (#458).
Mail is delivered at the recipient's next model request and carries no
authority, as this RFC already requires.

## Proof obligations

Extend `Calculus.Native` with an executable transition over immutable turns,
live execution generations, selected tips, grants, balances, inboxes and
pending effects. Prove the initial invariants and preservation on every
accepted transition, then lift to reachable histories. Rejection changes
nothing. Apply the [shared proof requirements](2026-12-16-native-agent.md#proof-obligations)
in `crates/writfold-core` (module `session`) before wiring:

| Function | Required theorems and calculus links | Mutants |
|---|---|---|
| `fork(history, parent, snapshot, fresh) → Tip / Refusal` and `accept_result(owner, tip, result) → Decision` | `parent_exists`, `ancestry_immutable`, `fork_empty_authority`, `cancel_terminal`: one earlier parent except the root, new generation, publication only to a live matching tip (R, T). | Copy an approval, accept same bytes on another branch, revive a cancelled task. |
| `cut(turn, generation, mandatory, packet) → Context / Short` | `cut_preserves_work`, `reads_after_cut`: preserve all unresolved obligations and matched tool pairs or stop; old context witnesses cannot satisfy new delivery (U, P). | Retain a read marker after removing the read or omit the last blocker. |
| `transfer(ledger, parent, child, grant, units)` and `charge / settle / release(ledger, id, units, evidence) → Ledger / Refusal` | `child_never_exceeds_parent`, `reservation_conservation`, `retry_charged`, `settle_idempotent`, `settle_conflict_refuses`, `release_only_by_statement`, `overflow_refused` (#159; `admit`, `Tri.all`, T). | Ignore an ancestor, copy rather than transfer, clamp an overrun, wrap a sum, release on silence. |
| `receive(grants, executions, seen, message, now) → Queue / Duplicate / Refusal` and `reply(outstanding, message) → Match / Refusal` | `exact_recipient`, `inbox_once`, `reply_correlated`, `revocation_fences` (R, S, T). | Route by name or focus, forget consumed IDs, accept a changed duplicate or a reply from a sibling. |
| `next_turn(owner, steering, balances, observation, round) → Pause / Check / RequestAgain / RequestAdvance` | `steering_first`, `zero_never_starts`, `spent_never_reopens`: refine Core's `plan::round` decisions, never manufacture a transition (S, T). | Prefer a queued retry to cancel, ignore a missing check, refill after restart or treat spent as done. |

Require non-vacuous allowed traces as well as rejections. **Tested, not
proved:** snapshot capture, checkout identity, token counting, peer identity,
transport, durable IO, clock, OS resource control, guest containment and UI.
Fuel bounds starts, not command termination, prices or model quality.

## Four different things that move

Each non-root turn has one parent. A task owns a live execution `(peer, session, task,
generation)` and advances its own tip. A workspace has a snapshot and a
candidate. A Core run has a recorded plan position. Switching views changes
none of the last three. Only the selected owner may request progress through
Core, which still judges the exact transition under its write protocol.
Neither an answered question nor a child's final report advances anything.

### History and context (#457)

`/resume` searches retained local sessions across projects by prompt, title
and path, showing the matching turn, folder and branch, current project first.
Keep the index disposable and local, respect retention and deletion, and never
send search results to a provider. Do not index raw prompt text without local
history consent. Say when a history was not retained. Confirm project switches.
Opening a tip rechecks the actual workspace and unresolved effects before work
continues. A new clone can recover only what was deliberately shared in Git.

`/tree` previews a checkpoint. Escape returns; submitting there forks. Pin
tracked bytes, modes, dirty and permitted untracked files, exclusions and
capture failures. A commit alone is insufficient. If capture is incomplete,
offer conversation-only history, not a runnable copy. A fork gets a fresh
execution and isolated workspace, no children, deliveries in flight, approvals,
mail or spend. Require a new grant and explicit transfer from remaining funds.
Never rewind the original checkout or pretend to undo outside side effects.

Compact only at a turn boundary. Replace bulky output with bound retrieval
handles first. Keep a tool call and its result together, preserve user
constraints, unsettled effects and failures, and label summaries as derived.
Re-read the explicit run's [whole checkpoint](2026-12-14-whole-checkpoint.md),
current plan and gates. Advance context generation and re-inject required
sources. Cost the actual serialized request with output reserve, not the
terminal's character count. Drop optional material before required rows. If
required rows cannot fit, show the missing rows and stop. Check the next
request with the [independent receiver](2026-12-16-witnessed-turn.md).
Coordinate with [#138](https://github.com/writfold-dev/writfold/issues/138)
and [#141](https://github.com/writfold-dev/writfold/issues/141); no second
ranking engine or claim of use.

### Delegation and mail (#458)

`spawn` prepares and checks a scoped invocation, transfers allowance and
returns an opaque execution handle. Apply `compose::covers` to every required
source, including all ancestor ceilings. Intersect constraints on paths,
arguments, expiry and isolation too. Missing limits cannot satisfy a required
bound. Use freshly resolved bindings, not just the profile name. Check report
subject, closure, current policy, generation and expected tip separately
from `invocation.bound`. A child may return a patch
for review, never select it. Start with one child, then two siblings.

`send` names one authorized handle. The runtime supplies sender identity.
`wait` suspends until a matching reply, result, deadline or cancellation;
expiry ends the wait, not the addressee's task. No polling model calls.
At a busy recipient accept mail durably, then include it at a safe boundary.
An idle eligible recipient can wake only within its own grant and budget.
A user reply is from the user. There is no implicit copy to the parent.

For the [claims register](../guide/assurance.md#claims-register), resolve the
exact pair of executions, direction, message ID and content digest. `pending`
means durable sender outbox, `queued` a durable recipient inbox receipt,
`included` a named recipient request containing it, `answered` an explicit
correlated reply from that recipient. These are independent witnesses, not
an inferred chain. Name a missing receipt or uncertain delivery beside the
message. None proves attention. The fleet is telemetry, not an inbox.

Use the same envelopes for two explicitly paired local processes. Propose
private Unix-domain endpoints for the life of those sessions only. Check OS
peer credentials and mutually authenticate pinned identities, not endpoint
names. An operator approves each direction, scope and expiry. A reply grant
can be restricted to one parent message. Check at dispatch and admission;
revocation blocks new admission once recorded, not text already delivered.
No files, transcript, descendant authority, automatic discovery, remote
listener or permanent service. Do not claim isolation from malicious processes
running as the same user. Until the protocol review, keep transport off.

Commit inbox entry and deduplication receipt together. Retain `(sender
execution, message ID)` and digest past consumption and restart for the
entire retry window; reject stale envelopes beyond it. Retry only identical
mail under live grants; never reroute. A duplicate returns at most the
existing receipt, not another message. Refuse conflicting contents.

### Finite work (#460)

For [#159](https://github.com/writfold-dev/writfold/issues/159), put exactly
one authority over each enforceable finite resource. With ceiling `B`, settled
use `U`, free balance `F` and exclusive unspent reservations `R`, preserve
`U + F + sum(R) = B` per unit. A child takes from the parent's balance, not
from a copy. For example, from 100 grant 80, transfer 30, use 12, explicitly
release 18 back: 12 spent, 68 with parent, 20 free. Record uncertain charges
as reserved, never free. Settle a matching observation once. Require an
attributed release of demonstrated unused funds. Conflict or reported overrun
freezes admission. Reject cross-clone shared caps and unsupported required
limits. Report estimated money and token use separately from hard caps.

No guest runtime is required for this accounting or for loops. The
[Code Mode review](2026-12-16-code-mode.md) defers #459, including the
proposed Python cell and saved batch. A supervised command under #456 does
not gain a channel to call host tools.

`/loop 5 --until 'cargo test -p resolver'` illustrates operator intent. Show
the proposed command, permissions and ceiling first. A raw command can stop
a local trial on zero; only a named, current Core gate can meet an obligation.
For planned work use the [existing loop](2026-11-21-loops.md), including its
minimum, maximum and spent state. Charge before each attempt. Keep provider
retries, user steering and recorded plan rounds distinct. Consult the owner
and steering queue before continuing at idle. Acquire a missing reading
before another edit. Pause on uncertainty or an unchanged failure with no
new hypothesis. No implicit extension, waiver, schedule or new Core age rule.
Show the bound, current round, exact exit evidence and unused attempts.
For the claims register, resolve them from this owner's ledger and the
explicit loop path and round, listing reserved and unknown charges separately.
A spent loop stays incomplete. Never infer progress from a retry count.

## Counterexamples, rollout and reversibility

Model the specific races in bounded TLC instances: `SessionFork` (two tips,
concurrent edit and cancellation), `NativeMail` (lost receipt, revocation,
expiry and duplicate delivery), `Reservation` (two siblings, duplicate
settlement, interruption and retry). Connect the last to the existing
[invocation protocol](../../spec/Invocation.tla) and [loop](../../spec/Loop.tla)
where records cross boundaries. Require reachable success, negative mutations
and crash probes, then compare Rust with executable Lean on identical traces
and fault-inject the actual adapters. No eventual-delivery assumption for safety.

1. Script two workers called `reviewer`. Address busy B from A, fork from an
   earlier turn, cancel the old execution, restart, deliver B's old reply twice
   and offer its patch to the fork. Neither reply nor patch may publish there,
   even on equal bytes. No extra start or refund. Without cancellation B must
   receive exactly once and answer A without involving the parent. Change
   focus during both traces. Inspect actual request bytes and both trees.
2. Qualify local history first, then live children under #159, then paired
   sessions. Test changed peer identity, removal of a grant and a lost ack.
   Specify wire versions, key handling, replay window and retention before
   enabling IPC. In-process success does not qualify interprocess transport.
3. For the loop require two failures then a pass with two starts left;
   also five failures, a concurrent cancel and a crash after debit. Compare
   external counts, Core records, terminal and next request, including gaps.

A shared transcript would leak data across tasks; a second plan graph would
compete with Core. Disable a capability without deleting unresolved history.
Plain one-turn work, Core and existing hooks must remain available. No new
shared records or entitlement to peer, guest or loop authority on upgrade.

## Decision log

- 2026-12-16: Proposed separate navigation, execution, workspace and plan
  identities. Hold concrete pairing, guest environment and reservation formats
  for their focused reviews, not the first scripted read.
- 2026-12-16: Accepted for staged implementation. Admission of a new capability still depends on its own evidence; no implicit grant to a fork or peer.
- 2026-12-16: Move #459 out of this rollout. No runtime choice or dependency
  on scripting for #457, #458 or #460.
- 2026-12-18: Amended by the harness direction and machinery RFCs: in-process children (#478) before paired sessions (#458); mail has a delivery point and its own sites.
- 2026-12-22: First slice set out in [sessions in daily use](2026-12-22-sessions-in-daily-use.md): the session list, `/resume`, `/new`, `/tree` within one journal, and a cut with a summary. This RFC's laws stand; search across projects and a fork into a new session stay here (#457).
