---
rfc: "2026-12-26-a-goal-holds-the-session"
title: "A goal holds the session: the operator's stated end, one allowance for all its turns, and a session that works, waits or says why it stands"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/460"
milestone: "v0.6.0-dev.92"
supersedes: []
superseded_by: []
blocked_on:
  - "owner: the questions under Unresolved questions"
---

# RFC: A goal holds the session

A draft, for [#460](https://github.com/writfold-dev/writfold/issues/460).
Design only: the laws and the model beside this file check alone and are
called by nothing. Every question has a default here.

## Summary

An operator states an end that can be checked. Today nothing holds the
session to it: a turn ends when the model answers, the stop site passes
because no rule of the project says anything, and the session stands
idle with the end not reached.

A **goal** is that end, held by the session:

- **It is the operator's word.** `/goal gate:unit` shows one box with the
  end, the check and the bound; the operator's approval opens it. A model,
  a child, a tool's output, mail and a project's file cannot open, change
  or end one.
- **It is one more requirement at the stop site, and nothing else to the
  authority.** While it is open and its check has no pass, the main
  agent's answer does not settle the turn: the turn continues as it does
  past a blocking stop rule, by the one stop rule there is. The goal can
  turn a pass into a refusal and never the other way. It grants nothing,
  approves nothing and reads no mode.
- **One allowance of model requests for the whole goal.** Every turn under
  it draws on the same number, whoever started the turn. A prompt, a wake
  and a refused stop do not start the count again. Only the operator adds
  to it.
- **The goal starts no turn.** A turn starts by the operator's prompt or
  by the wake of a marked background task
  ([#989](https://github.com/writfold-dev/writfold/issues/989)), as
  without a goal. The goal only forbids a wake at zero and after its end.
- **It is reached by a receipt, never by a claim.** The check is a gate.
  Core says that it is met, on a receipt filed after the approval. What
  the model says about the end changes nothing. The operator may also say
  that it is reached, or drop it.
- **A session with an open goal is never `idle`.** It is `working`,
  `asking`, `waiting` (a marked task runs and its end will start a turn)
  or `held` with the reason: the allowance is spent, the model ended
  early as often as the stop's bound allows, the operator stopped it, the
  last request failed, the session was opened again.

It reuses the stop site, the stop's bound (`Calculus.Turn.stop_bounded`),
gates and their receipts, the budget kernel and the task kernel's wake. It
adds no plan, no step, no scheduler, no timer and no second stop rule.

**The smallest first step, before v0.6.0-dev.92** (step 0 below): the
operator's `/goal gate:<id>` adds that one requirement to the stop site
for this session, with the parts that are proved today. No kernel
changes, so it needs no proof run. It does not yet share one allowance
across turns and nothing wakes.

## Motivation

From field experience with v0.6.0-dev.91.x, in one long session of real
work:

- The model worked for a small part of the time the session was open.
  Most turns ended by the model's own answer: that it awaited an outside
  job, an answer to a side question while the stated work was open, or a
  statement that the end was not reached yet, after two and three
  requests with a full allowance left.
- One turn ended at the allowance of requests, with nothing said that
  told the operator so, and the session stood for hours.
- The stop site was consulted at every one of these ends and passed each
  time. No rule of the project named the end, and what an operator types
  in a prompt is not a rule.

What exists covers parts: the bounded stop holds one turn to a rule of
the project; [#1581](https://github.com/writfold-dev/writfold/issues/1581)
says and sets a turn's allowance; background tasks
([#951](https://github.com/writfold-dev/writfold/issues/951),
[#989](https://github.com/writfold-dev/writfold/issues/989)) wait for an
outside job and wake the agent, a counted number of times;
[#950](https://github.com/writfold-dev/writfold/issues/950) and
[#1589](https://github.com/writfold-dev/writfold/issues/1589) say the
word and ring. None of them says "go on until this is reached", for this
session only, by the operator's word.

## Behaviour

### Stating a goal

```
/goal gate:unit                       the gate `unit` passes on this tree
/goal gates                           every gate the run owes passes
/goal gate:unit 500                   with an allowance of 500 requests
/goal gate:unit -- the Windows build is fixed
```

The box, before anything is opened:

```
Goal
  end     the Windows build is fixed
  check   gate:unit            kb gate run unit
  bound   300 model requests, for every turn until it is reached
  It is reached when the check passes after now. It changes nothing
  that is asked or refused.

  Enter  approve      r  another number      Esc  no goal
```

- The check is a requirement word that exists: `gate:<id>` or `gates.met`
  (`REQUIREMENTS`, `guard/rules.rs`). A gate is run through `kb gate run`
  and leaves a receipt. A command typed here is not a check yet; the
  recipe of [#1590](https://github.com/writfold-dev/writfold/issues/1590)
  makes a gate of a command (see Later).
- The words after `--` are the operator's sentence. They are shown to the
  operator and given to the model as a note. They decide nothing.
- The bound is `[goal] requests` of the operator's own file (300 unless
  set), or the number typed.
- A check that is already met is said in the box (`already passed at
  14:02; it must pass again after now`).
- One goal at a time. `/goal` on an open goal shows it; a new one is
  stated after the open one is ended.
- Approving it with no turn running starts a turn, as a prompt does.
  Approving it while a turn runs holds that turn from then on.

Other words: `/goal` (show), `/goal more N` (add requests; with no turn
running this starts one), `/goal done` (the operator says that it is
reached), `/goal end` (dropped).

Only these entrances open or change a goal, and each is the operator's:
the prompt line of an attended session, and later the operator's own
command line (`--goal`). A line of a project's file, an instruction file,
a tool's result, a child's message and mail are never read for one.

### What the model is told

At the approval, one note with the source `goal`: the sentence, the
check, how it is run, the allowance, and that an outside job is waited
for with a watching command whose end wakes the agent. At each refused
end, the stop site's note as today (`source: stop`), naming what is owed:

```
the goal is open: gate:unit has no pass since it was set
next: kb gate run unit; to wait for an outside job, run the watching
command with "background": true, "wake": true and end the turn
```

The note is data to the model. Nothing it answers changes the goal.

### While it is open

| What happens | What the goal does |
|---|---|
| The main agent ends its turn; the check has no fresh pass; no marked task runs; no question is open | The stop is refused: the turn continues, the refusal counted by the turn's `blocked` as for any blocking stop rule |
| The same, and the stop's bound is spent | The turn ends `Unsettled`, as today. The session is `held: ended early` |
| The main agent ends its turn; a marked task of its own runs | The goal owes nothing: the turn settles, the session is `waiting`. The model is not made to spend requests on waiting |
| The main agent ends its turn with a question to the operator that does not hold the turn ([#1299](https://github.com/writfold-dev/writfold/issues/1299)) | The goal owes nothing: the session is `asking` |
| The stop site's own rules refuse or ask | Unchanged. The goal never turns that into a pass |
| The check has a pass filed after the approval | The goal ends `reached` at that stop; the turn settles if the site's rules pass |
| A child ends its turn | Nothing. A goal is owed by the main agent's stop only |

The stop's bound under a goal is `[goal] stops` of the operator's own
file (8 unless set, 32 at most), passed as the `limit` of
`native::turn::step`, which is proved for any limit. It exists beside the
allowance so that a model that only repeats that it is done ends the turn
after eight requests and not after three hundred.

### One allowance

While a goal is open, the root of every turn of the main agent starts
with what the goal has left, and the goal keeps what the turn's root has
left when it ends. Children's shares are reserved from the root and
refunded once, as today (`Calculus.Budget`), so they are inside it.

| | With no goal | Under a goal |
|---|---|---|
| The operator's prompt, a message typed into a turn | The turn's allowance, anew ([#1581](https://github.com/writfold-dev/writfold/issues/1581)) | What the goal has left. Not anew |
| A wake | The turn's allowance; counted against `[tasks] wakes` | What the goal has left; not started at zero. The count of `[tasks] wakes` stands still: the allowance is the bound, and it is the stronger one |
| A refused stop | The same turn goes on | The same turn goes on |
| More | `/requests` of #1581 | `/goal more N`, by the operator |

Each request is written to the journal, synced, before it leaves, with
what the goal has left after it. After a crash the count errs only
toward spent: a request that was written and never sent is counted.

At zero the turn ends with the notice of #1581 (`out of requests`, not an
answer), nothing is started, and the session is `held: allowance`.

### What starts a turn

Three things, as without a goal:

1. The operator: a prompt, the approval of a goal at idle, `/goal more`
   at idle.
2. The task kernel: the end of a marked task of the main agent, when the
   last turn ended by itself, the session is attended and waking is on
   (`Calculus.Task`). The goal adds two conditions: the goal has requests
   left, and no goal has ended since the operator's last prompt.
3. Inside a turn, the continuation past a refused stop.

The goal starts nothing. Why this cannot loop: a turn that the host
starts makes a request before it can do anything, a turn at zero is not
started, no turn adds to the allowance, and only the operator's word
does. So the number of requests made under a goal, over all its turns and
children, is at most what the operator granted, and so is the number of
turns the host started.

### What the operator sees

The five words of #950, with the goal on the status line beside them:

```
working · goal gate:unit · 212 of 300 left
waiting · goal gate:unit · 212 left · task 3: gh run watch
held: allowance · goal gate:unit · 0 of 300 left · /goal more N
held: ended early · goal gate:unit · unit: failing · 240 left
held: stopped · goal gate:unit · 240 left
```

| Reason | When |
|---|---|
| `allowance` | The goal has no request left |
| `ended early` | The stop's bound was spent with the goal open |
| `stopped` | The operator stopped the last turn |
| `failed` | The last request failed for good (`Calculus.Retry`): a provider's limit, a refused sign-in |
| `declined` | The prompt site refused the turn |
| `withheld` | A result could not be recorded |
| `resumed` | The session was opened again and nothing has run since |
| `unwoken` | What was waited for is over and no wake followed (waking is off, or nobody is there) |

With a goal open the word is never `idle`. A session that turns `held`
or `asking` rings and names itself as #1589 says. The list of sessions
shows the same word for a session that is not running.

### How it ends

| How | By | What follows |
|---|---|---|
| `reached` | The host, at a stop, on Core's fact that the check is met on receipts filed after the approval | The line names the receipt. Nothing is started by the host until the operator's next prompt |
| `said` | The operator: `/goal done` | The same |
| `dropped` | The operator: `/goal end` | The same |

A running turn goes on as a plain turn when the operator ends the goal
in the middle of it. A marked task that still runs is the session's and
goes on; its end is told with the operator's next prompt and starts
nothing before it. An allowance that is spent does not end the goal: the
goal is `held` and `/goal more N` takes it up.

### How it meets the rest

| | |
|---|---|
| **A side question** | It is a prompt. The model answers it; at the turn's end the stop site owes the goal, the turn continues, and the next request is about the goal again. It spends from the goal's allowance |
| **A woken task** | The wake's turn draws on the goal's allowance, is not started at zero or after the goal's end, and acts under the answers the operator gave (the task amendment, part 6). A wake and the operator's prompt in one moment: the prompt wins, and the task's end is told with it (`spec/HarnessTask.tla`) |
| **The operator's stop (Esc)** | The turn ends `Interrupted`. Nothing is started by the host after it (`no_wake_after_stop`). The goal stays open and `held: stopped`; the next prompt takes it up, `/goal end` drops it |
| **A cut of the context** | A goal makes turns long. [#1588](https://github.com/writfold-dev/writfold/issues/1588) cuts inside a turn; its summary is a request and is charged. The goal is not in the context: it is the session's state, and its note is one of the rows put back after any cut |
| **A resume** | Starts nothing (`held: resumed`). The goal, its allowance and its approval time are read from the journal. Tasks do not outlive the process, so nothing is waited for |
| **A change of mode** | The goal holds no mode and no answer. Every call of every turn is decided by the authority under the mode as it stands then. A turn the host starts can do what the same turn could do if the operator had started it, and nothing else; what must be asked waits as `asking` |
| **An uncertain call** | A call cut off by a stop or a crash is told as uncertain with the next prompt, as today. No turn is started to look at it and nothing is tried again by the host |
| **A request that fails** | The retry kernel decides. A failure for good ends the turn; nothing is started after a failed turn; the session is `held: failed` |
| **A child** | Never sees a goal and cannot set one. Its requests are the root's |
| **Claude Code's hooks** | Nothing changes. A goal is the native harness's; under the hooks the recipe of #1590 is the way |
| **No goal** | Requests, the journal and every decision are byte-equal to today's |

## What a goal is made of

| Need | The part that exists | What is added |
|---|---|---|
| Refuse an end | The stop site (`core_policy::stop`, `guard::stop_told`), `Verdict::deny` released as a note | One requirement of the session beside the rules' |
| Bound the refusals | `native::turn::step(turn, input, limit)`, `stop_bounded` | The `limit` is the goal's number while one is open |
| Say that the end is reached | Gates, `kb gate run`, receipts; the requirement words `gate:<id>`, `gates.met` | The consult names a moment: only receipts filed after it count |
| Bound the work | `native::budget` (`root`, `spend`, reserve and refund) | The root's fuel is the goal's remainder, and it is kept at the turn's end |
| Start a turn with nobody typing | `native::task::wakes` | One more condition: `goal::may_start` |
| Say why it stands | The five words of #950 | The reason of `held` |
| Rounds of a plan | `plan again`, `plan advance` (the loops RFC) | Nothing. A goal is not a plan and does not step one. A model under a goal may use them as in any turn |

A goal is not written into the project's policy, the KB or a plan. It is
a line of the session's journal.

## Proof obligations

### Kernel: `crates/writfold-core/src/native/goal.rs`

Total functions over closed types, every case written out. The draft is
[`Goal.lean`](2026-12-26-a-goal-holds-the-session/Goal.lean), core Lean
only; it becomes `proofs/Calculus/Goal.lean` over the Rust.

```
step(state, who, event) -> state       who sets, adds, ends; what the host may do
fuel(state, turn) -> requests          what a turn's root starts with
owes(state, evidence, waiting) -> bool whether the goal refuses an end
stop(site, owed) -> decision           the stop site's answer with the goal's word
stops(state, plain, goal) -> limit     the bound of the one stop rule
may_start(state) -> bool               what the goal says of a host-started turn
said(goal, running, asking, wakes, last) -> word
```

| Law | Says | Assumes |
|---|---|---|
| `opened_by_operator` | A goal comes to be open only by the operator's `set`, with an allowance above zero | `who` is the entrance an event came through |
| `others_change_nothing` | A model, a child and a file change nothing, whatever they send | the same |
| `claim_changes_nothing` | The model's claim that the end is reached changes nothing | |
| `host_keeps_the_terms` | The host never changes the check or the grant, and what is left only falls | |
| `reached_needs_receipt` | `reached` only by the host, from open, on evidence that is met and fresh | `Evidence` is Core's answer; `fresh` is read from the receipts' own record |
| `word_ends_by_operator` | `said` and `dropped` only by the operator | |
| `allowance_grows_by_operator` | What is left grows only by the operator | |
| `ended_until_operator` | An ended goal stays ended until the operator acts | |
| `no_goal_fuel_as_today`, `goal_fuel_is_left` | A turn's fuel is its own with no goal, and the goal's remainder under one | |
| `turns_conserve`, `spent_within_left`, `none_at_zero` | Over any number of turns with no word of the operator between, requests made plus requests left are what the goal had; none at zero | every request is charged to the root (`Calculus.Budget.spent_never_requests`) |
| `goal_only_refuses` | The stop passes only if the site passed and the goal owes nothing | |
| `no_goal_same_stop`, `no_goal_stop_bound_as_today`, `no_goal_same_wake` | With no goal, the stop's answer, its bound and the wake are today's | |
| `goal_sets_stop_bound` | Under a goal the stop's bound is the goal's number | |
| `open_unreached_never_settles` | Open, not reached, nothing waited for: no turn settles | |
| `waiting_is_not_owed`, `settles_only_reached_or_waiting` | A turn settles under an open goal only when it waits, or together with the goal's end on a receipt | `waiting` is true only for a marked task of the main agent or an open question |
| `goal_starts_nothing`, `no_start_at_zero`, `no_start_after_end`, `prompt_clears_the_end` | A host-started turn needs the task kernel's yes; none at zero; none after the end until the operator's prompt | |
| `open_never_idle`, `stopped_says_why`, `spent_says_allowance`, `waiting_can_start` | The word under an open goal is never `idle`; standing still has a reason; at zero it is the allowance; `waiting` is said only when the end of what is waited for can start a turn | |

`Calculus.Turn.stop_bounded` is used as it is, over the limit `stops`
gives. The limit is read at each stop, so a turn in which a goal is
opened or ended continues at most the larger of the two numbers.

### Model: `spec/HarnessGoal.tla`

The draft is
[`HarnessGoal.tla`](2026-12-26-a-goal-holds-the-session/HarnessGoal.tla):
one main agent, one goal, one marked task, one check whose outcome the
world and the model's work change; the operator sets, adds, ends, prompts
and stops at any moment; a request may fail; the process may crash and be
opened again.

| Property | Says | Mutant that breaks it |
|---|---|---|
| `GoalByOperator` | An open goal was set by the operator | `GoalByModel` |
| `ReachedNeedsReceipt` | `reached` rests on a pass filed after the approval | `ClaimMeets`, `StaleMeets` |
| `WithinAllowance` | Requests made under a goal never exceed what was granted | `ResetOnWake`, `ResetOnPrompt` |
| `OneAllowance` | A turn under a goal has what the goal has left | `OwnFuel` |
| `NoneAtZero` | No request and no host-started turn at zero | `WakeAtZero` |
| `NoSettleWhileOwed` | No turn settles with the goal open and nothing waited for | `SettleOwing` |
| `QuietAfterEnd` | The host starts nothing after the goal's end, until the operator's prompt | `WakeAfterEnd` |
| `QuietAfterStop` | Nor after the operator's stop or a failure | `WakeAfterStop` |
| `ResumeStartsNothing` | Nor at a resume | `ResumeStarts` |
| `SaidIsTrue` | What the engine holds of the last turn's end is how it ended | `SilentEnd` |
| `HeldSaysWhy` | A goal that stands still has a reason | `SetStartsNothing` |
| `HeldIsQuiet` | A session that says `held` is not about to be started by the host | `WakeAtZero` |
| `Live` (liveness) | An open goal leads to: reached or ended, or the process gone, or standing still as `held` | `FreeRequests` |

`Live` holds under weak fairness of the model's steps, the host's steps
and a task's end: a request is answered or fails, and a task ends (it has
its own limit of hours). The operator, the world and a crash need not
act. With `HeldSaysWhy`, `SaidIsTrue` and `HeldIsQuiet` it is the
sentence asked for: a goal that is not reached is worked on or waited
for, or a true reason to stand is said.

Three probes show that the states of interest are reached: a goal ends
on a fresh receipt, a goal stands held at zero, a goal waits for a task.

### By construction, or by a wiring test only

- **The authority never sees the goal.** `decide` takes no goal and the
  goal's module is not among what it may import: a signature and the
  component-boundary check, not a theorem. `goal_only_refuses` covers the
  only place where the goal's word is read.
- **`who`.** The engine gives `operator` only at the prompt line's own
  commands (and the operator's command line). A test for each entrance:
  the same words in a tool's result, a child's message, an instruction
  file and mail open nothing.
- **The charge before the request.** A crash test at the boundary: after
  a kill between the synced line and the send, the resumed goal has one
  less.
- **`fresh`.** A test with a pass filed before the approval on the same
  tree: not reached until the gate is run again.

### Not modelled

`declined` and `withheld` ends (they are reasons in the kernel, not
states of the model); children (their requests are the root's by
`Calculus.Budget`); the cut; more than one marked task; the content of a
gate.

## Where a hole could open

1. **A receipt is as strong as gates are.** In the `open` mode a command
   may write the KB's files, and so a receipt. The goal is then reached
   by a write and not by a pass. This is the gates' standing and no
   weaker under a goal; the goal's line names the receipt, so it can be
   looked at.
2. **A long wait.** A model can start a marked task that sleeps and end
   its turn. It costs one request for each wait and each wait ends at the
   task's limit, so it is bounded and seen (`waiting`, with the command),
   and it is not work.
3. **A check that passes by the outside.** A gate that asks an outside
   service can pass for a reason the model did not cause. That is a pass.
4. **The reason is the last turn's.** `held: failed` after a provider's
   limit says that the request failed, not when the limit is lifted.
   Nothing is tried again by the host; the operator's prompt does.
5. **Requests are the unit.** Tokens and price are not bounded by a goal.
   A provider's own limit ends a turn as `failed`.

## Alternatives

- **The host sends "go on" when a turn ends early.** A turn started by
  nothing but the goal is a second starter beside the operator and the
  task kernel, with its own loop to bound and its own race with a wake.
  The refused stop already goes on, inside the turn, with a proved
  bound.
- **A goal as a plan with a looping step.** The loops RFC gives rounds
  with `max`. A goal would then need a run, a plan and a step for every
  session, and the model steps a plan (`plan again`); here the model's
  word must count for nothing.
- **A rule file written by `/goal`.** A session's goal would become the
  project's policy, live for every other session and written by a
  session.
- **The model proposes a goal and the operator approves.** Possible
  later: the approval is still the operator's. Left out to keep the
  entrances few.
- **A bound for each turn and a count of continuations.** Two numbers
  and two ends to explain; #460 asks for one.
- **Esc ends the goal.** Then a correction typed after a stop would need
  the goal stated again. Esc stops the turn; `/goal end` ends the goal.

## Steps

`#460` tracks them. Each is buildable alone, in this order.

| Step | What | Depends on | Release |
|---|---|---|---|
| 0. **The smallest first step**, [#1600](https://github.com/writfold-dev/writfold/issues/1600) | `/goal gate:<id>`, `/goal gates`, `/goal`, `/goal done`, `/goal end` in an attended session: the box, one session requirement at `core_policy::stop`, `[goal] stops` as the turn's `limit`, the goal on the status line and in the journal, a notice when a turn ends with it open. The turn's own allowance (#1581); no wake; no `fresh` (a check already met is refused at the box) | #1581 for the notice | before v0.6.0-dev.92; no kernel changes, so no proof run |
| 1. Laws, [#1601](https://github.com/writfold-dev/writfold/issues/1601) | `native/goal.rs`, `proofs/Calculus/Goal.lean`, `spec/HarnessGoal.tla`, the mutants; called by nothing | | the proof run of v0.6.0-dev.91.8 |
| 2. One allowance, [#1602](https://github.com/writfold-dev/writfold/issues/1602) | `fuel` and `settle` in the engine, the charge written before the request, `/goal more`, the resume | 1, #1581 | v0.6.0-dev.92 |
| 3. A receipt after the approval, [#1603](https://github.com/writfold-dev/writfold/issues/1603) | The stop consult takes a moment; `fresh` | 1 | v0.6.0-dev.92 |
| 4. The wake and the word, [#1604](https://github.com/writfold-dev/writfold/issues/1604) | `may_start` in the wake, the count of wakes standing still under a goal, `waiting` and `held` with the reason, the list of sessions | 1, #989, #950 | v0.6.0-dev.92, after #989 |
| Later, [#1605](https://github.com/writfold-dev/writfold/issues/1605) | A command as the check (a gate of the session); `--goal` on the operator's command line for a session with nobody there | 3 | not planned |

The acceptance scripts of #460 are the tests of steps 2 to 4: the check
fails twice and passes; a check that never passes ends `held` at the
bound; a side question in the middle; byte-equal with no goal.

## Evidence

Run on 26 December 2026, on four cores, with `check.sh` beside the
drafts:

- `check.sh lean`: `Goal.lean` checks with Lean 4.35.0, core only, no
  `sorry`; 30 theorems and 52 ground instances. The theorems rest on
  `propext` and `Quot.sound` at most. `mutants.py`: 24 mutants of the
  definitions, each refused at the laws it names and at a ground
  instance.
- `check.sh tlc`: `HarnessGoal.tla` with TLC. The design: 7,388,852
  distinct states, no error, thirteen invariants. `Live`, on a smaller
  instance: 148,742 distinct states, no error. Fourteen mutants in
  fifteen configurations, each with the violation its first line names.
  Three probes, each reached.

Nothing of the product was built or run.

## Unresolved questions

Each has the default the text uses.

1. **The numbers.** 300 requests and 8 refused stops unless set. Default:
   these, both in the operator's own file.
2. **A clock.** No bound in hours. A wait is bounded by the task's own
   limit. Default: none.
3. **Esc.** It stops the turn and keeps the goal. Default: as written.
4. **A check that is `unknown`** (Core cannot judge it on this tree). It
   is owed like `unmet`, and the reason line names the fact. Default: as
   written; a reason of its own if the field asks.
5. **Step 0 without `fresh`.** It refuses a goal whose check is already
   met, which is weaker than the law. Default: ship it so, and say it.

## Decision log

- 2026-12-26: drafted. The goal starts no turn; one allowance; reached
  by a receipt after the approval; no second stop rule.
