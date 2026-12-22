---
rfc: "2026-12-18-harness-direction"
title: "A harness where a guard becomes enforcement"
status: accepted
implementation: in-progress
authors: [Fable]
created: 2026-12-18
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/450"
milestone: "Harness 1: a mediated turn"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A harness where a guard becomes enforcement

Under Claude Code, every Writfold refusal carries the words *a guard, not
enforcement*: Core decides only the calls a foreign harness chooses to show
it. This RFC fixes the direction of the Writfold harness around the one thing
only an owned harness can do: **every effect goes through one path that
Core's policy judges first and records after, and nothing reaches the model
or the world around it.** Everything else is ordered by whether it serves
that.

It re-orders, and in places simplifies, the four RFCs of 16 December
([native agent](2026-12-16-native-agent.md),
[witnessed turn](2026-12-16-witnessed-turn.md),
[candidate effects](2026-12-16-candidate-effects.md),
[session authority](2026-12-16-session-authority.md)). They stay accepted
and keep their text. Where this RFC and one of them disagree about order or
scope, this one decides; each carries a dated note saying so. The machinery
(engine, bus, rendering, crates, verification tools) is in the
[machinery RFC](2026-12-18-harness-machinery.md).

## Proof obligations

These were requirements when written. The turn kernel and general
admission are now proved (#464): `writfold_core::native::turn::step` and
`writfold_core::native::admit`, with the laws in `proofs/Calculus/Turn.lean`
and `proofs/Calculus/Admit.lean` and their links in
`proofs/Writfold/Conform/Turn.lean`. The rest below is still owed.

### 1. Kernels in `crates/writfold-core`

| Kernel | Inputs → output | State |
|---|---|---|
| `native::turn::step` | `(Turn, Input, limit) → (Turn, Output)` | proved (#464); every wait carries a host-assigned `Consult` token (`verdict_needs_token`) |
| `native::admit` | site decisions for one call of any kind → `Decision` | proved (#464); `Calculus.admitCall`, which is `Native.admit` with no hooks |
| `site::decide`, `site::stricter`, `guard::combine`, `guard::decide` | unchanged | proved, on `main` |
| `native::called`, `native::read::{contract, extent}`, `packet::cut` | unchanged | proved, on `main` |
| `native::effect::{record, reserve, recover}` | one admitted permit → one dispatch plan; a restart never dispatches again | in review under #452; kept, and composed under `turn::step` |
| `native::splice::batch::apply_all` | `(bytes, known, edits, read, generation) → bytes or refusal` | proved and wired ([effect kernels](2026-12-18-harness-effect-kernels.md), #455, #535) |
| `native::grants`, `native::run`, `native::receipt` | a child's grants; a command's admission and attribution; a read result's coverage | proved; `receipt` wired in `read` (#468), the others not wired ([effect kernels](2026-12-18-harness-effect-kernels.md), #478, #456, #468) |
| `guard::checkpoint::checkpoint_fresh` | `(ledger read, lines since the cut) → Fact` | proved (#474) and wired: the requirement word `checkpoint.fresh` (`guard/require/checkpoint.rs` classifies the ledger lines; tested) |
| `native::policy::judge` | `(pin, KB posture, site basis) → Decision` | proved and wired (#483) |
| `native::policy::escalate` | `(decision, refusal kind, times refused, limit) → Decision` | proved and wired (#483); a rule's deny never escalates (`deny_rule_never_escalates`) |
| `native::policy::prerequisite` | `(fact, satisfiable, satisfied, once) → Prereq` | proved and wired for `saw:skill:` (#466); `once` is `true` |
| `rulescope::kind::{kind_fact, in_kind_scope}` | `(kinds key, reported kind) → Fact / applies` | proved and wired (#476): `kinds` in rule files, judged by `rule_kinds::judges` |

`turn::step` is the whole decision of *what may happen next in a turn*. The
engine may only do what its output says.

### 2. Theorems (Lean, `proofs/Calculus/Turn.lean` and link theorems)

| Law | Statement |
|---|---|
| `dispatch_needs_pass` | `Dispatch c` is output only from `Judging c` on `Judged c Pass`. |
| `release_needs_record` | `Release c` is output only from `Settling c` on `Recorded c`; in every trace from `Idle`, a `Release c` follows a `Record c`, which follows a `Dispatch c`. |
| `every_call_answered` | From `Judging c`, every accepted input gives `Dispatch c`, `Refuse c`, `AskOperator c` (still judging) or `End`. The model is never asked again with `c` unanswered. |
| `undecided_never_passes` | `Expired` never gives `Dispatch`, `Release` or `End Settled`. |
| `end_needs_stop` | `End Settled` is output only on `StopJudged Pass`. |
| `stop_bounded` | Between a `Prompt` and the turn's `End` there are at most `limit` `Continue` outputs. |
| `interrupt_ends` | From every phase but `Idle`, `Interrupt` gives `(Idle, End Interrupted)`. |
| `reject_identity` | An input the phase does not accept leaves the turn unchanged. |
| `admit_closed` | `admit` passes exactly when every site decision passed (from the proved `closed_pass_iff`); an extra hook's answer can only narrow it (`hooks_only_narrow`, from `guard::combine`'s laws). |

Mutants that must break them: dispatch on `Ask`; release on `Returned`;
drop the `Expired` arm of `Judging`; accept a verdict for another call;
count `Continue` from zero after each call; settle on `Done`.

### 3. Protocol models (TLA+, with mutants and probes)

Checked with TLC on 18 December 2026 (numbers in the
[assurance guide](../guide/assurance.md#the-harness-protocols)). Each
model's mutants fail the property their comment names, and each probe
reaches its state. The models are about the design, not a refinement of
the Rust.

| Model | What it checks | Issue |
|---|---|---|
| `spec/HarnessSite.tla` | One engine following `turn::step`, a policy worker that is slow, out of order or dead, an operator who answers an ask or interrupts, a tool worker whose results may come after an interrupt, a clock. No tool starts without a pass for that call at its own consult; no result is released without its record; an answer about a consult the engine has moved past changes nothing; a call is dispatched at most once; every transition a pass allows stands on a pass (an undecided site never passes); a late result is never released. Liveness: every turn ends, even with the policy worker dead. | #465 |
| `spec/HarnessMail.tla` | Spawn and return as judged calls; a child's grants never exceed its parent's; mail delivered only when the recipient's next request is assembled, never mid-call, at most once, oldest first; a full box refuses the sender and nothing is dropped; mail to a finished agent bounces. | #478 |
| `spec/HarnessJournal.tla` | Several calls, crashes that may tear the line being written, a lost file. Every call that ran has a whole, synced intent line; no call runs twice; resume never reports a call that ran as not run; a missing journal is no history, not a clean session; identities are never reused. The single dispatch boundary stays `NativeRead.tla`'s (#452). | #470 |
| `spec/HarnessEdit.tla` | The simplified edit: new bytes computed from the bytes the model read, a digest re-check, a synced temporary file and a rename, a crash at any moment. The file is never torn; the splice is always on bytes the model read; in a single-writer work tree no edit is lost. With an outside writer, every loss lies in the re-check-to-rename window (probe `WindowLoss`): the re-check narrows that window and cannot close it, so the run's work tree must have one writer. | #455 |

**Finding: answers must name their consult.** `HarnessSite`'s mutant
`AsShipped` is the scaffold's matching (`engine/turns.rs::verdict`: the
site, and the call where the phase has one). TLC refutes it in five
steps: a prompt is interrupted at prompt-submit, a second prompt is
submitted, and the policy worker's late pass for the first opens the
second turn. The same holds for a late stop answer after a refused stop
continued the turn. The kernel's `Prompted` and `StopJudged` carry no
identity, so `reject_identity` cannot see this. The obligation, for #483
before the engine is wired: every `Consult` carries a token, every
verdict names the token it answers, and the engine accepts only the
verdict for the consult it is waiting on. The design configuration binds
answers that way and passes. Met on 18 December 2026: the kernel's waits
hold a `Consult` token and `verdict_needs_token` is proved (decision log).

**Assumption the models make explicit.** The engine has no deadline while
a call runs (`Running` ignores `Expired`), so a turn ends only because
every dispatched call returns: the edge's supervisor (#456) must turn a
dead or timed-out tool into an error return.

### 3a. Policy-side kernels (theorems first; proved 18 December 2026)

Formalized before any wiring (owner rule: formalization first). Laws in
`proofs/Calculus/SitePolicy.lean`, `Checkpoint.lean` and `KindScope.lean`,
links in `proofs/Writfold/Conform/SitePolicy.lean`.

| Law | Statement |
|---|---|
| `judge_closed` | A harness site judges under a closed posture whatever the KB's posture says. |
| `judge_pass_iff` | A site passes exactly when the policy pinned at session start is still in force (`pin = yes`) and the site passed (no rules, no match or a judged pass). |
| `pin_moved_denies` | A policy that moved, or could not be read, denies every call. |
| `escalate_never_passes` | Asking the operator after repeated refusals never turns a refusal into a pass. |
| `escalate_asks_after` | A refusal for something owed (a prerequisite, a gate, a checkpoint) becomes a question exactly once it was shown `limit` times (the RFC's "twice": `limit = 2`). Answering that question is an approval of this exact call, as for any `ask`. |
| `deny_rule_never_escalates` | A rule's own deny stays a deny however often it was shown: repetition never walks an operator past an absolute rule. |
| `prerequisite_pass_iff` | A prerequisite passes only when met. |
| `satisfy_needs_unmet`, `satisfy_once` | The host satisfies only an unmet, satisfiable prerequisite it has not yet satisfied for this call: never twice, never on doubt. |
| `unknown_owed` | A prerequisite that could not be read is owed. |
| `refuse_once_iff` | Whether satisfying refuses the call once or judges it again at once is the `once` setting alone (the owner's open choice; the RFC's rule is `once = true`). |
| `flow_adds_no_pass` (#472) | Whatever passes with a flow's compiled rules beside the hand-written ones passes with the hand-written ones alone. Stated over the abstract compile (a list of decisions); the flow format waits for the owner's flow. |
| `fresh_iff` (#474) | Over a whole ledger, `checkpoint.fresh` is met exactly when no write, shell or publish line follows the last checkpoint line. |
| `fresh_unknown_unless_whole`, `fresh_doubt_never_passes` | A ledger not read whole is unknown, and a rule requiring the word never passes on it. |
| `kind_scope_keeps_doubt` (#476) | A host that reports no kind keeps every `kinds` rule: never a quiet pass. |
| `kind_scope_told`, `kind_scope_unscoped` | Over a told kind, a `kinds` rule judges a call exactly when its kind is listed; a rule without the key judges every call. |

**Format change (#476).** A guard rule may carry `kinds = ["read" |
"write" | "shell" | "skill" | "spawn" | "tool", ...]`. It is a scope key:
judged by `guard::applies`, so a host whose binding reports no kind keeps
the rule. Built (#476, amendment of 18 December 2026): the key is read
by `guard::rule_kinds` and parsed beside `tools` and `paths`; it is for
`pre-tool-use` rules, and refused beside `commands` (a command is a shell
call already) and on a `stop` rule. A rule with `kinds` and no `tools`
judges every call of those kinds; with both, a call must be a named tool
of a listed kind. The call's kind is the host binding's (`writfold_kind`,
or Claude Code's tool map); when the binding's own `reports` list leaves
that kind out, the host did not say and `in_kind_scope` keeps the rule
(`kind_scope_keeps_doubt`), so a rule is never quietly passed because a
host cannot tell. The Writfold harness's binding is the built-in `native`
(`guard check --harness native`): it reports every kind and a read's line
counts. `kb lint` warns (`rule.kinds-would-say`) about a rule whose
`tools` are all Claude Code names of one kind where `kinds` would say the
same under every host. No new proof obligation beyond the five theorems
above; the key's parsing, the native tool map and the lint are tested.

Tested, not proved: which rule file applies and the parity of a harness
site's decision with `writfold kb guard check` for the same event (the
same code path, compared in #483's test); the pinned identity itself and
how it is read; how ledger lines are classified for freshness; which kind
a host reports; the wording of a refusal.

### 4. What stays tested and not proved

The engine's bookkeeping around `turn::step`, the tool adapters, containment,
the provider adapter, layout and painting. Each is tested as the
[machinery RFC](2026-12-18-harness-machinery.md#which-tool-proves-what)
says: replayed event tapes, bounded model checking of the queue and layout
arithmetic, and PTY tests. Two structural rules are checked by the build,
not by review: `writfold-harness` is a Tauten `core` crate (no file, process,
network, clock or terminal), and only the engine's `dispatch` constructs a
`Dispatch` command (#464 makes that a private capability value).

### 5. Laws, words and sites

`turn::step` implements a new calculus operation (`Calculus.turn`) under law
S (sites and postures): every harness site is a **closed** site, so
`open_is_declared` has nothing to declare. `native::admit` links to
`Calculus.admit`. Words the harness prints (`refused at <site>`, `owes`,
`next:`, `coverage=`, `record=`) get claims-register rows with their
resolver in the change that first prints them from real policy (#483); the
mock demo prints them from a table and registers nothing.

## The vocabulary

Five words. A reader who knows them can predict the harness.

- **Call.** One thing an agent asks to happen: a kind (`read`, `write`,
  `shell`, `kb`, `skill`, `spawn`, `mail`, `deliver`, `publish`), a subject
  and arguments. The host assigns its identity. The kinds map onto Core's
  neutral event kinds, so one rule file serves Claude Code and the harness.
- **Site.** A fixed point of a session where Writfold is asked. There are
  seventeen ([the catalogue](#the-site-catalogue)). The list is closed: no
  plugin adds one, and no code path performs an effect outside one.
- **Decision.** `pass`, `ask` or `deny`, from Core's existing guard
  calculus. A site that did not answer by its deadline is *undecided*, and
  undecided is never `pass`.
- **Outcome and receipt.** What a call returned, with what it stands for:
  the record Writfold wrote, the exact source, and how much is covered. A
  gap stays a gap.
- **Hook.** What runs at a site. First Core's own evaluation, in process.
  Then, optionally, commands the project declares. A hook can **inject**
  context, **judge**, and **record**. It cannot rewrite a call the model
  wrote: a changed call is a new call, judged again.

## Tools

| Tool | Does | Result speaks |
|---|---|---|
| `read` | A file, a range, a diff, a retained result | `source=path@commit#Lx-Ly`, `coverage=partial left=N` |
| `search` | Bounded text and path search | which roots were searched, what was skipped |
| `edit` | Replace one exact, unique `before` with `after` in a file read in this session at these bytes | the diff, the file's new digest |
| `run` | One contained command, supervised | exit status, what changed on disk |
| `kb` | One Core verb line, in process: `find`, `show`, `gate run`, `plan`, `checkpoint`, `deliver` | Core's own output and exit code |
| `skill` | Load a declared skill | the skill's digest and the plan steps it added |

Later, behind the same path: `spawn`, `mail` (#478). There is no raw shell
and no raw file write beside these. Every result ends with one trailer line
in Core's record language, written by the host, never by the model:

```text
# coverage=partial left=178 source=src/config.rs@4f2a91c#L90-L95 record=ledger:…
```

`kb` is the important one. The agent does not learn a second vocabulary for
gates, plans, receipts and checkpoints: it types the Core verb it would type
in any other harness, and the harness runs it without a subprocess.

## The site catalogue

Every site can record. "Blocks" means its decision can stop what it guards.

| Site | When | What Writfold sees | What it can do | Blocks |
|---|---|---|---|---|
| `session-start` | A session starts or resumes | KB, policy identity, run pointer, flow | Inject the packet and the flow's start skills; open or resume the ledger; refuse a session whose policy cannot be read | yes |
| `prompt-submit` | The operator submits | The prompt, the run | Inject lookups (`kb find`); record the prompt; decline | yes |
| `model-request` | Before each request to the provider | Exactly what will be sent | Record the cut; hold a request that carries an unrecorded result | yes |
| `skill-load` | A skill is asked for, by the model, the operator or a requirement | The skill, its digest, the plan | Splice its steps; inject its text; deny an undeclared skill | yes |
| `plan-change` | A plan step advances, is revised or skipped | The step, its gates | Deny an advance whose gates are not met | yes |
| `pre-tool` | Before a `read`, `search`, `edit`, `run` or `kb` call | The whole call, the ledger, the run | Pass, ask, deny with what is owed; do a host-satisfiable prerequisite first | yes |
| `post-tool` | After the call returned, before the model sees it | The outcome and its bytes | Write the ledger line and receipt; withhold the result if that fails | yes |
| `subagent-start` | Before a child starts | The task, the grants asked | Deny; narrow grants to the parent's; inject the child's packet | yes |
| `subagent-return` | A child's turn ended | Its report and how its turn ended | Record; require the report as a delivery candidate | yes |
| `mail-send` | An agent posts mail | Sender, recipient, text | Deny; record | yes |
| `mail-deliver` | Mail reaches its recipient's next request | The envelope | Mark it as data, not instruction; withhold | yes |
| `pre-compact` | Before the context is cut | What will be dropped | Require a checkpoint draft first | yes |
| `post-compact` | After the cut | The new context | Re-inject the packet; record the cut in the ledger | no |
| `stop` | The model ends its turn | Run, plan, gates, ledger | Pass, or continue the turn with what is owed (bounded) | yes |
| `deliver` | A candidate is filed or handed off | The candidate's exact bytes, its mode | Run the mode's checks (prose rules, citations, claims); refuse a candidate that is not ready | yes |
| `publish` | A commit, push, post or PR | The route, the exact bytes to be posted | Pass only when a ready candidate holds exactly those bytes | yes |
| `session-end` | The session ends | Everything | Cut the ledger; write a checkpoint draft | no |

Edits have no site of their own: an edit is a `write` call, judged at
`pre-tool` and recorded at `post-tool` with the file's bytes before and
after. A commit or push typed into `run` is recognised by Core's existing
command reader and judged at `publish` as well as `pre-tool`.

The scaffold declares these as `writfold_harness::site::Site`, with each
site's powers and deadline. The engine reaches ten of them today
(`prompt-submit`, `pre-tool`, `post-tool`, `skill-load`, `subagent-start`,
`subagent-return`, `mail-send`, `deliver`, `publish`, `stop`) and the mock
demo exercises six. The other seven are declared and not yet reached.

## Why an agent cannot go around a site

Each line is an obligation with the tool that carries it.

1. **One path.** An effect starts only where `turn::step` outputs
   `Dispatch`, and that needs a pass for that call (`dispatch_needs_pass`,
   Lean). The engine cannot construct a dispatch any other way (type-level
   capability, #464; checked structurally).
2. **A closed tool set.** A name outside the session's tools cannot be
   dispatched, and a tool whose declared kind differs from the call's kind
   does not run (tested in the scaffold).
3. **No ambient authority in the engine.** `writfold-harness` cannot open a
   file, start a process or read a clock (Tauten `core` tier, checked on
   every build).
4. **`run` is contained.** Landlock and seccomp: the work tree read-only
   unless the call was granted a write, no `.git`, KB or `.writfold/`
   writes, no network unless granted. Where the kernel cannot provide
   that, `run` is refused, not run uncontained. What a command changed is
   detected afterwards and recorded (#456). This is the weakest line and is
   described as containment, not proof.
5. **Subagents are the same engine.** A child is another turn in the same
   `Engine`. Its calls pass the same sites, and its grants are a subset of
   its parent's (`grants_narrow`, Lean, #478).
6. **Scripts are callers.** If [Code Mode](2026-12-18-script-runtime.md) is
   ever built, a script's host call is a `Call` like any other.
7. **Undecided is denied.** A hook that crashes, hangs or answers late is
   an `Expired` input (`undecided_never_passes`, Lean; late and duplicate
   answers in `HarnessSite.tla`).
8. **Nothing unrecorded reaches the model.** `Release` needs `Recorded`
   (`release_needs_record`). If the record cannot be written the turn ends
   `Held` and says so.
9. **Policy cannot be edited from inside.** `.writfold/` and the KB's Git
   directory are outside every write grant; the policy identity is pinned at
   session start and a change ends the session's authority to act (#483).
10. **Backstops that do not trust the harness.** `gate verify` in CI re-runs
    the recorded command at the recorded commit, and `handoff check` reads
    the run in a clean clone. A modified harness can lie to its user; it
    cannot make those two agree with it.

The trust model does not change: this resists mistakes and shortcuts by a
cooperating agent, not a hostile operator who rebuilds the binary.

## Requirements are data

Projects already say what must hold in `.writfold/guards/*.toml`,
`.writfold/deliveries/*.toml`, `.writfold/skills/*.toml` and plan templates.
The harness adds no policy language. It evaluates the same files at more
sites, under a closed posture.

**Required before X.** At X's pre site the kernel evaluates the requirement
over the session ledger and the KB.

- Met: X passes. Nothing is shown.
- Unmet and **host-satisfiable** (a load of a declared skill, the one case
  the kernel has: `native::policy::Need`): the host does it now as its own
  recorded call, injects what it returned, and refuses X **once**. The
  model wrote X before it had the required context; it now has it and
  decides again. Cost: one model step, no operator action.
- Unmet and not host-satisfiable (a gate, an attestation, a plan step):
  X is refused with what is owed and the exact next command.
- Unknown (a record that cannot be read): the rule's action, never a pass.

**Required at delivery.** The model names a candidate; the host sends its
bytes. The `deliver` and `publish` sites run the mode's checks over exactly
those bytes, so the Claude Code case of "the posted text differs from the
checked text" cannot occur.

**Required at stop.** The stop site evaluates the stop rules. Unmet, the
turn continues with what is owed, at most `limit` times; then it ends
`Unsettled` and the operator is told. It never ends `Settled` on a deny.

**Flows** (planned, #472, waits for the owner's own flow). One file,
`.writfold/flows/<id>.toml`, that names what a way of working needs at each
site (skills and a plan at start, a lookup on prompt, requirements before
effects, modes at delivery, requirements at stop, a checkpoint at a cut) and
compiles to the rule, mode and plan evaluation above. It adds one
requirement word, `checkpoint.fresh` (#474). It is sugar over existing
kernels, and it is not built.

## Under Claude Code

Core stays whole without the harness. The same rule files apply, with what
a foreign harness allows:

| | Writfold harness | Core under Claude Code hooks |
|---|---|---|
| Which calls are judged | Every call, by construction | The calls the harness shows a hook |
| Undecided | Denied | Passes unless the posture is `ask` or `deny`; a killed hook is not seen |
| Prerequisite | The host can do it and retry | Refuse and tell the model; the model must act |
| Shell | Contained, effects detected | The command line is read, not run |
| Result before record | Withheld until recorded | The model has it either way |
| Prompt-time lookups | Injected at `prompt-submit` | Injected at `UserPromptSubmit` when the plugin's `prompt_lookup` option is set (#477); otherwise at session start |
| Subagents | Same engine, narrowed grants | What the harness reports as `spawn` |
| Mail between agents | A site | Not visible |
| Delivery bytes | The host posts the checked bytes | A route compares what it can read |
| Words on a refusal | `refused at <site>` | `a guard, not enforcement` |

## The friction budget

Enforcement that is slow or opaque gets turned off. Targets, to be measured
in the gate that first wires real policy (#483) and kept as budgets after:

| | Target |
|---|---|
| `pre-tool`, no rule matches | p95 ≤ 5 ms |
| `pre-tool`, judged | p95 ≤ 20 ms |
| `post-tool` record | p95 ≤ 10 ms |
| `prompt-submit` with a lookup | p95 ≤ 50 ms |
| `stop` | p95 ≤ 50 ms |
| `session-start`, warm | p95 ≤ 100 ms |
| A project's command hook | default limit 5 s, most 60 s, then undecided |

The engine's own deadlines (2 s for a call's sites, 10 s at stop and
delivery, 20 s at session start) are fail-closed bounds, not targets.

A refusal is four parts, in this order: what was refused, the rule and its
file, what is owed, and one `next:` line that can be run as written. The
same call refused twice for the same thing is not refused a third time: it
becomes a question to the operator. A pass prints nothing.

## One task through every site

"Restore the 5 ms default, have a reviewer check it, commit."

1. `session-start`: the packet, the run and the flow's generated text are
   injected. The ledger opens.
2. `prompt-submit`: `kb find timeout default` runs; three rows are injected.
3. `model-request`: the request is recorded as cut.
4. `pre-tool` `read src/config.rs`: passes silently. `post-tool`: ledger
   line with the file's digest and range; the result is released with its
   trailer.
5. `pre-tool` `edit src/config.rs`: the rule *guidelines-first* owes the
   declared skill `rust`, whose instruction file is `docs/rust.md`, at its
   current bytes. Host-satisfiable: the host loads the skill, records the
   load with its digest, injects the text and refuses the edit once.
6. The model re-issues the edit. `pre-tool` passes; `post-tool` records the
   bytes before and after.
7. `subagent-start` `reviewer`: grants narrowed to read-only; the child's
   packet is injected. Its `read` passes the same two sites.
8. `subagent-return`: the report is recorded and released to the parent.
9. `stop`: the plan step owes gate `unit`. The turn continues with
   `next: kb gate run unit`.
10. `pre-tool` `kb gate run unit`: passes. Core runs the gate and writes the
    receipt. `plan-change`: the step advances, its gate now met.
11. `deliver` `commit-message`: the mode's prose rules and citation check
    run over the candidate. One citation is stale; refused with the line and
    the fix. The model fixes it; the candidate is ready.
12. `publish` `git commit`: the host commits with the candidate's bytes.
13. `stop`: passes. `session-end`: the ledger is cut and a checkpoint draft
    is written.

A simplified form of steps 4 to 10 runs today in the mock demo
(`writfold-agent --demo`): the policy is a table standing in for Core, the
model does the owed read itself, and grants are not narrowed. The rest is
the work of the milestones.

## Keep, simplify, defer

**Keep.** Core mandatory and one-way. The `read`, `edit`, `run` surface.
Sites in the driver. The proved `called`, `read::admit`, `extent`, `cut`
kernels. One provider first. No plugin runtime. The private journal stays
out of the KB.

**Simplify.**

- The journal: append-only JSONL with the intent written before dispatch.
  A call with an intent and no outcome is *uncertain* and is never retried
  automatically. The per-attempt kernel in review under #452 is kept: it is
  the proof that a restart never dispatches twice, whatever the storage.
  What waits is the storage itself, the hash-chained SQLite grammar (#470);
  it can return if a real incident needs it.
- The edit: one exact, unique replacement in the run's own work tree,
  refused when the file changed since it was read. The private sealed
  candidate is deferred (#455).
- Provider "qualification": a recorded stream replayed in tests, plus a
  loopback, instead of a ceremony before any real turn (#454).
- Byte fidelity of the request: keep the proved `cut`; defer `project`,
  `bind_request` and the Lean-against-Rust trace comparison until a real
  provider is wired.

**Defer.** Code Mode (#459, [thoughts](2026-12-18-script-runtime.md)).
Vim motions (#479). Customisation as data (#480). Host-wide peers before
in-process subagents work (#458 after #478). Verus was dropped (owner,
18 December 2026; #482 closed).

## Milestones

1. **[Harness 1: a mediated turn](https://github.com/writfold-dev/writfold/milestone/82).**
   Scaffold (#463), the proved turn kernel (#464), Core wired at the sites
   with `read` and `kb` (#483), receipt-language results (#468), skills and
   session start (#466), the stop site (#467), the live-region terminal
   (#453), the site protocol model (#465). The per-attempt kernel in flight
   under #452 finishes alongside and is used by #483. Exit: a scripted model does a
   read-and-review turn against a real KB, is refused once with a fix, and
   ends settled, with every line in Core's ledger.
2. **[Harness 2: real work](https://github.com/writfold-dev/writfold/milestone/83).**
   One provider (#454), `edit` (#455), contained `run` and gates (#456),
   deliver and publish (#469), journal and resume (#470), bounded checks
   (#471).
3. **[Harness 3: the owner's flow](https://github.com/writfold-dev/writfold/milestone/85).**
   Flows (#472), prompt lookups (#473), `checkpoint.fresh` (#474), delivery
   checks at the sites (#475), `kinds` on rules (#476), Core under Claude
   Code (#477).
4. **[Harness 4: subagents, mail and sessions](https://github.com/writfold-dev/writfold/milestone/84).**
   #478, #458, #457, #460, and from the
   [subagents and tools RFC](2026-12-18-subagents-and-tools.md): #523 to
   #532.
5. **[Later](https://github.com/writfold-dev/writfold/milestone/86).**
   #479, #480, #481, #459.

**22 December 2026.** The four numbered milestones are retired. What they
still held open is in
[v0.6.0-dev.84](https://github.com/writfold-dev/writfold/milestone/94),
[v0.6.0-dev.85](https://github.com/writfold-dev/writfold/milestone/96) and
[Harness: backlog](https://github.com/writfold-dev/writfold/milestone/86),
ordered by the [daily commands RFC](2026-12-22-daily-commands.md) and its
companions.

## Alternatives

- **Keep the 16 December order.** It qualifies bytes and a provider before
  any loop can be used, and leaves hooks, skills and the owner's flow
  without a home. Rejected for order, not for content.
- **Adopt Splicery edits, Weft plans or Plyrune.** Each brings its own
  vocabulary and approval flow. One exact replacement plus Core's gates
  covers the same need with one. Rejected, as the mission already says.
- **A general hook API with rewrite.** A hook that rewrites calls makes
  "what did the model ask for" unanswerable. Rejected.
- **Enforcement by prompt.** Telling the model to follow the flow is what
  exists today. Rejected as the mechanism; kept as the explanation.

## Decision log

- 2026-12-18: Owner asked for a harness with simple, powerful tools, a small
  proved core, tools that speak evidence and receipts, hooks that make gates
  and policies native so an agent cannot skip them, and no obligation to
  keep Splicery, Weft or Plyrune complexity. Direction reviewed and set out
  here.
- 2026-12-18: Owner decision: Writfold Core is everything Writfold was and
  works without the harness; Writfold is the full toolchain and the harness.
  The harness depends on Core, never the reverse.
- 2026-12-18: Owner made enforcement a design requirement: no friction for
  agents, and no way to skip what the user's flow requires. The site
  catalogue, the no-escape obligations and the friction budget answer it.
- 2026-12-18: Accepted under the owner's accept-by-default rule. The owner
  reviews, amends or rejects afterwards. Flows (#472) wait for the owner's
  description of the flow in use.
- 2026-12-18: #464 proved the turn kernel and general admission. Two
  statements were sharpened while proving them: `every_call_answered` also
  says a judged call's deadline refuses it (the "drop the `Expired` arm"
  mutant breaks nothing else), and `stop_bounded` is proved through a
  trace invariant (`reach_inv`) that the "count from zero" mutant breaks.
  The calculus name `Calculus.admit` was taken by the action/requirement
  admission, so general admission is `Calculus.admitCall`.
- 2026-12-18: Policy-side kernels formalized before wiring (owner rule:
  formalization first): `native::policy::{judge, escalate, prerequisite}`,
  `guard::checkpoint::checkpoint_fresh` (named `fact::checkpoint_fresh` in
  #474; it lives beside the other requirement facts) and
  `rulescope::kind::{kind_fact, in_kind_scope}`, with `flow_adds_no_pass`
  over `guard::call::decide_all`. Section 3a.
- 2026-12-18: The protocol models were checked (#465, #478, #470, #455).
  `HarnessSite` found that the scaffold takes a late prompt-submit or stop
  answer from an earlier consult for the current one; verdicts must name
  their consult's token (obligation on #483). `HarnessEdit` showed the
  simplified edit's re-check cannot close the window before the rename
  against an outside writer, so the run's work tree has one writer.
- 2026-12-18: The effect kernels (edit, grants, supervised command, result
  coverage) are proved before wiring in the
  [effect kernels RFC](2026-12-18-harness-effect-kernels.md); the edit's
  read check also binds the file's write generation.
- 2026-12-18: Answers name their consult (#465, #483). Every wait on a site
  in `native::turn` holds a host-assigned `Consult` token; prompt-submit,
  pre-tool, post-tool and stop answers and every deadline name it, and an
  answer for another wait changes nothing (`verdict_needs_token`). The
  engine assigns the tokens and sends them with each consult; the
  `AsShipped` traces are engine regression tests. `HarnessSite`'s main
  configuration already modelled token binding.
- 2026-12-18: Escalation never overrides a deny rule (owner's blanket
  approval, 2026-12-18). `escalate` takes the refusal's kind: only a
  refusal for something owed becomes an operator question after `limit`
  showings; a rule's own deny stays a deny (`deny_rule_never_escalates`),
  so an operator cannot be walked past an absolute rule by repetition.
- 2026-12-18: #483 wired (in-process Core policy at pre-tool, post-tool
  and stop; `read` and `kb` tools; `writfold-agent --script`). The agent
  imports `writfold-app` for the `kb` tool's verb parsing, as the
  simplification RFC records. A refusal counts as owed (and may reach the
  operator after the limit) only when every refusing rule has a way past in
  Core's table; `never` and delivery denials stay absolute. Friction, debug
  build on a shared machine (load about 30): pre-tool with no matching rule
  p95 0.6 ms, post-tool 0.2 ms, stop 0.5 ms, all within budget; a judged
  pre-tool call p95 about 216 ms against the 20 ms budget, Core's own
  judged path (`guard check` takes the same 150 to 210 ms from the shell);
  tracked as a follow-up.
- 2026-12-18: #468 wired: `read` claims what `native::receipt::cover`
  allows over the proved `extent`; a read that cannot witness is recorded
  as a plain tool call (`saw`). The trailer grammar is documented in
  `docs/guide/harness.md`.
- 2026-12-18: #466 wired. The engine consults no session-start or
  post-compact site yet (the turn kernel waits at prompt-submit; compaction
  is #457), so the policy injects Core's session-start packet at the
  session's first prompt-submit and answers post-compact with every
  required row (the packet and each loaded skill). The host satisfies a
  prerequisite only when every refusing rule requires nothing but
  `saw:skill:<id>` of declared skills; anything else stays owed. `once`
  stays `true` until the owner decides. A session whose guard rules do not
  parse, or whose run cannot be resumed, starts no turn and names
  `writfold kb lint` or `writfold kb runs`.
- 2026-12-18: #467 wired. Each stop asks Core's stop rules as a fresh
  turn (`stop_hook_active` false), so an unmet blocking rule refuses every
  stop and `STOP_LIMIT` with `stop_bounded` is the harness's one bound; a
  rule's own `limit` stays Claude Code's. Core's hook draft writer is
  exposed as `hook::draft` and runs at stop (with the turn's text, which
  the stop consult now carries), pre-compact and session end. The engine
  consults no pre-compact or session-end site yet: the policy answers
  pre-compact when asked, and the scripted host ends the session itself.
  A call running at an interrupt closes as uncertain.
- 2026-12-19: #457 wired (compaction). `native::compact::{cut_at, plan}`
  are proved first (`cut_bounded`, `cut_keeps`, `cut_pairs`, `plan_open`,
  `plan_tiny`, `plan_cut_fits`). The engine takes `Event::Compact`: only
  between turns, `pre-compact` (draft and ledger cut) then `post-compact`
  (the rows to put back), then `Command::Cut` to the model's adapter,
  which plans with the kernel; only a cut that was made releases the rows.
  No summary is written: the operator's prompts of the dropped part stay
  verbatim and the model is told what was cut. After `post-compact` no
  read is edit credit. Not done: a trigger (the interactive edge, a token
  threshold; #454), searching sessions and forking (the rest of #457).
- 2026-12-18: Friction measured in a release build (#483), 200 samples a
  site, 32 cores at load 25 to 33 from other work, so numbers are upper
  bounds: pre-tool with no matching rule p50 52 µs, p95 67 to 111 µs;
  judged pre-tool p50 6.9 to 7.4 ms, p95 11.2 to 11.9 ms; post-tool p95
  51 to 83 µs; stop p95 109 to 162 µs. All within the budget. The 216 ms
  first reported for the judged path was a debug build.
- 2026-12-18: The journal (#470) landed as append-only JSONL in the private
  Git directory with intent synced before dispatch, replay through
  `Engine::step` and resume that never dispatches. Resume adds no decision:
  "uncertain" is the journal's own definition (an intent with no return,
  `spec/HarnessJournal.tla`) and an open turn is closed by the proved
  interrupt. #452's per-attempt `effect::recover` is not on `main` yet;
  when it lands it replaces `replay::uncertain` as the rule used on
  resume. Whether the hash-chained SQLite grammar is still needed waits
  for evidence from use, as #470 asks.
- 2026-12-19: A missing journal is missing local history (#470). A session
  whose own ledger shows it ran, resumed with its journal gone, refuses to
  start and says so (`its local history is lost`) instead of starting an
  empty run; a session id nothing has used is a new session. The check is
  the session ledger's presence and size, adapter code, tested end to end.
  Still open: `effect::recover` (#452) is not on `main`, so the journal's
  own `replay::uncertain` stays the resume rule; a replay test over a real
  provider's recorded session needs a recording (#454), the scripted
  sessions are replayed today.
- 2026-12-18: Whether the host may satisfy a refusal itself (#466) was
  adapter code, tested only. It decides between refusing and acting, so it
  moves into Core: `native::policy::need` classifies one requirement of a
  refusing rule and `native::policy::host_satisfiable` decides, with laws
  `need_declared_iff` and `host_satisfiable_iff` (satisfied by the host
  exactly when Core named nothing beyond the rules, something is owed, and
  everything owed is a load of a declared skill). The reworded stop
  refusal (#467) only reformats Core's text and stays tested.
- 2026-12-18: `edit` (#455) landed over the proved splice kernel (now `native::splice::batch::apply_all`, #535).
  The host keeps, per session, the digest and write generation of each
  file's last recorded read; a read counts once its ledger line is
  written. After an edit the session's knowledge moves with the bytes it
  wrote, so consecutive edits need no re-read; any write the session did
  not make through `edit` must move the generation (`run`, #456). A
  refused edit is still recorded as a `file.write` attempt, which can only
  make a requirement stricter. The sealed private candidate stays deferred.
- 2026-12-18: `run` (#456) landed with bubblewrap as the containment: all
  namespaces unshared, read-only root, the work tree writable only for a
  write call with `.git`, `.writfold/` and the KB kept read-only, home
  hidden, no network unless granted, descendants confined to the
  sandbox's process namespace. Landlock and seccomp directly would need
  `unsafe` (forbidden) or a new dependency; bubblewrap is an explicit
  native dependency like Git, probed at each call, and `run` refuses where
  it does not work. A seccomp denylist is loaded through
  bubblewrap (#649); stated as containment, not proof. Grants: until #478 configures them, a session holds everything
  but network, delivery and publishing. A changed file moves its write
  generation, so an earlier read cannot be used to `edit` it.
- 2026-12-18: Subagents and tools reviewed in the
  [subagents and tools RFC](2026-12-18-subagents-and-tools.md): a child
  lives inside its parent's spawn call, several children are several calls
  in one step released in call order, witnesses are per agent, write is
  lent to one agent per tree. `edit` refuses reserved places and `read`
  refuses a misread range (#522). Tool gaps are #533 to #536.
- 2026-12-19: Owner decision on
  [#726](https://github.com/writfold-dev/writfold/issues/726): strike the
  host-satisfied whole read. "Requirements are data" and step 5 of the
  worked example said the host could satisfy a rule that owes a whole read
  of a file, and could run a `kb find`, as prerequisites of a call. The
  kernel has one host-satisfiable need, a load of a declared skill
  (`native::policy::Need`, `host_satisfiable_iff`), and it stays that way.
  The example's guideline is now a declared skill whose instruction file
  is that file: by the
  [skill witness](2026-12-19-skill-load-witness.md) the host's load and a
  whole read of the file are the same fact. A lookup for the names in a
  prompt is the `prompt-submit` site's (#473), not a prerequisite of a
  call. `Need::WholeRead` is not built. Step 1 no longer loads that skill
  at session start: a flow has no start table
  ([flows RFC](2026-12-19-flows.md)), so the skill is loaded when the first
  effect that owes it is refused, which is step 5.
