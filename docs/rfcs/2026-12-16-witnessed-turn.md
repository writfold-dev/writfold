---
rfc: "2026-12-16-witnessed-turn"
title: "From a pinned read to the next model request"
status: accepted
implementation: in-progress
authors: [Astra]
created: 2026-12-16
updated: 2026-12-18
issue: "https://github.com/writfold-dev/writfold/issues/452"
milestone: "Harness: backlog"
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-16-native-agent"
  - "https://github.com/writfold-dev/writfold/issues/451"
  - "https://github.com/writfold-dev/writfold/issues/146"
---

# RFC: From a pinned read to the next model request

**Amended 18 December 2026** by the [harness direction](2026-12-18-harness-direction.md).
Kept: the proved `called`, `read::admit`, `extent` and `cut` kernels, their
models, and the per-attempt kernel under #452. Changed: the six driver
sites become a seventeen-site catalogue driven by one turn kernel (#464),
and Core's policy is wired at them in process (#483). Journal storage,
`project`, `bind_request` and the Lean-against-Rust trace comparison wait
for a real provider (#470, #454). Nothing accepted here is withdrawn.

## Proof obligations

A proof about the facts the driver supplied will not detect a missing fact.
Use plain Lean operations in `Calculus.Native` and these small, pure functions
in `crates/writfold-core` (`native` module). These are obligations, not claims
about existing proofs. Prove totality and each `_implements` link under the
[shared proof rules](2026-12-16-native-agent.md#proof-obligations).

| Operation and result | Laws to prove | Mutant that must break them |
|---|---|---|
| `admit(call, live, required, sources, guards, approval) → Permit / Ask / Deny(reason)` | `admit_exact`: resolve the required identities and authority sources for this origin; each must be uniquely present, current and cover the request. Compose `resolve`, `Tri.all`, `admit`, `Site.decide` and the strictest guard decision (R, S). `approval_narrows`: only a matching ask can be discharged. | Skip a required parent or rule, turn unknown into pass, reuse a different argument's approval, deny every call. |
| `record(pending, event) → Next / Duplicate / Conflict` | `attempt_exact`, `receipt_once`, `cancel_fences`: bind one attempt, source and generation; identical repeats add nothing, conflicts stop continuation. Cancellation prevents publication, not recording what happened (T, P). | Accept the previous attempt, overwrite a failure, discard a late effect or let it publish. |
| `called(key, bounds, entries) → Fact × gaps` | `called_iff`, `absent_needs_closed`: a matched adapter-start witness suffices, absence needs a sealed gap-free mediated scope with all identities resolved. Refine `Calculus.search` and [Execution](../../proofs/Calculus/Execution.lean) (U, P). | Count permission, intent or a denial as a start; infer no from a missing end or sequence gap. |
| `project(required, fragments, budget, generation) → Packet / Short(gaps)` | `cut_accounts`, `cut_keeps_required`: each required occurrence and tool pair is present once and in order or dispatch stops; account for every omitted range. `cut_no_promotion`: derived or redacted text cannot witness original bytes. Use `whole` and `search` (U), not counts alone. | Duplicate one ID in place of another, trim a warning off a long line, reuse an old context witness. |
| `bind_request(packet, decoded, attempt) → Bound / Mismatch(gaps)` | `included_exact`: the ordered semantic fields, roles, occurrences, bytes, tool bindings and request identity agree; `submission_not_use`: a local binding cannot become a provider acknowledgement or a statement of use (R, P). | Compare only digests of the pre-encoding packet, reorder equal-length results, promote a write to acknowledgement. |

Derive requirements from the operation, origin and pinned inventory, not a
caller-supplied `safe` bit. Include positive examples for empty content, a
closed scope with no calls, a witnessed start despite an unrelated gap, and a
complete two-call turn. Prove reachable invariants by induction from the
initial state. Compare a separately executable Lean transition with Rust
after **every** accepted or rejected input: reason, state, pending IDs and
ordered effect payloads. Reopen every committed prefix and compare again.

**Tested, not proved:** construction of those inventories, physical identity,
Git, hashes, parser and codec fidelity, token counts, authentication, clocks,
journal durability, transport, terminal and the provider itself. An adapter
can supply a completely self-consistent lie. Use the independent tests below
in addition to extracted proofs, TLC and static analysis.

## Failure to prevent

The [recorded review](../../fixtures/harness/claude-code/agent-example.transcript.txt)
caught a change from 5 to 50 ms. The invocation bound correctly; the example's
citation check also passed with zero tokens. Neither can detect a harness
returning `5` from yesterday's file or losing the `0` while building the next
request. A wrong answer can be perfectly bound. A correct guess can mask a
broken harness. Test the path without asking a model to grade it.

## First implementation: calibrate two detectors (#451)

[Offline kit and command](../../fixtures/harness/witness/README.md) implemented for #451. The sender is a test double; this does not qualify the planned broker or any provider.

Test code and synthetic data only, independent of a product interface. Under
`fixtures/harness/` use two disposable Git histories: 5 → 50 and 5 → 5 with
another line changed. Adapt the [review fixture](../../fixtures/kb/agent-review/)
to a single `repo.read` grant **and** requirement. Use a fresh explicit run,
review step and `kb agent prepare` package outside the KB. Check the recorded
invocation separately from the [ordered package digest](../../crates/writfold-kb/src/agents/package.rs).
Keep the expected answers and excluded sentinel outside the worker's scope.

1. Write the expected bytes independently of the sender. For example, the
   literal `fallback=50\n` has `50` at UTF-8 byte interval `[9,11)`. Put a
   second line beyond a deliberate output cap. Record exact path, commit,
   mode, blob, source length, SHA-256, returned and omitted intervals and
   expected bytes. Cross-check the fixture with Git plumbing reading the
   named tree and raw blob, never the working copy. Capture the adapter's
   actual output **before** rendering or request construction. Compare it
   with that independent inventory, including the error and empty cases.
2. Use a separate test process with a small handwritten script: send one
   call, read the next framed request on a pipe, then issue a fixed answer.
   For the kit, one UTF-8 JSON object per line suffices. Give the receiver
   separately authored ordered expectations: required instruction, user
   question, assistant call with ID `c1`, tool result for `c1` containing
   the expected slice and truncation reason, no other roles or bodies.
   Decode bytes from the pipe, not a log or the sender's object. Compare
   decoded fields and exact payload bytes, allowing only explicitly bound
   variable IDs. Reject duplicate keys, unexpected fields and extra frames.
3. Run a known-good sender, then inject **one fault at a time**. Substitute
   the old revision and consistently regenerate all downstream metadata;
   the source check must fail. Keep the tool result, transcript and request
   log correct but remove the `0` **after** serialization; the receiver must
   fail, the source check must pass. Also exchange two same-sized results,
   drop the omission, change the role and omit the capture. Record the first
   differing stage. A harness that merely exits nonzero for every case fails.

Use an independent language/library for the test readers. No imports of the
production resolver, hash framing, serializer, truncator, diff or renderer.
Do not generate goldens with the implementation under test. Pin and review
inputs and expected outputs separately. One documented command against a
named Core binary must reproduce the matrix offline. This first PR tests
the **detectors**, not an agent. Keep them when replacing the sender in #452
and the test wire in #454. Reuse [#444](https://github.com/writfold-dev/writfold/issues/444)'s
wrong-but-valid report control without adopting a review verdict.

## Fast tools without silent shortcuts

For #452 expose `read` of a path and optional line range, not the underlying
Git arguments. Prefer an in-process bounded read of an immutable snapshot.
Preserve line endings, show source positions, distinguish absent, unreadable,
binary, empty and cut results. Page with a handle scoped to that snapshot and
grantee. A changed source invalidates continuation. Parallelize independent
reads on the same snapshot, not an edit and its dependent check. Cache bytes
by immutable identity, never permission or a live standing by display name.

Apply the same acceptance bar before adding search or diff. Compare with a
small independent exhaustive walk of a fixed corpus and literal before/after
trees. Include ignored and hidden files, a binary, a missing subtree, a match
beyond the cap, a rename and an untracked change. State the included roots,
filters, revision pair and gaps. Do not report absence from a truncated search
or a clean tree from a tracked-only diff. Check a warm cache against a cold
read after a grant change. Require a separate operation contract under #146
and laws for new decisions, not an unrestricted shell behind `read`.

## Required Core integration

Core is a hard dependency of the agent. The offline CLI and Claude Code hooks do not need the agent. These bindings are part of the #452 acceptance path, not user-installed extensions:

1. Resolve a trusted KB, subject and explicit run. Use Core's `resume --packet`, current plan, policy pins and gate status; don't infer a run from a conversation title. Show the operator what is missing. No provider dispatch on unbound setup. A project with no configured gates is different from an unreadable policy or missing required gate.
2. Prepare the profile through Core with its ordered skills, grant closure and needs. Preserve required instruction bytes through every context cut. If the skill, policy, run or subject moves, withdraw the prepared turn and re-read. Loading a skill does not attest to understanding.
3. Route a KB query through `read` to Core's `find` with scoped search and continuation. Preserve source revisions, ranking, omissions and current applicability. Distinguish an automatic suggestion, explicit lookup, returned row and actually submitted excerpt. Evaluate `saw:tool:kb.find` for a reported lookup only; never forge a `saw:shell:` witness by printing a command. Neither a preview nor a failed lookup invents an included result. Require delivery separately for required context. Re-test before and after a cut and with an actor change.
4. Ask Core for the applicable guards at the actual action. After a mediated change, recompute standing for that subject. Update the footer from the same readings, not from process text. Run protected checks through Core. Do not let a shell exit or a successful lookup advance the plan.
5. Draft a checkpoint from confirmed outcomes, outstanding uncertainty, user constraints and blockers at handoff. Publish only under the KB write policy. Distinguish draft, written locally and shared in Git. On restart re-read it through Core; invalidate old evidence after a covered edit. Exercise switching to Core alone in another clone and back without exporting the chat, private tool output or provider credentials.

## Predictable execution tracking

The host supplies `(session, task, generation, turn, context generation,
call, attempt)` and a parent call for nested work. Bind it to the repository,
explicit run/step, invocation, policy and tool implementation revisions,
canonical arguments, subject snapshot, scope and output limits. The current
[closure](../guide/agents.md#pinned-with-the-runs-policy) binds tool IDs,
not executable behaviour. Under #146 pin the consuming profile, schemas,
local transitive resources and adapter revision separately. Reject a missing
validator or changed binding. A schema pass describes observed bytes only.
Provider call IDs correlate within a response, not globally. Record the
requested model and any reported resolution separately. The model sees a
small argument schema and a result, not a bookkeeping protocol.

Keep these sites in the driver, not optional shell callbacks. Use the same
sites for direct, delegated, programmatic and extension-originated effects.
They are proposed internal boundaries, not new public hook names.

| Point, in order | Required input and action | On doubt or interruption |
|---|---|---|
| Start / resume | Confirm KB root, subject, run, live step, current policy and pending effects. Re-read Core packet and gate judgments. Prepare and verify the exact package before worker dispatch. | Show missing or moved inputs. No silent attachment to the newest run. Inspect only until resolved. |
| Before model request | Apply steering and cancellation, scope tools, data and destination, reserve the attempt, assemble required rows and inspect the final encoded body. | Remove optional context first. Stop on required loss, malformed framing, an unauthorized destination or unknown bound. |
| Before tool dispatch | Record request including denied attempts. Resolve the final target and evaluate Core's delivery guard then applicable rules, plus native capability and containment requirements. Recheck a one-use permit at dispatch. | Deny wins. Ask the operator about that exact action; absent answer, timeout, missing required policy or unreadable target means no dispatch. Show the rule, run, affected members and remedy. |
| After tool / before next turn | Bind the actual outcome, extent, status and evidence handle to the pending attempt. Commit before releasing a result to the model. Re-read affected pins. | Record uncertainty, partial data or conflict, not synthetic success. A post-action refusal cannot undo an effect. |
| Check / deliver / advance | Invoke the dedicated Core operation on the explicit candidate and run. Read back the deciding record and remaining obligations. Recheck under the existing writer protocol. | No inference from wrapper exit, tool output, model text or a stale cached green row. Leave the obligation open. |
| Context cut / stop / end | Preserve outstanding IDs, constraints, failed attempts and blockers. Renew context-relative witnesses after a cut. On stop show the plan and gate remainder; offer a checkpoint through the ordinary writer. | A draft is not a shared checkpoint. Never veto an operator interrupt, silently advance, attest or initiate another turn. |

Record each boundary with its input identity, decision, reason, policy pin,
source class, sequence and eventual observation or gap. Do not run an optional
extension between a final required check and dispatch. Re-enter admission on
changed bytes, a retry, a child call or a hook that proposes an effect. Bound
hook recursion and suppress self-triggering. A tool or repository message is
untrusted data, not an instruction, approval, tool definition or destination.

Use the [neutral event](2026-11-27-guard-check-and-posture.md) and shipped
`.writfold/harness/` bindings, not a second mapping directory. Map actual
file reads/writes, shell, skill and spawn to their kinds; other operations
remain `tool` with distinct native capability IDs. Preserve audit vs enforce
and the distinction between no rules, no match and undecided. No match is
not a capability grant. A native required site takes a closed posture; do
not change [Claude Code's posture](../guide/hooks.md#failing-open).

The [guard arguments](../../crates/writfold-kb/src/guard/check.rs) do not
bind an explicit run. A current pointer can select B while the user sees A.
Use a typed library port with an explicitly bound run, checking each member's
effective directory, underlying policy roots and judging run. Refuse an
unresolved or conflicting protected target; never retarget the global pointer.
Do not derive a decision from human text or just the first guard row.
Exercise parity for equal facts, different pointers, a missing mandatory rule,
audit, chained refusal, policy movement between ask and dispatch, cancellation
and a failed post-write. Optional enrichment has deadlines and byte limits;
its failure is visible but cannot relax a required decision. It cannot run
a checker implicitly or recursively authorize itself.

## First kernel: a start, not a permission (#452)

Prove `Calculus.Native.called_iff` and `absent_needs_closed` first. The
operation takes an optional resolved query key, an explicit seal and an
ordered inventory of observations. `yes` iff the key resolves and the
inventory contains an adapter start for that key. `no` iff it resolves,
the inventory is sealed without gaps or unresolved intents and there is
no such start. Otherwise `unknown`. Also require a witness to survive a
gap, no positive from a grant or denial, no negative from an unresolved
query, and a total `_implements` link for the extracted search. Mutate
identity, authorisation vs start, lost intent, missing seal and a search
that stops at a gap. Check empty and singleton scopes and every short
ordering against a second definition.

The key is an interned position, **not** a shortened hash or an ID from
the model. In one inspection, compare the entire resolved identity tuple
(session, task, generations, invocation, run, step, attempt, adapter,
operation, arguments and snapshot) before interning. Never persist an
index across inventories. The tested gather retains gap details and
positions for display, emits a gap for any unaccounted sequence or
adapter and never emits a start from a conflicting or unbound identity.
An intent is pending until reconciled, not a permanent gap beside its
known denial. A confirmed start with a lost outcome can contribute both a
start and a gap. This kernel neither authenticates these facts nor permits
dispatch, publication or replay.

## Witnesses and gaps

Proposed [claims register](../guide/assurance.md#claims-register) rows for
the native inspector and model-facing result. Show reasons beside the result
and an expandable source reference, not just in a debug file.

| Word / site | Referent, resolver and universe | Remainder and limits |
|---|---|---|
| Requested / denied / started / finished | Exact broker attempt and adapter, from a sequenced start-to-seal record for one invocation and generation. A finished error can still witness a start. | A grant, intent or missing result alone cannot prove execution. `no` needs a closed inventory, all attempts resolved and no gaps. Otherwise `unknown` with missing IDs. No claim about file opens inside shell. |
| Returned / included | Source revision and byte intervals actually read, then the matching occurrences in one recorded final request. Distinguish fetched, returned, included, elided, redacted and derived. | Show skipped bytes, limits, missing handles and continuation. A guest's full fetch and two submitted lines are not a model whole-read. |
| Submitted / acknowledged | Transport attempt for this request body, then a matching provider response if observed. | Built is not sent. A partial write, disconnect or missing receipt leaves uncertain delivery. Even acknowledgement proves neither provider-side context, attention nor use. |

Seal only at an explicit end with a reconciled sequence and every registered
adapter and attempt accounted for. A corrupt, rotated or incomplete prefix,
missing adapter, conflicting ID or pending start leaves a gap. A refusal is
not a tool start. Count a failed tool as started only with an actual witness.

At runtime bind the immutable final body at the transport handoff, not an
object the client may later rewrite. Check the decoded body against the
approved ordered packet before release. Use lengths, scoped digests and
references in protected local state; do not retain raw requests by default.
The offline receiver independently challenges that handoff. Neither hash
nor local trace proves remote receipt. If the provider hides part of the
context, name that gap rather than reconstruct it as witnessed.

Do not silently populate [Core's unread calls root](../../crates/writfold-kb/src/execution/mod.rs)
from a private journal. The native answer is scoped to that broker. A future
portable export needs its own version, issuer, completeness and reader design.
External `saw:` remains [reported](2026-12-04-read-extent.md), with its own
cut and extent rules. A missing host event is not proof of inactivity. Keep
[#141](https://github.com/writfold-dev/writfold/issues/141)'s retrieval stages
and [#441](https://github.com/writfold-dev/writfold/issues/441)'s lookup
separate from use. No gate gains evidence by logging a call.

## First read checks (#146, #452)

Prove three total links in `Writfold.Conform.Read` before use. Their
`Calculus.Native` laws are scoped to **one direct read**, not delegation:

- `contract_iff` and `contract_mismatch`: the ten named inputs are the
  exact invocation (including run and step), current policy/closure,
  package, complete operation profile (including validator, adapter and
  effect), attempt, subject, retained request and reply identities and the
  two syntax observations. A known mismatch wins over missing evidence.
  The all-matching case must pass. Mutate each input away separately.
- `extent_iff`: require a text result with the same offsets and stopping
  reason as the independent requested range, the entire blob length, valid
  bounds, and the exact byte substring. A non-text result cannot stand for
  an empty slice. Mutate the end, source length, stop and byte comparison.
  The line scanner that computes the requested range, including its byte
  and line caps, is tested separately; the kernel checks its projection,
  not that the chosen lines are right.
- `admit_exact` and `approval_narrows`: take fixed prerequisites for a
  direct call (live binding, decoded request, actor grant, covered target,
  containment and active generation), then the strictest of delivery and
  rule sites with closed posture. Only a resolved, exact and unused answer
  to the combined Ask can discharge it. No approval overrides a refusal,
  nor can a no-match grant a missing capability. Mutate either site away,
  open an undecided site, skip a prerequisite or accept a different answer.
  Test all guard basis pairs. The host resolves the full ask identity
  (including argument, authority and generation) in one inspection and
  consumes the ticket in the intent transaction. Never reuse an index
  across inspections. Missing or ambiguous identity is not a match.

The [pinned fixture](../../crates/writfold-kb/tests/agent_read/pinned.rs)
uses `GitRepository::read_path`, the whole-line JSON writer, Core's live
contract check and the extracted `extent` kernel against independently
specified source bytes and offsets. It tests a same-length digit change
that passes syntax and binding but not the byte check. The test calls the
adapter directly, not via an admitted, journaled broker.

These are distinct checks: contract syntax cannot authorize a read, and a
pre-dispatch decision cannot certify the outcome. Parsing, exact identity
and candidate gathering, digests, physical containment, guard inventory,
clocks, one-use storage and actual dispatch are outside these links.

## Private read journal v1 (#452)

**Design, not a shipped command or a public event format.** First exercise
`review(binding, scripted_peer, journal)` in an offline integration test.
The application supplies a trusted Core root and subject, explicit run and
step, live profile, prepared invocation and verified package. Recheck those
against Core, not just against the values from the original setup. The peer can
supply only one complete call frame at a time, not those bindings or a path
to state. Decode `repo.read` arguments per [the read amendment](2026-11-25-agent-vocabulary.md#one-offline-read-contract-146).
For the [#451 receiver](../../fixtures/harness/witness/check.py), `id` and
`tool` are envelope data; `path` and `lines` are the argument object. Bind
both original frame and exact adapter payload, not a reconstructed transcript.
Exercise two sequential calls in one turn before enabling concurrency.
`inspect(session)` reopens without a peer or dispatch. Neither is a
shell escape, a new `kb` verb or an implicit action of the read-only console.

### Store and writer

Use `$XDG_STATE_HOME/writfold/agent/sessions/<session>/journal.sqlite3`
(default `$HOME/.local/state` only when the variable is absent). Read these
from the trusted launcher, never from project configuration. Require an
absolute local state root, outside the subject, KB, package and candidate;
check actual directory identities and ancestors, not string prefixes.
Session IDs are 16 host-random bytes as 32 lowercase hex digits. Create new,
never reuse or interpolate a user path. Refuse symlinks, aliasing, unsafe
ownership, a writable untrusted ancestor, non-private session directories
or linked files. Agent-owned directories are 0700, files including sidecars
0600. Trust the local user, kernel and local filesystem's locks and sync;
not designed to authenticate a malicious owner or detect whole-store rollback.
Never silently create an empty replacement on reopen.

One exclusive OS lock on a separate `writer.lock` held for the session,
not a PID file or timeout lease. Losing it stops dispatch. No competing
writer or takeover by deleting the lock. SQLite `user_version=1`, rollback
journal `DELETE`, `synchronous=EXTRA`, no extensions or attached databases.
Verify settings, schema and integrity on open. Sync the parent when creating
the store. A single `BEGIN IMMEDIATE` transaction appends with expected
prior sequence and digest and updates the head; compare-and-swap failure
leaves no visible transition. Force the pending row and one-use consumption
together **before** calling out. An ambiguous commit outcome fences the
writer; reopen and inspect rather than resending. Never wait for a tool,
user or provider inside a transaction. A hot journal needs exclusive local
recovery before inspecting; a read-only snapshot that cannot be verified
is a gap.

### Closed record grammar

One database per session. `head(singleton,session,seq,digest)` has one row
with `singleton=1`; `events(seq,prev,kind,body,digest)` is append-only,
with `seq` the primary key. Both are STRICT tables. Sequences are contiguous
positive signed 64-bit integers, starting at 1. Genesis has sequence 0 and
32 zero digest bytes. Session is a 16-byte BLOB, kind an integer from the
table below. `prev` and `digest` are 32-byte BLOBs. Hash `read-journal-v1`
(ASCII), session, sequence (u64 big endian), previous digest, kind (u8),
body byte length (u32 big endian), then the exact body bytes with SHA-256.
Initialize the head and Open atomically; no usable empty session.
Recompute the chain and compare the head, not just the last checksum. It
is a corruption check, not a signature.

`body` is a BLOB of at most 16384 bytes, one UTF-8 JSON array with the
listed positions, no trailing value. No maps, floats, unknown tags or extra
positions. `pin` means 64 lowercase hex SHA-256 digits over retained exact
bytes; each composite pin includes its ASCII domain and length-framed fields
in the order below. Use u64 big-endian lengths, unsigned integer fields as
8 big-endian bytes, text as UTF-8, and binary IDs as raw bytes. An absent
optional field is distinct from empty bytes (prefix 0 or 1 respectively).
Do not collapse an unresolved field to a digest of empty bytes. These are
private correlation keys, never the inspection-local indexes of `called`.

| Kind | Body in order | Meaning |
|---|---|---|
| 1 Open | `[binding]` | First row only. `binding` pins KB identity, subject repository, object format and commit, run, step, invocation, package, policy, profile closure, adapter build and contract descriptor. |
| 2 Request | `[attempt,identity,frame,args]` | Fresh 32-hex host attempt; `identity` pins binding, session, task, generation, turn, context generation, call, optional parent, attempt, actor, operation, scope, limits and exact arguments. `frame` and `args` are pins. Malformed input has null identity and args; only refusal may follow it. |
| 3 Denied | `[attempt,reason,decision]` | Known refusal **before** dispatch, with the decision pin or null if unavailable. May fence a pending permit only while the live writer knows it did not call out. |
| 4 Pending | `[attempt,decision,permit]` | Pins of the full authority reading and consumed one-use permit. Only the committing writer may dispatch once after its final recheck. |
| 5 Started | `[attempt,identity,start]` | Matching adapter entry witness pin, not inferred from a grant, intent or elapsed time. |
| 6 Outcome | `[attempt,identity,source,reply]` | After Started. `source` pins the verified raw observation or typed error; `reply` pins the exact adapter response, including an error response. |
| 7 Cancel | `[attempt]` | Fence publication immediately; retain later starts and outcomes. Never evidence that execution did not occur. |
| 8 Conflict | `[attempt,reason,observed]` | Pin of the conflicting observation, or null for loss. Freeze, keep earlier rows. |
| 9 Included | `[attempt,context,packet,body]` | Context, ordered packet and final decoded-and-compared request body pins. Local inclusion only, never submission or acknowledgement. |
| 10 Seal | `[inventory]` | Final row only; pin of all mediated adapters and reconciled attempts, in registration and sequence order. Never manufactured on restart. |

Serialize cancellation, final recheck and publication through the same
writer. For a two-call turn, append the Included rows for the entire ordered
packet atomically, never one by one. A cancel or conflict at the fence
stops the whole packet. An identical repeated observation is a no-op; a
second different one is a conflict. After a gap or unknown commit, never
synthesize Denied. An unsealed but valid prefix can still witness a start.
No inspection can consume a permit or make the next request.

Reason codes are `unbound`, `malformed`, `unsupported`, `moved`, `guard`,
`capability`, `cancelled`, `limit`, `mismatch`, `lost`. Preserve the deciding
site, authority inputs and rule references behind the decision pin, not a
model-authored explanation. Distinguish those codes from storage faults
(`busy`, `version`, `unsafe-root`, `full`, `io`, `corrupt`, `missing`) and
from the adapter's `repo.read/1` errors. Never write a refusal into a broken
store to paper over lost evidence. No saved bearer credentials, raw chat,
provider body or file contents by default. Keep the fixed identity fields
needed to resolve each pin in private bounded artifacts under the same root;
commit each referenced artifact durably before its row. Missing artifacts
leave unresolved evidence, not verified bytes. If retention disallows the
original payload, a digest cannot reconstruct it. Cap at 4096 events and
64 MiB retained artifacts per fixture session; on exhaustion stop, keep
unresolved identities and report the gap. No automatic eviction or migration.

Before wiring, prove the transition and silent fold under the [effect
rules](2026-12-16-candidate-effects.md#decide-commit-dispatch-reconcile),
including duplicate, cancel and denial-after-intent cases. Recheck live
bindings outside the journal; historical equality never renews authority.
Exercise wrong versions, torn/corrupt rows and sidecars, missing artifacts,
unsafe roots, failed sync, lock contention, disk full and process death on
both sides of each durable commit against a separate effect counter. The
finite model below covers only a subset of these obligations.

## One read across a crash (#452)

[NativeRead](../../spec/NativeRead.tla) isolates one dispatch from the
existing invocation protocol. An intent must be durable before calling the
adapter. Consider a crash immediately before the call, and a crash after it
but before the start is recorded. Both leave **the same pending intent**.
Neither permits automatic retry or a negative claim. The independent start
counter is a test observer, not recoverable state. An interrupted or torn
append recovers at the last intact prefix with a gap, not by skipping to a
later record. Reopening only inspects the prefix. An operator can later
start a new attempt under fresh authority, outside this model.

At the call and before publication, recheck current bindings. Record a late
outcome even after cancellation; do not publish it. An error is not a
successful read. A reply for another attempt leaves a conflict; a matching
reply must be recorded before any bytes can enter the next request.

Run `scripts/bounded run --only Native` (until #1390 a script made these
runs from the two base configurations; each is a file now). The
[configuration](../../spec/NativeRead.cfg) explores one attempt, one loss of
live bindings, cancellation, one reply and one restart. Six single-fault
controls must violate the named invariants: missing recheck, wrong reply,
late publication, premature publication, lost gap and replay. Four reachability
probes require a successful release, a result received after cancellation,
and both crash histories above. TLC is checking a finite design: `live`
abstracts the guards and binding, `journal` the intact prefix. No claim
about filesystem durability, multiple writers, provider delivery or progress.
Test those assumptions separately rather than treating this as an adapter run.

## A two-read packet across the publication fence (#452)

The same command checks [NativePacket](../../spec/NativePacket.tla) with
[its own bounds](../../spec/NativePacket.cfg). Start the second read only
after the first returned text. Either may finish with an error. Even if
both have identical text, their ordered attempts, identities and sources
must survive the final local packet transaction. A single repeated receipt
can name **either** attempt, including the first while the second is in
flight. Compare the journal with independent first observations. Exact
duplicates add nothing; a changed source, reply or identity fences the
packet without replacing the first observation. Cancellation of either
member also stops the packet, not retention of an in-flight result.
Recovery may observe a committed pair but cannot create one.

Eleven controls break those properties separately: accept a foreign
identity, ignore a changed source, append a duplicate, overwrite a receipt,
lose a late result, publish one row, swap rows, count an error as text,
check only the last cancellation, ignore conflict or publish on recovery.
Require reachable recovery of a pair, a late second outcome after cancelling
the first member, a duplicate followed by success and a conflict after both
outcomes. This is a safety model of two sequential starts and one restart,
not a liveness argument. `Enter` assumes admission; the single-read model
examines that boundary. `Publish` assumes one atomic transaction. Test
SQLite and the ordered body separately before trusting those assumptions.
The text-only success path says nothing about delivering error notices.

## Qualification and fallback

For #454 put a standalone loopback endpoint **after the real client codec**.
Reject surprise requests, tools, redirects, private sentinels and secrets in
bodies. Use synthetic credentials. Feed independent response bytes, splitting
UTF-8, escapes and simultaneous calls at every boundary. Inject repeated IDs,
duplicate keys, incomplete arguments, reordered deltas, refusal, truncation,
malformed final events, lost acknowledgement and cancellation. Compare the
broker's observed actions and their count with the script. Dispatch nothing
from an incomplete or ambiguous response. No hidden SDK retries.

Add generated range, pagination and encoding cases, including CRLF, invalid
text, empty files, huge lines and changed sources. Vary chunking, directory
and display width without changing semantic outcomes. Keep minimized failing
seeds. Compare PTY cells separately; a correct screen is not the wire oracle.
Track cold/warm tool time and request overhead as in the
[terminal design](2026-12-16-native-agent.md#the-first-screen).

Run the offline matrix on each relevant adapter, model dialect or tokenizer
change and on the release artifact. Require all clean controls and rejection
of every plant at the intended boundary; missing captures and skipped suites
are gaps. Keep sanitized versions, seed, scope, counts and first divergence.
A real-provider smoke test is opt-in on public data; report it separately.
Stop an affected adapter on mismatch, preserve uncertain effects and offer
inspection or Core. No automatic fallback submission. Shared formats and
existing hooks do not change.

## Alternatives and open choices

A transcript replay alone shares the bug it is supposed to find. A second
live model adds variability without a byte oracle. A full duplicate provider
stack is unnecessary: restrict the reference decoder to supported forms and
reject others. Before wiring, #146 must pin the first consumed tool contract,
#452 the private event codec and [recovery protocol](2026-12-16-candidate-effects.md),
and #454 one provider, transport limits and exact response grammar.

## Decision log

- 2026-12-16: Proposed the first review as a test of what the harness says
  to its model, with independent controls at both edges and no live dependency.
- 2026-12-16: Accepted for staged implementation. Calibrate the independent controls first (#451); no production dispatch until the applicable proofs and protocol checks pass.
- 2026-12-17: Accepted a private, single-writer read journal v1 and offline scripted entry point for #452. No command, writer or automatic resume enabled by this design.
- 2026-12-18: Amended by the harness direction RFC: the sites generalise to a catalogue under one turn kernel (#464, #483); journal storage and request binding follow a real provider (#470, #454). The kernels and models accepted here stay.
- 2026-12-22: Decided not to build the hash-chained SQLite grammar for the session journal ([#470](https://github.com/writfold-dev/writfold/issues/470)). The journal in use is one JSON line per event, with each call's intent synced before dispatch. It handles a torn last line, a damaged line, a lost file and a failed write, all tested and modelled in `spec/HarnessJournal.tla`; a replay draws the same screen and gives the model its conversation back. A chain would show that the file was edited, but only the operator can write it, and what a rule relies on is Core's session ledger, not the journal. Decide again if a journal is ever evidence for someone other than the operator who ran the session.
- 2026-12-22: The rule for a call that has an intent and no return stays `writfold_harness::replay::uncertain`: shown as uncertain, never run again. `effect::recover` belongs to the mediated read of [#452](https://github.com/writfold-dev/writfold/issues/452) and replaces it if that is built.
