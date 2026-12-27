---
rfc: "2026-12-18-subagents-and-tools"
title: "Subagents and tools: structured spawn, a deterministic join, the agent picker, and the tools honed"
status: accepted
implementation: in-progress
authors: [Fable]
created: 2026-12-18
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/478"
milestone: "v0.6.0-dev.92.3"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Subagents and tools

The owner asked for two things on 18 December 2026: subagents that can be
scrolled through, picked and clicked as in Claude Code, and subagent support
that is the best there is, with the tools reviewed and honed. The order of
priorities is fixed: correctness and determinism first, then performance
where one native process lets the harness do better. Code Mode stays parked
(#459).

This RFC reviews what exists against that, decides the shape of subagents,
lists what is proved before any of it is wired, and records what was fixed
in the tools and what is still owed. It builds on the
[direction](2026-12-18-harness-direction.md),
[machinery](2026-12-18-harness-machinery.md) and
[effect kernels](2026-12-18-harness-effect-kernels.md) RFCs and changes
none of their guarantees.

## Verdict

**Subagents: the foundation is right and the scaffold is one child deep.**
A child is another turn in the same engine, its calls pass the same sites,
and the grant meet is proved. But on `main` today:

| Finding | Where | Consequence |
|---|---|---|
| A turn holds one call, and a spawn call runs until the child ends | `native::turn::Phase`, `engine/agents.rs::spawn` | No two children can run at once |
| Grants are proved and not wired; every agent uses the session's | `tools::Run.held`, `SESSION_GRANTS` | A "read-only" child can write |
| One read witness for the whole session | `seen::Seen` | A sibling's read licenses another agent's edit of bytes its model never saw |
| A child's stop is judged by the run's stop rules | `engine/turns.rs::gate`, `Site::Stop` | A reviewer is refused twice for the run's owed gate and returns an error |
| `saw:` requirements read the session's ledger | `core_policy` | A skill the parent loaded meets the rule for a child that never saw it |
| Mail is routed to the first agent whose name matches | `engine/agents.rs::post` | Two children of one name: misdelivery |
| A finished child's box stays open; `mail-deliver` is never asked | `bus.rs`, `engine/turns.rs::request` | Mail waits for ever, unreported; the model in `spec/HarnessMail.tla` bounces it |
| The report is every word the child said in its turn | `Agent.last_text` | Narration, not the final message |
| An interrupt ends the turn, not the process | no `Cancel` command | A stopped child's `cargo test` keeps running and writing |
| An interrupted parent left its children running | `engine::advance` | Orphans. **Fixed in #522** |
| No budget, no depth limit, no limit on live children | | A child can spawn without bound |

None of these is a flaw in the proved kernels. They are the distance
between a scaffold with one scripted reviewer and a fleet.

**Tools: small, exact, and honest about gaps; five defects fixed, six gaps
filed.** See [Tools](#tools).

## Proof obligations

Formalization comes first (owner rule). Nothing below is wired before its
row is proved or checked. Each row names its issue.

### 1. Kernels in `crates/writfold-core`

| Kernel | Inputs → output | Issue |
|---|---|---|
| `native::batch::step` (proved, #523: `Calculus.Batch`, `Conform.Batch`), over `native::turn::step` | `(Batch, Input, limit) → (Batch, Output)`: a bounded batch of positions, each moved by `turn::step` itself, released in position order; wired into the engine (`engine/calls.rs`): one model response's calls are one step | #523 |
| `native::admit` with grants | site decisions, the agent's `Grants`, the call's `Effect` → `Decision` | #478 |
| `native::grants::effect_of` | `(kind, kb verb class) → Effect`, total | #478 |
| `native::budget::{child, spend, refund}` | `(parent left, asked) → child budget`; one request debits one unit; wired into the engine: a spawn asks `child`, each request `spend`s, a child's end `refund`s | #525 |
| `native::fleet::{admit, adopt}` | `(parent, asked, live writers) → Start / Refused`; `(child commit, base, tree now) → Adopt / Refused` | #526 (proved in `Calculus.Fleet`: `one_writer`, `own_tree_is_fresh`, `adopt_needs_base`, `adopt_once`, `write_needs_tree`; engine: admission and the shared writer; the work tree and adoption's Git plumbing are the next step) |
| `native::mail::route` | `(address, live agents) → one agent / Refused` | #528 |
| `native::receipt::report` | `(how the child ended, lines, limit) → Cover` | #527 (proved in `Calculus.Cover`: `report_complete_iff_settled`, `report_cut_is_partial`; engine: the report is the text after the last released result, the manifest and the first line are host-written; the transcript read and the delivery checks follow) |
| `native::splice::{create, apply_all}` | `(path state, after) → bytes / Refused`; a list of replacements → bytes / Refused | #535 |
| `native::receipt::search` | `(files searched, skipped, matches cut) → Cover` | #533 |

### 2. Theorems (Lean)

| Law | Statement | Issue |
|---|---|---|
| per-call `Calculus.Turn` | Every existing turn law holds for each call of a step | #523 |
| `request_needs_all_answered` | The next `Request` is output only when no call of the step is being judged, running or settling | #523 |
| `release_in_call_order` | Two input traces that are equal per call release the same list: the order is the order the model wrote the calls, never the order they finished | #523 |
| `batch_bounded` | A step with more calls than the limit is refused whole, never truncated | #523 |
| `call_within_grants` | A call whose effect its agent does not hold is denied whatever the sites say; with `dispatch_needs_pass`, every dispatched effect was held | #478 (proved: `call_within_grants`, `pass_needs_grant`; engine: `engine/calls.rs`) |
| `one_plan_writer` | A child holds the plan effect only if its spawn asked for it and no other live agent holds it | #478 (proved: `one_plan_writer`, `plan_needs_ask_and_parent`, `lend_then_give_back`; engine: spawn lends, the child's end gives back) |
| `witness_is_per_context` | A `saw:` requirement judged for an agent is met only by that agent's own recorded lines since its last cut | #478 |
| `run_obligations_at_root` | Stop rules judge the root's stop; every turn tree ends through it | #478 |
| `budget_narrow`, `reserve_conserved`, `refund_once`, `spent_never_requests`, `depth_bounded`, `fanout_bounded` | A child's budget is at most what was asked and what its parent has left; reservations never exceed the parent's; a refund happens once; no request without fuel | #525 |
| `one_writer`, `own_tree_is_fresh`, `adopt_needs_base`, `adopt_once` | At most one live agent writes a tree; a child's commit is adopted only onto an unmoved base, once, with no automatic resolution | #526 |
| `route_exact`, `bounce_on_end` | An address names at most one live agent; mail to an ended agent is refused to its sender | #528 |
| `report_complete_iff_settled`, `report_cut_is_partial` | A report is `complete` only from a settled child; a cut report names exactly what was left | #527 |
| `profile_only_asks` | A profile cannot grant: the child's grants are `child(parent, asks(profile))` | #531 |
| `create_needs_absent`, `all_or_nothing`, `each_unique_exact`, `order_is_written` | A create never overwrites; several replacements apply together or not at all | #535 |
| `search_complete_iff`, `search_never_saw` | A search is `complete` only when nothing was skipped or cut; it never meets a read requirement | #533 |

Mutants that must break them are listed in each issue.

### 3. Protocol models (TLA+, with mutants and probes)

| Model | What it checks | Issue |
|---|---|---|
| `spec/HarnessFleet.tla` (done, #524) | A root, three children started by one step, a grandchild, an operator who interrupts the root or stops one child, a crash and resume. `NoOrphan`, `OneResult`, `JoinOrder`, `OneWriter`, `GrantsNarrow` at depth two, `BudgetConserved`, `StopIsLocal`; after a crash no child is live and every open spawn is uncertain; every spawn call ends if every tool call returns | #524 |
| `spec/HarnessMail.tla` (extended) | Two children of one name (`RightBox`, mutant `ByName`); the operator as a sender (mutant `OperatorMidCall`) | #528 |
| `spec/HarnessSite.tla` (extended) | A `Cancel` command and a worker that may ignore it (`QuietAfterCancel`, mutant `NoCancel`) | #529 |
| `spec/HarnessBatch.tla` (new, beside `HarnessSite`) | Two calls in one step, judged at once, run apart, answered in any order and released in call order; answers bound to their consult (mutant `BindBySite`), released at their position (mutant `ReleaseAsFinished`) | #523 |
| `spec/HarnessEdit.tla` (extended) | Two agents and the per-agent witness; the create step | #526, #535 |

### 4. What stays tested and not proved

The engine's bookkeeping around the batch; creating and removing a child's
worktree and the Git plumbing of adoption; the manifest's counts; the
provider pool; walking and matching in `search`; and the whole picker. The
picker decides no effect: its obligations are a property test, a bounded
check and PTY tests ([The picker](#the-picker)), and it is declared out of
the calculus with that reason.

### 5. Laws, words and sites

The new kernels implement new calculus operations under law S (every
harness site is closed): `Calculus.Budget`, `Calculus.Fleet`, and additions
to `Calculus.Turn`, `Calculus.Grants`, `Calculus.Splice` and
`Calculus.Receipt`. Each is linked in `laws/laws.toml` in the commit that
adds it. No site is added: the seventeen are enough, and `subagent-start`,
`subagent-return`, `mail-send` and `mail-deliver` are the four used here.
Words printed for the first time (`stopped by the operator`, `budget
spent`, `agent=`, `requests=`, `adopted`) get claims-register rows with the
change that prints them from real state. Format changes: two optional keys
on `writfold-agent-profile/1` (`fuel`, `tree`), in #531.

## Structured spawn

**A child lives inside its parent's spawn call.** The call opens when
`subagent-start` passes and closes when the child's turn ends. The parent's
turn cannot move on, and cannot end, while the call is open. Three things
follow without further rules:

- no child outlives the turn that asked for it;
- every obligation of the run is still judged at one place, the root's stop;
- stopping a parent stops its subtree (#522).

**Several children at once are several calls in one model step.** The turn
kernel is generalised from one call to a bounded batch (#523): each call is
judged, dispatched, recorded and released by the laws one call already
obeys, and the next model request is sent when every call of the step is
answered. A step of three `spawn` calls is three children running together;
a step of five `read` calls is five reads. This is the same shape Claude
Code uses, and it needs no new tool.

**The join is deterministic.** Results are released in the order the model
wrote the calls, not the order the children finished
(`release_in_call_order`). The parent's next request is the same bytes
whichever child was faster. Children's events still arrive in real order;
that order is in the journal, so a replay is exact, and it is invisible to
the parent. Two channels can carry order between agents, and both are
declared and recorded: mail, and files in a shared tree. A fleet that uses
neither is order-independent by theorem.

**No detached children, for now.** A spawn that returns a handle at once
and reports later was considered ([Alternatives](#alternatives)). It makes
"may this turn end?" depend on work in flight and gives the parent a result
whose arrival time it can observe. It can be added later as a judged
`wait`; nothing here closes that door.

## Inheritance: what a child cannot escape

| What | Rule | Carrier |
|---|---|---|
| Grants | The meet of what was asked and what the parent holds, at any depth; checked at every call, not only at spawn | `grants_narrow`, `narrow_trans` (proved); `call_within_grants` (proved, #478) |
| Policy | The same pinned policy at the same sites; the event names the agent | test: a rule that refuses the parent refuses the child (#478) |
| Witnesses | **Not inherited.** A `saw:` requirement is about what one model's context holds. The child's packet and profile skills are injected at `subagent-start` and recorded as its own | `witness_is_per_context` (#478) |
| Obligations | **Shared.** Gates, plan steps and checkpoints are the run's and stay owed whoever works | Core's existing kernels |
| The plan | One writer. `kb` is three effects: reading verbs, `gate run`, and `plan`/`checkpoint` | `one_plan_writer`, `kb_is_three_effects` (proved, #478) |
| The stop | A child's end is judged at `subagent-return`, not by the run's stop rules | `run_obligations_at_root` (#478) |
| Budget | At most what was asked and what the parent has left | #525 |
| The tree | Write is lent, never copied | #526 |

Witnesses not inheriting while obligations do is the rule that matters
most. It is why a rule that says "read the guidelines before editing" still
means something when the edit is made by a child.

## Budgets

Fuel is model requests. A spawn reserves fuel from its parent; unspent fuel
returns once, when the child ends (#525, which folds #159's algebra). Depth
and the number of live children are bounded the same way. A spent budget
ends the child's turn with `budget spent after N requests` and
`coverage=unknown`; it never ends `Settled`. The goal loop (#460) draws on
the same account, so there is one bound.

Tokens and wall time are reported per agent and not enforced by proof:
token counts are the provider's (#454) and are shown only when it reported
them. Time enters as `Tick`, so a deadline is the same on replay.

## Isolation

`spec/HarnessEdit.tla` showed the simplified edit is safe only with one
writer in a work tree. So:

- **Write is lent.** While a parent waits in its spawn call it cannot
  write, so it may lend its write grant to one child. A second child asking
  to write the same tree is refused with a `next:` line (`one_writer`).
- **A child's own tree.** `spawn … {"tree": "own"}` gives the child a Git
  worktree at a named base, under the private Git directory. Its `run` is
  contained to it. Several such children can edit at once.
- **Adoption is a judged call.** The child's work returns as a commit, its
  base and its paths. `adopt AGENT` applies it to the parent's tree only if
  the base has not moved under the paths it touches; otherwise it refuses
  and changes nothing. The harness never resolves a conflict.
- **The read witness is per agent** (#526): what one model read does not
  license another's edit. The write generation stays per file.

Claude Code offers a worktree per agent; what is added here is that the
single-writer rule is a theorem, and that taking a child's work is a
recorded call that refuses a moved base.

## Return

The report is the child's final message, byte for byte (#527). No model
summarises it. Below it the host writes what the child did, from the
journal, never from the model:

```text
# agent=reviewer calls=14 reads=9 edits=0 runs=2 refused=1 uncertain=0 requests=7/20 tokens=12.4k
# coverage=complete source=agent:3 record=ledger:7f3a9c#12
```

`coverage=complete` only for a settled child. A long report is cut at a
line with an exact `left=`, and the child's whole transcript is a retained
result the parent can `read` with a receipt, so a claim can be checked
without a second spawn. Where the profile names a delivery mode, its checks
run over the report's bytes at `subagent-return` (#475).

## Mail

Mail keeps the design of `spec/HarnessMail.tla`: addressed, bounded,
delivered only when the recipient's next request is assembled, at most
once, never dropped. Four corrections (#528): addresses are host-assigned
paths (`main/reviewer`, `main/reviewer#2`), never display names; mail to an
ended agent bounces; `mail-deliver` is asked; and the operator can mail a
child. Operator mail is judged at `mail-send`, recorded as the operator's,
and delivered at the child's next request marked as from the operator.

With structured spawn a parent cannot mail a running child (it is waiting).
Mail is for siblings and for the operator. That is deliberate: a parent
that wants to steer a child mid-flight should have given it a narrower
task.

## Cancellation

Stopping is `Event::Interrupt` for one agent: the proved `interrupt_ends`,
cascaded to its descendants (#522). What is added (#529): a
`Command::Cancel` for every call that was running, so the edge kills the
sandbox and with it every descendant process; the parent's spawn call gets
`stopped by the operator` with the child's text so far; siblings are
untouched (`StopIsLocal`). A stopped call is uncertain and is never
retried. As built (#529): `Command::Cancel { call }` goes to `Tool::cancel`,
which `run` answers by setting the call's stop flag; its supervisor kills
the sandbox and takes the tree inventory afterwards, and what the command
changed is reported as unknown. The parent's spawn result reads `stopped by
the operator`, one `Tool(subject) was interrupted. Effects unknown. No result
was recorded.` row for each call that was running, then what the child had
said. The scene counts the uncertain calls itself (#560). Only the operator stops a child: a parent is waiting, and needs no
tool for it.

### Amendment of 23 December 2026: a spawn that was stopped

From field experience running agent flows
([#1064](https://github.com/writfold-dev/writfold/issues/1064)). A turn
was stopped while two children worked. They were stopped with it, as
decided above. The parent was told for each spawn only what every
interrupted call is told, mailed both children, learned that each had
ended, and started both again. What each had done was in the journal the
whole time.

The rule stays: no child outlives the turn that asked for it. What changes
is what the parent is told, and no tool is added.

- The result of a spawn stopped by an interrupt names its child, its
  number, that it was stopped with the turn, how many calls it had made,
  and `read agent:N` for what it did. When the child had a tree of its own
  with changes, it names `adopt` too.
- A child that had reported before the turn was stopped: its report is the
  spawn's result. A recorded report is never replaced by the words of an
  interrupt.
- The parent's next turn starts with one note listing the children the
  stopped turn left: name, number, how each ended, and `read agent:N`. A
  resumed session gives the same note.
- Mail to an ended child bounces with that pointer.
- The `read` tool's description says what `agent:N` reads.

Not built, with the reason: a tool that lists children and one that waits
on a child would repeat the note and `read agent:N`; a child that goes on
after its parent's turn was stopped would undo "a stop stops", and work
that outlives a turn is the subject of background tasks (#951).

Nothing here is a decision: who ends with whom is unchanged, what may be
adopted is `native::fleet`'s (`taking_needs_all`), and the order of
release is `native::batch`'s. `spec/HarnessFleet.tla` keeps `NoOrphan` and
`OneResult` as they are; the words of a result are not in the model.

## Journal and resume

Every agent's events go through the one journal (#470), so agent
identities, call identities and the interleaving are all reproduced by
replay. On resume no child is started again: each open spawn call is
uncertain, the root is told so, and the children's transcripts are still
readable. `spec/HarnessFleet.tla` carries the crash (#524).

## Profiles

Core already describes workers: `.writfold/agents/<id>.toml`
(`writfold-agent-profile/1`) and `agent prepare`, built when Writfold
started no model. `spawn reviewer` is `agent prepare reviewer` in process
(#531). A profile says what the child asks for; `profile_only_asks` says it
cannot grant. Two optional keys are added, `fuel` and `tree`.

## The picker

Owner decisions, 18 December 2026: the agent rows sit **under** the boxed
status line, as Claude Code lists agents below its input; each row shows
what the agent is doing and its tokens; mail in flight is shown.

```text
❯ █
──────────────────────────────────────────────────────────────────────────
╭─ fable-5.2 · fix/timeout-default · ctx 18% · 3 agents     session 7f3a9c
╰─ » Spawn(3 agents) · ↓ agents · esc interrupt · ctrl+o output
  ● main        Spawn(3 agents) · 41.2k tokens
❯   ○ reviewer    Read(src/config.rs) · 3/20 · 12.4k tokens
    ○ tester      Run(cargo test -p harbor timeout) · 2/20 · 8.1k tokens · ✉ 1 from reviewer
    ✓ docs        done · 5/20 · 6.3k tokens
```

**A row** is: a glyph (`●` root, `○` working child, `✓` done, `✗`
stopped), the name, what it is doing now (the head of its running call, or
`writing`, `waiting for the operator`, `done`, `stopped`), requests used of
its budget, tokens, and a mail flag. Tokens are shown only when the
provider reported them and are never estimated; under a scripted model the
field is absent. Children are indented under their parent in spawn order.
Past the fold the count line stays and the list scrolls with the focus.

**Mail is shown where it waits.** Mail is delivered only at the
recipient's next model request, so there is a real interval in which it is
queued and the recipient has not seen it. The recipient's row says so
(`✉ 1 from reviewer`), and the flag clears when the request that carries
it is sent; the delivery itself is a host block in the recipient's
transcript. That interval is exactly what is otherwise invisible ("why has
it not reacted?"), so the flag earns its cells. An arrow between rows was
considered and dropped: rows fold and scroll, and an arrow to a row that is
not on screen says nothing.

**Keys.**

| Where | Key | Does |
|---|---|---|
| Prompt, empty | `↓` | Focus moves into the list |
| List | `↑` `↓` `j` `k` | Move the focus |
| List | `Enter` | Open the focused agent's transcript as a full view |
| List | `x` | Stop the focused child (the root: the same as Esc at the prompt) |
| List | `m` | A one-line mail prompt to the focused child |
| List | `Esc` | Back to the prompt |
| Opened view | `↑` `↓` `PgUp` `PgDn` `g` `G` | Scroll; it follows the end while at the end |
| Opened view | typing, `Enter` | Mail to this agent |
| Opened view | `Ctrl+X` | Stop this agent |
| Opened view | `Tab` | The next agent |
| Opened view | `Esc` | Back to the main session |

The opened view is the pager's surface (the alternate screen), filtered to
one agent and following it. Its head line repeats the row and adds the
grants given and dropped.

**Click.** A press on an agent row focuses it; a press on the focused row
opens it. Mouse reporting takes the wheel and plain selection from the
terminal, and the inline design gives those to the terminal on purpose. So
reporting is on only while agent rows are shown, the wheel then opens the
pager, Shift-drag still selects, and a setting turns it off (#480). This
trade is the one open question on the picker.

**Why it is deterministic.** The picker is a pure reducer in the view
crate, `(Picker, Key, Roster) → (Picker, Option<Action>)`, and `Action` is
`Stop(agent)` or `Mail(agent, text)`. Moving, opening and closing return no
action, by type, and the engine has no event for them. So:

- *Noninterference.* For any tape of engine events and any picker keys
  that return no action, the engine's commands are identical with and
  without the keys. Opening a child changes what the operator sees and
  nothing any agent sees. Property test, then a bounded check (#471).
- *Focus is an identity.* The focus is an `AgentId`, never a row index.
  Rows that appear, fold or finish between a key and its handling never
  move the target of `x` or `m`.
- *A pure view.* The frame is a function of the view events and the key
  log; replaying both gives the same frames.

The two actions become engine events: `Interrupt { agent }`, which exists,
and `OperatorMail { to, text }` (#528). Both are lossless and journaled.
Implementation is #530 and starts after the renderer restyle lands.

## Performance

Determinism costs nothing here: it comes from the single writer, which is
also why the engine is fast. What native integration gives:

- **A child is a map entry.** No process and no thread per child. Spawn is
  one site consultation and one request.
- **One policy, one KB, one cache.** Children share the pinned policy, the
  open KB and the loaded skills by reference.
- **A shared prefix.** The start packet and skills are the same bytes for
  every child of a profile, so a provider's prompt cache can serve all of
  them. Each is still recorded per child.
- **Bounded provider concurrency**, started in spawn order.

| Measure (release build, 64 children streaming) | Budget |
|---|---|
| `subagent-start` judged to the child's first `Request`, engine only | p99 ≤ 200 µs |
| The same with Core's policy judged | p95 ≤ 20 ms |
| `Engine::step` with 64 live agents | p99 ≤ 200 µs |
| Memory per idle child, transcript apart | ≤ 64 KiB |
| Stop key to every descendant process gone | p95 ≤ 100 ms |
| Key to painted cell with 16 children streaming | the machinery RFC's budget, unchanged |

Three costs found in review and filed (#532, #536): `returned` and `tick`
scan every agent; `read` starts two Git processes for each call; `run`
walks the whole tree twice per command, `target/` included. These are
targets until the load test measures them.

Measured (#532, release build, `writfold-agent --load-test 1 --children 64`,
a root with 8 children of 7 each, every one streaming, no Core policy and no
model in the loop, so these are the engine's own cost and a floor):

| What | Budget | Measured |
|---|---|---|
| `subagent-start` to the child's first model request, engine only | p99 ≤ 200 µs | p50 0-1 µs, p99 4-7 µs |
| `Engine::step` with 64 children streaming | p99 ≤ 200 µs | p50 20-30 ns, p99 90-100 ns |
| Memory per idle child, transcript apart | ≤ 64 KiB | about 10 KiB (resident growth over the spawns) |
| `read`: Git work for 200 reads of a clean file | not budgeted | 604 ms (two processes a read) before, 5.9 ms (a cached answer, checked by stat on every read) after |

`returned` now finds a call's agent through the owner map instead of
scanning the agents (a test checks the index against the scan). `tick` still
scans, which at 64 agents is invisible in the 100 ns step, so no ordered
deadline index was added; it is worth one when the scan shows. A read's Git
answer is kept per file with the evidence it was given on: the stats of
`HEAD`, its branch ref, `packed-refs`, the index and the file itself. Every
read checks them and drops the answer when any differs, so an outside edit,
commit or checkout is seen by the next read (tests for each). Not yet done here: the `run` tree walk, the
64-child budget gates in CI, and the stop-key and 16-child key budgets,
which the terminal load test already covers for 16.

## Against other harnesses

Stated from their public behaviour as known in December 2026; each moves
fast and may have changed.

| | Claude Code | Codex, OpenCode, Amp | Writfold |
|---|---|---|---|
| A child's context | Fresh, with its task | Fresh, with its task | Fresh, with its task, packet and profile skills recorded as its own |
| Several at once | Several calls in one step; background agents | Varies | Several calls in one step; results in call order by theorem |
| What a child may do | A tool list per agent type | A tool list or a mode | The meet with its parent, proved, checked at every call |
| Policy on a child | Hooks see what the harness reports | Varies | The same sites, by construction |
| Parallel edits | A worktree per agent on request | Varies | One writer per tree by theorem; own worktree; adoption judged, a moved base refused |
| What returns | The final message | The final message or a summary | The final message, a host-written manifest, a readable transcript |
| Stopping a child | Yes | Varies | Yes; the process is ended and the call marked uncertain, never retried |
| After a crash | Varies | Varies | Replayed from the journal; no child runs again |
| Watching a child | A list below the input; open a transcript | Session switching | The same, as a view that provably changes nothing |

Taken: the fresh context, parallel calls in one step, the final message as
the result, a worktree for an editing child, the list under the input.
Further: every row of the third column that names a theorem or a record.

## Tools

Reviewed: `read`, `edit`, `run`, `kb`, `skill`. `search` does not exist.

**Fixed in #522** (tested; no kernel changed):

| Tool | Defect | Now |
|---|---|---|
| `read` | A range that is not one (`9-5`, `L0`, words) was read as the whole file | Refused with a `next:` line naming the file's lines |
| `read` | A range past the end returned nothing and cited a line the file does not have | Refused the same way |
| `read` | A file Git ignores was pinned `@HEAD`, a commit that does not hold it | Only a clean tracked file is pinned; the path is literal |
| `edit` | `.git/config` and `.writfold/` could be edited. A changed Git configuration can make the next `read`'s Git call run a command outside the sandbox | Reserved places are refused before writing, by the proved `native::run::attribute` |
| `edit` | The temporary file followed a link of the same name | Created exclusively |
| `kb` | `find "timeout default"` was split at the blank | Quoted text is one word; an open quote is refused |

**Fixed in #534** (tested; no kernel changed: the bound only chooses the
range, and `native::receipt::cover` still says what it covers):

| Tool | Gap | Now |
|---|---|---|
| `read` | A whole-file read had no bound | With no range: at most 2,000 lines or 256 KiB, cut at a line, as `partial left=N` with `next: read PATH L2001-L4000`. A range may ask for up to 10,000 lines or 1 MiB and is refused past that with the part that fits. A line over the limit is refused with its length, never cut |
| `read` | A directory was an IO error | Refused with `next: search --paths DIR/*` |
| `run` | Output past 64 KiB a stream was gone | The first 64 KiB is shown; up to 8 MiB a stream is kept in the session's private directory (`<git-dir>/writfold/results/<session>/`, never the KB) as `result:<call>`; `read result:<call> La-Lb` returns it with `source=result:<call>#La-Lb` |

**Fixed in #535** (proved first: `Calculus.Splice.applyAll`, `create`; Aeneas
kernels `native::splice::batch::{apply_all, create}`):

| Tool | Gap | Now |
|---|---|---|
| `edit` | A file could not be created | `{"create": "…"}` makes a file where nothing is: never over one (`create_needs_absent`), its bytes exactly the text (`create_exact`), parents made, a reserved place refused, no read owed. It is written to a temporary file and linked into place, so it appears whole or not at all (`spec/HarnessEdit.tla`, `CreateNeverTorn`, `CreateNeverOverwrites`) |
| `edit` | Several replacements were several calls | `{"edits": [{"before": …, "after": …}, …]}` is one edit: applied in the order written, each to the bytes the earlier left, all or none (`all_or_nothing`, `each_unique_exact`, `order_is_written`); one temporary file, one rename; the refusal names the replacement it stopped at |
| `edit` | A partial read licensed an edit anywhere in the file | The session's read is a mask of the bytes it returned. An occurrence must lie wholly within them (`within_read`, `outside_refused`); the refusal ends with `next: read PATH La-Lb` for the lines it needs. Bytes an edit writes are known to the session |

**Fixed in #533** (proved first: `Calculus.Cover.searchCover`,
`searchSaw`; kernels `native::receipt::{search_cover, search_saw}`):

| Tool | Gap | Now |
|---|---|---|
| `search` | Did not exist; agents used `run grep`, which carries no receipt | `search PATTERN` with `{"path", "glob", "limit", "offset", "regex"}` and `search --paths GLOB`: in process, files in sorted path order, matches in file order, literal by default. The result is `complete` only when no file was skipped (too large over 1 MiB, not text, unreadable, ignored) and no match was cut (`search_complete_iff`); otherwise `partial left=N` with the counts by reason, and a cut result ends with `next: search …` for the rest. A search never witnesses `saw:` and licenses no edit (`search_never_saw`); the guard sees it as a read of its root path |

**Owed**, each with what is proved first:

| Gap | Issue |
|---|---|
| `run` keeps the start of long output and drops the end; shows nothing while running; cannot find toolchains under the hidden home; walks the tree twice | #536 |
| Tools read the session's grants, not the calling agent's | #478 |
| `kb` is one effect, so a read-only child could advance the plan | #478 |

Not changed, and why. A partial read no longer licenses an `edit` outside
the lines it returned (owner decision, 18 December 2026, #535); uniqueness
is still judged against the whole file, so a `before` that also occurs in
an unread line is refused as ambiguous. A command's non-zero exit is still a successful call: the
exit is the result, and it is never a gate. Malformed arguments to `run`
fall to the safe default today and will be refused (#536).

## Alternatives

- **Detached children with a handle and `wait`.** More flexible, and what
  background agents are elsewhere. Rejected for now: the turn's end would
  depend on work in flight, and arrival order would reach the parent.
- **Mail as the way a child reports.** Rejected by the machinery RFC
  already: a report is the result of a call and is recorded as one.
- **A model-written summary of the child's work.** Rejected: it is a lossy
  step between evidence and its reader. The manifest is written by the
  host and the transcript is readable.
- **Parallel writers in one tree with file locks.** Rejected: `run` writes
  what it likes inside the tree, so a per-file lock proves nothing.
- **A stop tool for parents.** Not needed under structured spawn.
- **A full-screen agent dashboard.** Rejected with the machinery RFC's
  reasons: the terminal's scrollback is the transcript. The picker is rows
  in the live region and one overlay.
- **Code Mode as the way to fan out.** Parked (#459).

## Open questions for the owner

1. **Click costs the wheel.** Mouse reporting on while agent rows show,
   with the wheel opening the pager, or click only after `↓`?
2. **Partial read, then edit.** Decided (owner, 18 December 2026, #535):
   the edited lines must have been read; a partial read licenses only the
   lines it returned.
3. **Tool roots for `run`.** Declaring `~/.cargo` and `~/.rustup`
   read-only in the sandbox is needed to run `cargo` at all; is a declared
   list in `.writfold/harness.toml` the right home?
4. **Defaults.** Fuel 20 requests a child, depth 2, 8 live children. These
   are guesses until measured.
5. **Children and gates.** May a child with the `gate` effect write a gate
   receipt, or is that the root's alone?

## Decision log

- 2026-12-18: Owner decision on #535: an edit's `before` must lie within
  lines this context has read; a partial read licenses only the lines it
  returned. Implemented with `native::splice::batch`.

- 2026-12-18: Owner asked that subagents be scrollable, pickable and
  clickable as in Claude Code, that subagent support be the best in
  performance and capabilities, and that the tools be reviewed and honed;
  correctness and determinism first. Reviewed; decided as set out here.
- 2026-12-18: Owner decision: agent rows sit under the boxed status line.
  Each row shows what the agent is doing and its tokens; mail in flight is
  shown if it helps. It does: the flag is on the recipient's row while the
  mail waits.
- 2026-12-18: Accepted under the owner's accept-by-default rule and the
  owner's blanket approval of the same day. The owner reviews, amends or
  rejects afterwards.
- 2026-12-18: #522 merged: the six tool fixes above, and an interrupted
  agent's children end with it at every depth.
- 2026-12-18: #159 (budgets and delegation, written when Writfold started
  no model) folded into #525. #478 rewritten as the wiring of grants,
  witnesses and the child's stop; mail moved to #528.
- 2026-12-18: Owner answers to the open questions. 1: mouse reporting while
  agent rows show is accepted. 3: tool roots are declared read-only and
  accepted once, decided in the
  [operator decisions RFC](2026-12-18-operator-decisions.md) after
  research into other harnesses (#548). 4: the default limits (20
  requests, depth 2, 8 live children) are accepted. 5: a child holding the
  gate effect may write a gate receipt. Detached children stay deferred.
  Question 2 is still open.
- 2026-12-18: The [final design](2026-12-18-harness-final-design.md)
  amends the picker's keys. `m` starts mail in the list and in an opened
  agent; typing there no longer mails. Stop is `x`, then `y` to confirm,
  in both places, and `Ctrl+X` goes. `↓` enters the list from the draft's
  last row, not only from an empty prompt. An opened agent keeps the
  prompt, the status box and the agent rows on screen, under a breadcrumb.
  The mail flag is `✉ N`. Its acceptance checks are on #530.
- 2026-12-23: Amended ("a spawn that was stopped", #1064): a stopped
  spawn's result and the parent's next turn say what became of each child
  and how to read what it did. No tool to list or wait on children; a stop
  still ends them. Accepted under the owner's standing approval.
- 2026-12-23: the spawns of one response share what the parent has left (#525). A reservation took everything, so a second child was started with no request. The share is fixed when the response arrives: `(left - 1) / (spawns + 1)` for a spawn that names no `requests`, `(left - 1) / spawns` for one that does. What a sibling does not ask for stays with the parent. A spawn that would get none is refused. The defaults stay. Laws: `granted_can_work`, `parent_keeps_one`, `shares_fit`, `parent_keeps_a_share` (a response that names no number), `order_does_not_matter`.
