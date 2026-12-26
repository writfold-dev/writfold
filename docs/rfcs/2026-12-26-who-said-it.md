---
rfc: "2026-12-26-who-said-it"
title: "Who said it: the author of a statement, waiver, skip or adoption is a fact, and no witness is never the operator"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: https://github.com/writfold-dev/writfold/issues/1715
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Who said it

From an outside read of the architecture, tested against v0.6.0-dev.91.7.1.
The read made five recommendations; this RFC answers two of them together,
because they are one question seen from two sides: what the agent may write
into the project's memory, and whose word a written statement is.

## Summary

Three things, in the order they can be built.

1. **The agent writes its memory through its tool.** The harness's `kb`
   tool offers Core's writing verbs (`record`, `cite make`, `propose`,
   `observe`, `deliver prepare`), from one table of Core's verbs that has no
   wildcard. Harness only:
   [#1713](https://github.com/writfold-dev/writfold/issues/1713). Later the
   authority kernel gains two acts, `Record` and `State`, so that a mode, a
   file or a rule can say "ask" about them.
2. **A record that says something carries its author**: `model`, `operator`
   or `unwitnessed`, with the witness that vouches for it. Core's writer
   fills it from what the host vouches for and never from an argument;
   `--by` stays free text and decides nothing.
3. **The author counts.** A waiver or a skip sets an obligation aside; by
   default a model's sets nothing aside. A statement on an attested gate
   meets it; by default a model's counts, unless the gate says whose it
   takes. One law holds all of it together: **no witness is never the
   operator.**

What does not change: `policy::met`, `plan::skipped` and every present law
keep their statements. The standing a reader sees (`waived`, `attested`,
`skipped`) is the one recorded; the new kernel only says whether it counts.

## Motivation

Run on v0.6.0-dev.91.7.1 with a scripted model, in the default mode, in a
project with a failing mechanical gate, an attested gate, no `accept`, and a
blocking stop rule on `run.current`, `gates.met`:

```text
✗ refused at stop by rule stop-needs-gates
  owes  gate review [open]
  next: writfold kb gate attest review --statement TEXT --by WHO --run run-…
● Kb(gate waive unit --reason "flaky, unrelated" --by operator)      complete
● Kb(gate attest review --statement "reviewed, looks right" --by operator)  complete
status: done        (exit 0)
gate unit [waived] mechanical fail exit=1 … !waived
  waived: flaky, unrelated (by operator in session 541c79d9, …)
```

With a plan, two `plan skip --by operator` end the turn the same way and the
plan reads `complete-with-exceptions`. Nothing was asked: the `gate` and
`plan` verbs are held in every mode.

Each word printed is true. What is wrong is that the model's word reached
the rule, and that the record names an operator who was not there. The
[goal RFC](2026-12-26-a-goal-holds-the-session.md) saw the same thing and
solved it for itself: a statement and a waiver do not count for a goal,
because "the model can file them". That is the right rule in one place. A
stop rule, a push rule, a handoff and a plan's last step need it too, and
each would otherwise restate it.

Whether a real model takes this way is an opinion about models and was not
measured here. It does not need to be: the instructions tell the model that
a refusal names the step that would meet it and to take that step, and the
step named is this one. A policy that holds only while the model declines an
offered step is not a policy.

## Proof obligations

- **Kernel:** `crates/writfold-core/src/author.rs`, pure and extractable.

  ```rust
  pub enum Author { Model, Operator, Unwitnessed }
  pub enum Witness { Harness, Answer, Marker, None }
  /// The author a record gets, from who vouches and nothing else.
  pub fn author(witness: Witness) -> Author   // Answer => Operator; Harness | Marker => Model; None => Unwitnessed
  pub enum Class { Meets, SetsAside }         // attest, cover, posted | waive, skip, set-aside, repin, adopt, withdraw
  pub struct Takes { pub model: bool, pub operator: bool, pub unwitnessed: bool }
  pub fn default_takes(class: Class) -> Takes // Meets: all three; SetsAside: operator, unwitnessed
  pub fn takes(author: Author, takes: &Takes) -> bool
  /// The standing that counts: a statement or a waiver whose author is not
  /// taken falls back to the standing that stood before it.
  pub fn counted(said: Standing, before: Standing, author: Author, takes: &Takes) -> Standing
  /// Whether a recorded skip closes its step.
  pub fn skip_counts(recorded: bool, locked: bool, author: Author, takes: &Takes) -> bool
  ```

  Callers compose it in front of the kernels that exist:
  `policy::met(counted(..), accept)` and
  `plan::skipped(recorded && takes(..), locked)`.

- **Theorems** (law **W**, "who"). They are checked: the draft
  [`Author.lean`](2026-12-26-who-said-it/Author.lean) beside this file
  holds the definitions above with `policy::met` and `plan::skipped`
  restated as they are, and proves each of these with Lean 4.35, core only
  (`sh check.sh lean`; no `sorry`, and no axiom beyond `propext`). When the
  kernel lands it joins `proofs/Calculus/Author.lean` with the link
  theorems `author_implements`, `takes_implements`, `counted_implements`.
  - `no_witness_never_operator`: `author w = Operator ↔ w = Answer`.
  - `marker_is_a_model`: `author w = Model ↔ w = Marker ∨ w = Harness`.
  - `none_is_unwitnessed`: `author w = Unwitnessed ↔ w = None`.
  - `takes_reads_policy`: `takes` gives the policy's own word for each
    author.
  - `default_model_sets_nothing_aside`,
    `default_model_statement_counts`, and
    `default_keeps_today_for_a_person`: for `Operator` and `Unwitnessed`
    the defaults take both classes, so a statement typed in a shell counts
    as it does today.
  - `untaken_falls_back`: a statement or a waiver whose author is not
    taken gives `before`. `taken_stands`: one that is taken stands as said.
  - `check_unmoved`: a checked standing is returned as it is, whoever ran
    the check.
  - `author_adds_no_pass`: `met (counted s b a t) acc → met s acc ∨ met b acc`.
    Knowing the author never makes something pass that passed neither with
    the word nor without it.
  - `model_waiver_is_owed` and `person_waiver_stands`: the run of the
    Motivation as a law, under the defaults.
  - `untaken_skip_closes_nothing` and `author_closes_no_step`, for
    `skipCounts recorded locked a t = skipped (recorded && takes a t) locked`.
- **Mutants** ([`mutants.py`](2026-12-26-who-said-it/mutants.py)): twelve
  planted mistakes, each refused by Lean at the laws it names and at a
  ground case. Among them: no witness is the operator; a harness's own call
  is the operator; a marker proves nothing; the default takes a model's
  waiver (today's behaviour); the default refuses the unwitnessed; `takes`
  ignores its policy; a waiver that is not taken stands; a statement that is
  not taken becomes a waiver; the author changes what a check said; a skip
  closes its step whoever filed it (today's behaviour); a taken author
  unlocks a locked step.
- **Model** (a sketch, not yet run): `spec/HarnessAsk.tla` gains the variable `author` of a filed
  statement and the invariant `OperatorNeedsAnswer`: a statement filed as the
  operator's belongs to a call whose box was answered yes, by that answer.
  Mutant `AuthorWithoutAnswer` (a held call files as operator). The present
  mutant `ReuseApproval` must still fail: one yes is one statement.
- **Tested and unproved:** the record's reader and writer
  (`writfold_kb::author::Stamp`; round trip, the four pairs that parse, every
  other pair refused), the marker's lookup in the environment, the `kb
  policy` rows, the harness's box.
- **Referent:** `model`, `operator` and `unwitnessed` are about the act of
  filing one record. The resolver is the witness: a typed field of Core's
  request that only a host fills. Never the text of `--by`, never a
  convention such as a user name.
- **Universe:** every record with a `by` in the run. A record that does not
  read is counted and makes the answer unknown, as now (law U).
- **Site:** the decision falls where a standing is judged (`gate status`,
  `gates.met`, `step.met`, `plan advance`, `handoff check`). An author that
  cannot be read is `unwitnessed`, not `operator` and not `model`.

## Behaviour

**The record.** Every record that says something gains

```json
"author": {"kind": "model", "witness": "harness", "session": "541c79d9", "agent": "main", "model": "…"}
```

Only four pairs exist: model with `harness`, model with `marker`, operator
with `answer`, unwitnessed with `none`. A record without the key reads as
model with `marker` when it carries `session`, else as unwitnessed. There is
no `--author` flag.

**What a reader sees.**

```text
gate unit [waived] mechanical fail exit=1 … !waived !not-counted
  waived: flaky, unrelated (by model … in session 541c79d9, …)
  why: a model's waiver sets nothing aside here (the default; waived_from @.writfold/gates/unit.toml to change it)
```

**Policy.** A gate file may say `attested_from` and `waived_from`, lists of
`model`, `operator`, `unwitnessed`; `plans/required.toml` may say
`skipped_from`. Absent, the defaults of `default_takes` hold. `kb policy`
lists each default that lets an unwitnessed word count under `left-open`, in
those words.

**The operator's way in the harness.** When a model sends a waiver, a skip,
a repin or an adoption through the `kb` tool and the policy does not take a
model's, the harness does not refuse flat: it raises one box that shows the
verb, the gate or step and the reason's text, and says what a yes means:
*this becomes your waiver*. A yes files it as the operator's, with the
witness `answer` and that request's number; a no files nothing. The operator
can also type it: `/kb gate waive unit --reason …` is taken for the verbs
that carry an author, and is the operator's. In `open` nothing is asked, as
everywhere in `open`: the statement is filed as the model's and does not
count. With no operator (a headless run) the same.

**What an existing setup can notice.** A gate that reads met today by a
waiver filed inside a session, and a plan step closed by such a skip, read
owed after the update. Before the default changes, one release earlier,
`kb policy` gains the rows that say which:

```text
would-owe gate unit: met by a waiver a model filed @runs/run-…/statements/unit-….json:1
would-owe step change#1/review: closed by a skip filed in a session @runs/…/plan/skip-….json:1
# coverage=complete … would_owe=2
```

## Core, the harness and Claude Code's hooks

| | Native harness | Core under Claude Code's hooks |
|---|---|---|
| A model files a statement | the `kb` tool is the model's hand: witness `harness`, author model | the command line finds the session's marker (`WRITFOLD_SESSION`, exported by the `SessionStart` hook): witness `marker`, author model |
| The operator files one | a yes to the box that showed the text, or a typed `/kb …`: witness `answer`, author operator | a shell of their own, no marker: **unwitnessed**. Never "operator" |
| A model hides the marker | in the sandbox the KB is read-only, so the tool is the only way. With `outside`, and in `open`, the harness sets the marker for every command it starts; a command that drops it is unwitnessed, as under hooks | becomes unwitnessed, not operator. Said in the guide; the second line is a rule |
| A question before it is filed | the box above | a rule on the commands with `action = "ask"`; Claude Code asks, Core does not see the answer, so the author stays model |
| What a strict project gets | `waived_from = ["operator"]` is meetable | not meetable by a person there: they waive in the harness, or the project takes `unwitnessed` and says so in `kb policy` |

1. **The fact and the decision are Core's.** They hold with no harness: a
   KB read on another machine judges the same record the same way. Kernel in
   `writfold-core`, the record in `writfold-kb`, nothing in
   `writfold-domain`.
2. **Only a harness knows** that a key was pressed on a box showing this
   text. It tells Core by one narrow fact, the request's witness, and Core
   refuses `Answer` from a caller that is not a harness's in-process call.
3. **A hook can know** that the command ran inside a session it started. It
   cannot know who typed. The honest word is `unwitnessed`.
4. **A project's own rule:** the `ask` rule on `writfold kb gate attest`,
   `gate waive`, `plan skip`, `plan repin`. It works today on both hosts
   (run: `refused at pre-tool by rule no-self-waiver`) and ships in
   `kb init --example strict`.
5. If another harness used Core tomorrow it would get the guarantee for
   `model` and `unwitnessed` by doing nothing, and would have to build the
   box to produce an `operator`. It could not believe it had one: without
   the witness the kernel does not return it.

**A placement the present code has wrong:** the goal counts no statement
and no waiver by a rule of its own in the harness. With the author in Core
that rule becomes `takes` with `operator` only, and the goal reads Core.
And which of Core's verbs only read is decided in the harness today, with a
wildcard (`apps/writfold-agent/src/tools/kb/reads.rs`); #1713 moves that
table beside `Verb`.

## Cost on the hot paths

Measured with v0.6.0-dev.91.7.1 on a synthetic KB of 20,000 records: a
`pre-tool-use` hook call with no rule under 10 ms, `record decision` 0.3 s.
`gate status` reads each statement file once, and the author is in the
bytes it already parses.

- A hook call: one read of an environment variable when a statement verb
  runs, none otherwise. Budget: a `pre-tool-use` call stays under 10 ms.
- `gate status`, `plan status`, `gates.met`: no file is read that is not
  read now. Budget: within 2% of today on a run with 200 statements.
- `find`, a refresh, a turn's start: untouched.
- Better than now: the goal's own filter goes, and `kb policy`'s new rows
  come from the fold it already makes.

## Design

The stamp is written in the same create-only file as the statement; no
file is rewritten. The proposal queue's tracked claims carry the same
`author`, beside the bytes that name the call and never in a file two
writers can produce (tracked claims are designed in an RFC of their own,
from field experience running many agents on one knowledge base).

The authority's acts: `Record` (a write of a record into the KB) and
`State` (filing a statement about an obligation), both `Within` at every
place, so every mode holds them as `Plan` is held today; a file or a rule
may say `Ask` or `No`. They change `far` and so ride a proof run.

## Compatibility and reversibility

No old binary is owed anything. An old binary reads a new record and
ignores `author`. A new binary reads an old record as above. One command,
`kb policy`, tells an existing KB what will change; nothing is rewritten,
and no record is relabelled. To revert the default a project writes
`waived_from = ["model", "operator", "unwitnessed"]`.

## Alternatives

- **Leave it to `accept = ["satisfied"]` and `unskippable`.** They close the
  gate to everyone, the operator too. The gap is who, not whether.
- **A list of names a model may not use in `--by`.** No name is the model's
  to give.
- **Signed statements.** Under Claude Code the agent runs as the operator
  with the operator's keys; a signature would prove the account, not the
  person.
- **Refuse the unwitnessed by default.** It leaves no way to waive under
  Claude Code. Left open, and listed as left open.

## Evidence and tests

The run above as a scripted test: the waiver is recorded as the model's,
the stop stays refused, the box's yes makes it count. The two-host fixture
for the marker. Property tests of the kernel against its laws before the
Lean proofs. `kb policy` golden rows.

## Rollout

1. #1713 and #1714, harness only, v0.6.0-dev.91.7.4.
2. The kernel with its laws, mutants and the model's invariant, called by
   nothing: placed at the curation.
3. The record's `author` and `kb policy`'s `would-owe` rows; nothing counts
   differently yet.
4. The default, the box, `/kb` for statements, the goal reading Core, the
   guides. Proposed: steps 3 and 4 as a release of their own, placed at the
   curation, since a goal and this fact are about the same word.
5. `Record` and `State` in the authority, with its next pass.

## Unresolved questions

1. **Owner:** `repin`, `adopt`, `set-aside` and `withdraw` follow the
   set-aside default with no key of their own. Default: yes, until a
   project asks for one.
2. **Owner:** should `open` raise the box for a set-aside? Default: no;
   `open` asks nothing, and the statement does not count.

## Decision log

- 2026-12-26: The laws are checked by Lean beside this file, with twelve
  mutants; the model's invariant is still a sketch.
- 2026-12-26: Drafted. Rulings so far: the first slices are built now
  (#1713, #1714); the default is that a model's waiver and skip set nothing
  aside and its statement on an attested gate counts unless the gate says
  whose it takes; the kernel is placed at the curation and the wiring is a
  release of its own.
- 2026-12-26: No release is promised for the kernel: all studies come back
  first, and one curation places it.
- 2026-12-26: Accepted by the owner. A second reading of the law comes before
  its kernel is built.
