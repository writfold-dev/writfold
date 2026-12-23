---
rfc: "2026-12-19-stop-scope"
title: "A stop rule scoped by what was done"
status: accepted
implementation: partial
authors: [Fable]
created: 2026-12-19
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/754"
milestone: "Flow gaps 5: closure"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A stop rule scoped by what was done

From a review of field experience running agent flows under Claude Code
hooks ([#704](https://github.com/writfold-dev/writfold/issues/704)). It
closes the row "a stop rule cannot yet say 'a turn that did X'" of that
tracker.

## Summary

A `stop` rule and a flow `[[stop]]` row take the scope keys of a
`pre-tool-use` rule: `kinds`, `tools`, `commands`, `command_has`,
`command_lacks`, `paths`, `repos` and `spawns`. With any of them the rule
judges a stop only when the actor whose stop it is, or an actor it started,
made a call those keys take, at any time since the session began. Without
them a stop rule is what it is today.

The scope is read once, at the call, by the reader a `pre-tool-use` rule
uses, and the answer is written to the session's ledger when the site lets
the call through. The stop site reads answers; it never reads a command a
second time. A rule is left out only on a told absence: a ledger read
whole in which every line answered "not this rule". Anything less keeps
the rule, so a doubt costs what an unscoped rule costs today.

No new requirement word, no new site, no new action.

## Motivation

Every check at the end of a turn in the field flow had one form: if this
session did X, then before it ends it owes Y. It edited a repository, so
the checks of its run must be settled. It gathered notes, so they must be
saved. It posted, so the post must be recorded. Each "if" was written as a
heuristic over the host's transcript: a weight per kind of call, a count
that started when work was launched and not when it returned, the name of
a workflow. Several were wrong, and the usual symptom was a session that
had only answered a question being held by a check meant for authoring.

Writfold's state, read from `main`:

- A stop rule judges every stop. The table in `docs/guide/hooks.md` says
  what each requirement gets with no run: `step.met` and `step.settled`
  are unmet, `gates.met` and `gate:<id>` are unknown. That is right ("no
  run is not a pass"), and it means a blocking stop rule on those words
  blocks a session that did nothing.
- The way out today is to weaken the requirement, or not to write the
  rule. Both are how the field flow ended up with advice in place of
  checks.
- `checkpoint.fresh` already reads "the ledger holds no effect". It is the
  one requirement with an "if" in it, and the "if" is fixed.
- The ledger is written after a call, and only for a call that completed
  (`PostToolUse`). A shell call that exits non-zero after doing half its
  work, a call the operator interrupts, and a call whose post-call hook
  was killed leave no line.

The last point decides the design. A requirement is met by a result: a
failed load must meet nothing, which is why `saw:` reads lines written
after a call. A scope is the other direction. It brings an obligation in,
so the careful reading is the attempt: a call that was let through may
have made its effect whether or not anything was reported afterwards.

## Proof obligations

**Kernel.** In `crates/writfold-core/src/guard/require.rs`, beside
`saw_fact`:

```rust
pub enum Whose { Within, Outside, Untold }
pub enum Scoped { Takes, Apart, Doubt }
pub fn stop_scope(ledger: Ledger, lines: &[(Whose, Scoped)]) -> Fact
pub fn in_stop_scope(keyed: bool, scope: Fact) -> bool
```

`Whose` says whether a line's actor is the stopping actor or one it
started (`Within`), another actor (`Outside`), or an actor whose place the
host did not tell (`Untold`). `Scoped` is the answer the line carries for
this rule: its scope took the call, it did not, or the line does not
answer (see Design). `stop_scope` is `account::search(whole, found)`:
`found` when some line is `Within` and `Takes`; `whole` when the ledger is
`Ledger::Whole` and no line is a doubt (`Within` and `Doubt`, or `Untold`
and not `Apart`). `in_stop_scope` is `true` for a rule without scope keys
and `guard::applies(scope, Fact::Unmet)` otherwise, as
`rulescope::kind::in_kind_scope` is.

**Theorems** (a new `proofs/Calculus/StopScope.lean`, linked from
`proofs/Writfold/Guard.lean`):

- `unscoped_stop_unchanged`: a rule without scope keys is in scope for
  every input, so every decision is today's.
- `stop_scope_doubt_keeps_rule`: a ledger that is not whole, or a line
  that is a doubt, never gives `Unmet`; with `Calculus.doubt_keeps_rule`
  the rule is kept. This covers a torn ledger, no session, a binding that
  does not report the kind, and a line written before the rule had its
  present keys.
- `stop_scope_witness_enough`: one `Within` line that `Takes` brings the
  rule in whatever else the ledger holds (`Calculus.search_yes_iff`).
- `left_out_needs_whole`: the rule is left out only when the ledger was
  read whole and every `Within` or `Untold` line answered `Apart`
  (`Calculus.absence_needs_whole`).
- `scoped_stop_only_narrows`: for every input, the stop's joined decision
  with the scope keys is the decision without them, or the decision with
  the rule removed. A scope key never turns a quiet stop into a block.
- `stop_scope_by_subtree`: adding or removing `Outside` lines does not
  change the fact. Another actor's call neither brings the rule in nor
  leaves it out.
- `left_out_changes_no_other_rule`: a rule left out by its scope spends
  nothing of any `limit` and changes no other rule's decision (over
  `stop_join` and `stop_spend`, as `stop_audit_changes_no_other_rule`).
- `compiled_stop_scope_is_rows`: `flow::row_rule` gives a `[[stop]]` row's
  rule the row's scope keys and no other.

The audit theorems of `proofs/Writfold/StopAudit.lean` and the per-actor
theorems of [a child's start and stop](2026-12-19-child-start-and-stop.md)
apply to a scoped rule that is in scope, unchanged.

**Mutants.** `stop-scope-doubt-drops-rule` (a doubt reads as `Apart`),
`stop-scope-reads-any-actor` (`Outside` reads as `Within`),
`stop-scope-partial-says-none` (a partial ledger reads as whole),
`stop-scope-untold-is-outside`, `flow-stop-row-gains-scope`.

**Model.** `spec/SessionLedger.tla` gains the admission: a line appended
before a call may run. New invariant `LeftOutIsTrue`: the scope fact is
unmet only if no call the scope takes ran in the subtree. Mutants:
`AdmitAfterCall` (the line is written after the answer; a crash between
the two breaks the invariant) and the existing `TornIsWhole`.

**Tested and unproved.** Reading the scope of a call (the reader and
`guard::matched`, as for a `pre-tool-use` rule); writing and reading the
lines; which actor started which; the rule's scope digest; `kb lint`;
`guard status`; the words of a refusal.

**Calculus.** `stop_scope` implements `Calculus.search` (law U); its link
theorem is `stop_scope_implements`. `in_stop_scope` implements
`Calculus.Site.applies`.

**Referent** (law R). "Did" means: a Writfold site let through, or was
told of, a call by that actor that the rule's scope keys take, read when
the call was made. It does not mean the call changed anything. A call that
was let through and then failed still brings the rule in.

**Universe** (law U). The ledger lines of the stopping actor and of the
actors it started, since the session began. A context cut does not end
it: an effect is not undone by a compaction. What is left over is printed:
`guard status` shows how many lines did not answer for the rule.

**Site.** `stop`, and the end of a child's turn; on both hosts. No new
site. The `pre-tool-use` site gains one write and decides nothing new,
with one exception stated under Design.

## Behaviour

```toml
schema = "writfold-guard-rule/1"
id = "settle-what-you-edited"
event = "stop"
kinds = ["write"]
repos = ["*", "!notes"]
require = ["run.current", "step.settled"]
action = "block"
limit = 2
```

| The session, since it began | Today | With this RFC |
|---|---|---|
| answered a question; made no call | blocked | quiet: the rule is left out |
| read files and ran `git log` | blocked | quiet |
| the main agent edited a file in `api` | judged | judged |
| a child of the main agent edited a file in `api` | judged | judged, at the main agent's stop |
| edited a file in `notes` only | blocked | quiet |
| was let through to edit, and the edit failed | blocked | judged: an attempt brings the rule in |
| ledger with a torn line, and no line that takes the rule | blocked | judged: a doubt keeps the rule |
| the rule's scope keys were edited mid-session | blocked | judged until a new session |

The same keys on a flow row:

```toml
[[stop]]
id = "settle"
kinds = ["write"]
paths = ["src/**", "crates/**"]
require = ["step.settled"]
limit = 2
say = "A turn that wrote to source does not end with the current step unsettled."
```

`kb flow show` prints the row as `at the end of a turn that wrote to
src/**, crates/**: the current step settled.`

**Whose calls.** A stop rule is brought in by the calls of the actor whose
stop it is and of the actors that actor started. For the main agent that
is the session. For a child it is the child and its own children, where a
host has them. A sibling's call and the parent's call never bring a
child's rule in. `agents` keeps its meaning from
[a child's start and stop](2026-12-19-child-start-and-stop.md): it says
whose stop the rule judges, not whose calls are read.

**Since when.** Since the session began. Once brought in, a rule is judged
at every later stop of that actor, and its requirement is what makes a
stop quiet again.

**What the reader left.** The two doubts of
[members nobody read](2026-12-19-opaque-members-and-valued-words.md) are
doubts here: a call with a member nobody read, where the stop rule names
commands, and a flag written with a value, each answer `Doubt`.

**`guard status`** shows a scoped stop rule in one of three ways:

```text
stop settle-what-you-edited  not-in-scope  no write outside notes by this session (ledger whole, 23 lines)
stop settle-what-you-edited  would-block   brought in by: write (Edit) in api, by builder
stop settle-what-you-edited  would-block   kept on a doubt: 4 lines do not answer for this rule
```

A refusal at the stop names what brought the rule in, after the rule's
reason: `brought in by: write (Edit) in api, by builder`.

**`kb lint`** reads the eight keys on a stop rule and a `[[stop]]` row with
the checks they have on a `pre-tool-use` rule (`paths` needs `kinds` or
`tools`; `command_has` needs `commands`). Nothing else changes.

**The guard log.** The first time a scoped stop rule is brought in during a
session it gets the `matched` entry of the
[census RFC](2026-12-19-site-census.md), so a scoped stop rule that
nothing ever brought in is flagged `!unmatched` like any other.

**What an existing setup can notice.** Nothing, until a stop rule gains a
scope key. Then the ledger is written in that KB, as it is where a rule
requires `saw:`.

## An obligation carried from an earlier turn

Amended 22 December 2026 (#916), under the owner's standing approval.

An obligation an effect brought in does not lapse because a turn ended
("Alternatives", below). That stays. Its cost in the native harness was
not foreseen. In a session of 22 December 2026 a stop rule was owed and
the operator had told the model not to meet it. Every later turn was then
refused at its end, continued, refused, continued and ended unsettled:
three requests of about 40,000 input tokens each for a turn that read one
file, with the same answer and the same refusal on the screen three times.

The continuation after a refused stop exists so that the model can meet
what is owed. A model that was given that chance in an earlier turn, and
has done nothing since that brings a rule in, is not helped by two more.

**Decision.** At the end of a turn, an obligation is *carried* when the
agent's previous turn ended unsettled owing it, by the same rule, brought
in by the same ledger entries, and this turn added no entry that brings
the rule in. A stop that is refused only for carried obligations ends the
turn at once as unsettled. The model is told once, as a note with its next
request (`still owed: …`), and the status keeps `owes:`. An obligation
that is not carried is refused and continued as before, up to the bound.

**Proved first**, in the turn kernel beside `stop_bounded`, before the
engine changes:

- `carried_ends_unsettled`: a stop refused only for carried obligations
  ends the turn `Unsettled` and asks for no request.
- `carried_never_settles`: such a turn never ends `Settled`, so carrying
  is no way round a rule.
- `fresh_keeps_its_bound`: with one obligation that is not carried, the
  turn continues as it does today, at most `STOP_LIMIT` times.
- Mutants: a fresh obligation read as carried; a carried one that settles.

**Under Claude Code hooks.** Core counts a stop's blocks per actor (#709).
That count starts again with each turn: it is read only when the hook
input says `stop_hook_active`, which the first stop of a turn does not. So
the same decision applies there, with less at stake (one more request a
turn under the default limit) (#932).

The hook marks no end of a turn, so the end is read from what the stop does
(23 December 2026): a stop that blocks continues the turn, and one that lets
it end is its end. What an enforced rule then still owes is kept per actor in
the session draft; a turn that ends owing nothing forgets. A later stop that
owes only that blocks for none of it (`block_again` with `carried`:
`carried_not_blocked`; `carried_still_reported`), and the model is told once,
as context. One difference from the harness: a turn the operator interrupts
asks no stop site, so what was kept stays.

**What tells one obligation from another.** The rule's ID and the calls
that brought it in, all of them, from the ledger. It is known only for a
rule with scope keys whose ledger was read without a doubt. A rule without
scope keys, or one kept on a doubt, is never carried: it is refused and
continued up to the bound, as before. Only the turn just before counts; a
turn that ends in any other way than unsettled forgets.

**On the screen.** A repeat is one row, `✗ still owed: … (rule)`, not the
whole refusal again. A stop's refusal is laid out in the four parts a
call's refusal has, and the rule's file is printed relative to the work
tree.

## Design

**One reading, at the call.** Where a scoped stop rule is in view, the
`pre-tool-use` site reads each such rule's scope for the call it is
judging, with the code that scopes a `pre-tool-use` rule, and appends one
line to the session's ledger before it answers, unless its answer is a
denial:

```json
{"schema":"writfold-session-event/1","event":"admit","at":"…","session":"…",
 "actor":"a1f3","actor_type":"builder","started_by":"main","call":"toolu_01…",
 "kind":"file.write","tool":"Edit","repo":"api","guards":"/home/u/src/api/.writfold/guards",
 "stop_scope":{"settle-what-you-edited":["3fa9c1d2e4b07a61","takes"],
               "notes-saved":["77b0e4aa09c15d2e","apart"]},"via":"hook:claude-code"}
```

The line holds no command text and no path. The `post-tool-use` site puts
the same `stop_scope` and `guards` keys on the line it already writes, so
a tool the host's `PreToolUse` matcher does not show still answers. A
denied call leaves no line: the host does not run it.

**Which lines answer.** For a rule with scope digest `D` (the SHA-256 of
its scope keys in canonical form, 16 hex digits):

| The line | Answer |
|---|---|
| names the rule with digest `D` | what it says: `takes`, `apart` or `doubt` |
| was written where the rule's directory was not in view | `Apart`: a rule in a repository judges only calls under it, before a call or at a stop |
| was written with the rule's directory in view and does not name the rule at `D` | `Doubt`: it is older than the rule's present keys |
| has no `stop_scope` at all | `Doubt` |

**A ledger that is whole.** `Ledger::Whole` needs every line read, as
today, and one more check: the session's marks
([census](2026-12-19-site-census.md)) hold no call that was let through
and has no `admit` line. Marks and no line means calls ran before the
ledger was being written, and the ledger is `Partial`.

**The one new undecided case.** An `admit` line that cannot be written
makes the call undecided, so a closed posture asks or denies. Under
`open` the call passes, as every undecided call does there, and the
failure is said on stderr.

**The stop.** `guard::stop::blocks` asks `in_stop_scope` for each rule
before it judges the rule's requirements. A rule left out is not judged,
not logged as evaluated, and spends nothing.

**Other readers of the ledger.** `saw:` and `checkpoint.fresh` read
`post-tool` lines only, as today. An `admit` line meets nothing.

**Another harness.** `guard check` with `--session` writes the `admit`
line for a call it lets through, and `guard record` writes the keys on its
line. `guard check --event stop` reads them.

**The native harness.** The harness journals a call before it dispatches
it (`spec/HarnessJournal.tla`), and it knows which actor started which.
Its admission is that journal entry; it asks `stop_scope` over the same
answers at the end of a turn and of a child's turn.

**Cost.** One ledger append per judged call, only where a scoped stop rule
is in view; the scope read reuses what the site already parsed. At the
stop, one more read of the marks file.

## Compatibility and reversibility

Nothing is kept for compatibility. A ledger written before this change
has lines without `stop_scope`; they are doubts, so a scoped rule behaves
as an unscoped one until the next session. A binary without the keys
refuses the rule file, which is skipped and reported, or makes the site
undecided when the rule is required. Removing the scope keys from a rule
restores today's behaviour for it.

## Alternatives

- **Read the scope at the stop, from the lines the ledger already
  holds.** The first sketch in the issue. A line's command is cut at 200
  characters, and it holds no working directory and no repository, so
  `repos` and `paths` could not be read for a shell call without storing
  more of the command. It would also be a second reader of the same
  command, to be kept equal to the first by hand.
- **Read only lines written after a call.** Declined, for the reason under
  Motivation: the host reports a completed call and nothing for an
  interrupted one, and a shell call that fails has often done part of its
  work.
- **Cancel an admission when the host reports the call failed.** Not
  proposed. It is exact for the host's own edit tools and wrong for a
  shell or a remote tool, and it needs call ids matched across three
  events. A false block here costs at most `limit` continuations. Reopens
  with a count of such blocks from the guard log.
- **The stopping actor's own calls only.** The issue's first statement,
  with a theorem `stop_scope_by_actor`. Changed here to the actor and the
  actors it started. With own calls only, a main agent that delegates
  every edit ends quietly under a rule meant for edits, and the way to
  compensate is a second rule that lists agent types by name. That list is
  what decayed in the field. The theorem keeps its content as
  `stop_scope_by_subtree`, and the mutant keeps its name.
- **A `scope_by` key** (`actor` or `session`). Not needed once the reading
  is the subtree: nobody has asked for a rule that a child's write must
  not bring in.
- **Since the last turn, or a `scope_since` key.** Declined. The ledger
  holds no turn boundary. An obligation an effect brought in does not
  lapse because a turn ended; the requirement being met ends it.
- **Start with `kinds`, `tools` and `repos` only.** Not needed: reusing
  the matcher at the call gives every key at the same cost.
- **Scope inferred from the requirement** (a rule on `gates.met` judges
  only a session that wrote). Declined: which effect owes a requirement is
  the author's to say, in the rule file.
- **A condition on a loaded skill, on the words of a prompt or reply, or
  on a count of calls.** Not proposed, as in the issue and the
  [flows RFC](2026-12-19-flows.md). A count is a threshold someone tunes;
  an effect either happened or did not.

## Evidence and tests

Kernel property tests against the model. The TLA+ model with its two
mutants. Hook tests, each with the fake harness:

- a session with no call ends quietly under a scoped blocking rule;
- an edit in a listed repository brings the rule in, and an edit in an
  excluded one does not;
- a child's edit brings in the main agent's rule and the child's own
  (`agents`), and not a sibling's;
- a call let through with no post-call event brings the rule in;
- a torn ledger, a ledger with marks and no lines, and a rule whose scope
  keys changed mid-session each keep the rule;
- a rule left out spends nothing of another rule's `limit`.

`guard status` goldens for the three lines above. Lint tests for the keys
on a stop rule and a stop row. One row in the two-host fixture. The guide's
table of what each requirement gets with no run gains one sentence: a
scope key, not a missing `run.current`, is how a rule is kept away from a
session that did nothing.

## Rollout

1. Laws and the model:
   [#764](https://github.com/writfold-dev/writfold/issues/764).
2. Core under Claude Code, lint, `guard status`, the flow row and the
   guide: [#754](https://github.com/writfold-dev/writfold/issues/754).
   After the reader of
   [#714](https://github.com/writfold-dev/writfold/issues/714), the
   subagent sites of
   [#720](https://github.com/writfold-dev/writfold/issues/720), the flow
   rows of [#721](https://github.com/writfold-dev/writfold/issues/721)
   and the marks of
   [#716](https://github.com/writfold-dev/writfold/issues/716) with their
   call ids ([#765](https://github.com/writfold-dev/writfold/issues/765)).
3. The harness and the fixture row:
   [#767](https://github.com/writfold-dev/writfold/issues/767).

## Unresolved questions

None for the owner.

## Decision log

- 2026-12-19: Drafted from
  [#754](https://github.com/writfold-dev/writfold/issues/754) after
  reading `guard/stop.rs`, `guard/ledger.rs`, `guard/require.rs` and the
  plugin's registrations on `main`. Two changes from the issue's sketch,
  each argued under Alternatives: the scope is read at the call and
  written when the call is let through, not read back from stored
  commands; and a rule is brought in by the stopping actor and the actors
  it started, not by its own calls only. Accepted under the owner's
  standing policy (blanket approval of the closure programme, 19 December
  2026). Nothing is implemented.
- 2026-12-20: Laws step ([#764](https://github.com/writfold-dev/writfold/issues/764)).
  The kernel is in `crates/writfold-core/src/guard/stopscope.rs`, not in
  `require.rs`, which would have passed the 400-line module limit: the
  same `Whose`, `Scoped`, `stop_scope` and `in_stop_scope`. A `Untold`
  line that does not say `Apart` is a doubt, as the RFC gives it. The model
  `spec/SessionLedger.tla` gained `pending` (calls a written line, torn or
  whole, lets run), `ran`, the admission, `LeftOutIsTrue` and the mutant
  `AdmitAfterCall`. The theorem `compiled_stop_scope_is_rows` waits for the
  flows laws ([#710](https://github.com/writfold-dev/writfold/issues/710)) to be on `main`.
- 2026-12-20: Core under Claude Code ([#754](https://github.com/writfold-dev/writfold/issues/754)).
  Built: the scope keys on a stop rule and a `[[stop]]` row, the `admit`
  line (also by `guard check --session`), the keys on the post-call line
  and on shell-written file lines, the stop reading them through
  `stopscope`, `guard status` and `guard log`, `kb flow show`, the guide.
  Decisions: an `admit` line holds no path, so the `covered` reading of
  [#797](https://github.com/writfold-dev/writfold/issues/797) stays on
  post-call lines and the ledger byte length; a post-call line of the same
  call ID supersedes its `admit` line; a shell call answers `doubt` at
  admission for a rule a written file could bring in, until its end report
  or the files found in the tree answer. Not yet: the harness row
  ([#767](https://github.com/writfold-dev/writfold/issues/767)), the model
  mutants' CI wiring.
- 2026-12-20: Harness ([#767](https://github.com/writfold-dev/writfold/issues/767)).
  The native stop site already asks `guard::stop`, so it reads scope through
  the same kernel; what it lacked was the ledger's side. The harness's call
  number is now the event's call ID (`tool_use_id` in the canonical map), so
  `guard::site::decide` writes the `admit` line at a call, and the post-call
  line is stamped with the same answers. One fixture row: a chat turn and an
  edit turn give the same verdict under the hooks and natively.
- 2026-12-22: Amended ([#916](https://github.com/writfold-dev/writfold/issues/916)):
  an obligation carried from an earlier turn ends the turn at once as
  unsettled. Found in a session with a real model; the laws are stated in
  the new section and are not yet proved.
