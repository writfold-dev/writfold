---
rfc: "2026-12-26-a-goal-holds-the-session"
title: "A goal holds the session: the operator's stated end, one allowance for all its turns, and a session that works, waits, asks or says why it stands"
status: accepted
implementation: in-progress
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/460"
milestone: "v0.6.0-dev.92"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A goal holds the session

Accepted under the owner's standing approval, for
[#460](https://github.com/writfold-dev/writfold/issues/460). Design only:
the laws and the model beside this file check alone and are called by
nothing. Every question has a default here, so nothing waits for an
answer. What it looks like is drawn in
`docs/design/goal.md`
([#1609](https://github.com/writfold-dev/writfold/pull/1609)); the words
an operator reads are that page's, and they are the ones used here.
Where a picture and this text differ in what happens, this text holds.

## Summary

An operator states an end. Today nothing holds the session to it: a turn
ends when the model answers, the stop site passes because no rule of the
project says anything, and the session stands idle with the end not
reached.

A **goal** is that end, held by the session:

- **It is the operator's word.** `/goal these are merged` shows one box
  with the end, what says that it is reached, and the bound; the
  operator's approval opens it. A model, a child, a tool's output, mail
  and a project's file cannot open, change or end one.
- **It needs nothing in the project.** A goal can be in words alone: no
  gate, no plan, no policy file. It can also name a command (`until
  "CMD"`) or a gate, and then it is reached with nobody there.
- **It is one more requirement at the stop site, and nothing else to the
  authority.** While it is open, the main agent's answer does not settle
  the turn: the turn continues as it does past a blocking stop rule, by
  the one stop rule there is. The goal can turn a pass into a refusal and
  never the other way. It grants nothing, approves nothing and reads no
  mode.
- **The model's claim reaches nothing.** The model may say that the end
  is reached, and why. That puts one box before the operator (`Yes, it is
  reached`; `No, go on`; `No, because` with a line to type) and the
  session is `asking`. The box opens on No, so Enter alone never ends a
  goal. Only the operator's yes ends it. Claims are counted: no row of
  them without the operator between.
- **One allowance of model requests for the whole goal.** Every turn under
  it draws on the same number, whoever started the turn. Only the
  operator adds to it.
- **The goal starts no turn.** A turn starts by the operator's prompt or
  by the wake of a marked background task
  ([#989](https://github.com/writfold-dev/writfold/issues/989)), as
  without a goal. The goal only forbids a wake at zero, while a claim is
  unanswered and after its end.
- **A session with an open goal is never `idle`.** It is `working`,
  `asking`, `waiting` (a marked task runs and its end will start a turn)
  or `held` with the reason.

It reuses the stop site, the stop's bound (`Calculus.Turn.stop_bounded`),
the `ask` tool, `run`, gates and their receipts, the budget kernel and
the task kernel's wake. It adds no plan, no step, no scheduler, no timer,
no tool and no second stop rule.

**The smallest first step, for v0.6.0-dev.91.7** (step 0 below): a goal
in words or with a command, held at the stop site, with the claim's box.
It changes no kernel and no law: it was sketched in code and its tests
pass (Evidence). Of the engine's crate it needs one field of one data
type (the question's kind, so that the claim's box opens on No). It does
not yet share one allowance across turns, and nothing wakes.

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
  time. The project had no gate, no plan and no rule. The end was stated
  in words, in a prompt, and what an operator types in a prompt is not a
  rule.

So a goal that needs a gate would have given that operator nothing. What
exists covers parts: the bounded stop holds one turn to a rule of the
project; [#1581](https://github.com/writfold-dev/writfold/issues/1581)
says and sets a turn's allowance; background tasks
([#951](https://github.com/writfold-dev/writfold/issues/951),
[#989](https://github.com/writfold-dev/writfold/issues/989)) wait for an
outside job and wake the agent;
[#950](https://github.com/writfold-dev/writfold/issues/950) and
[#1589](https://github.com/writfold-dev/writfold/issues/1589) say the
word and ring. None of them says "go on until this is reached", for this
session only, by the operator's word.

## Behaviour

### Stating a goal

```
/goal these three changes are merged              in words
/goal until "make check"                          a command: reached when it exits 0
/goal the build is fixed until "make check"       both: the words are for the box and the model
/goal gate:unit                                   a gate of the project (step 3)
/goal gates                                       every gate the run owes (step 3)
```

The box, before anything is opened:

```
╭─   goal
│
│  Hold this session to a goal?
│
│  goal       these three changes are merged
│  reached    when you say so: the agent can only ask you
│  bound      300 model requests in all, however many turns it takes
│
│  What the agent may do does not change.
│
╰─ esc no goal      enter approve and start   r another number
```

For a command the second line is `reached    when this exits 0 as the
agent's last call`, with the command whole on a line of its own, and for
a gate `reached    when gate:unit passes after now`. While a turn runs
the key reads `enter approve`. After `r` a number is typed; Enter takes
it and Esc goes back to the one before.

- **Words.** Nothing can be run, so nothing but the operator's word
  reaches it: `/goal done`, or yes on the claim's box.
- **A command.** The exact line the operator typed. It is reached when
  the main agent runs that line as an ordinary `run` and it exits 0, and
  no other call of the main agent follows before the turn's end (see "A
  command as the check").
- **A gate.** The gates a requirement word names: `gate:<id>`, or every
  gate the run owes as `gates.met` lists them (`REQUIREMENTS`,
  `guard/rules.rs`). It is reached when each of them stands `satisfied`,
  on receipts filed after the approval. **A statement and a waiver do not
  count for a goal**, whatever the gate's own `accept` says: they are
  words, the model can file them (`gate attest`, `gate waive`), and the
  model's word reaches nothing. A gate that stands on one is owed, and the
  note says so. A run that owes no gate has nothing a receipt could
  meet, so `/goal gates` is refused there with one line and no box.
  `gates.met` itself is unchanged for the project's rules.
- The bound is `[goal] requests` of the operator's own file (300 unless
  set), or the number typed.
- One goal at a time. `/goal` on an open goal shows it; a new one is
  stated after the open one is ended.
- Approving it with no turn running starts a turn, as a prompt does.
  Its prompt is one fixed line of the host around the operator's own
  words, `Work until the goal is reached: WORDS` (with no words, the
  command stands where the words stand). It is the operator's prompt in
  everything: the prompt site judges it, the journal has it as theirs
  with `/goal` as where it came from, and it is shown as a prompt's row.
  Approving it while a turn runs holds that turn from then on and adds
  no prompt.
- The approval is two rows of the harness in the transcript, as the end
  is: `◆ Goal set: WORDS`, and under it `approved by you · 300 model
  requests`.
- The words are at most 300 characters and hold no control character,
  and so is the command. Otherwise no box opens, and one line says why.
  The words `more`, `gates` and those that begin with `gate:` are the
  goal's own and never a goal in words.

Other words: `/goal` (show: what stands, in the words of the box, and
every way to end or extend it; it costs no request and the agent does
not see it), `/goal more N` (add requests; with no turn running this
starts one; wherever it is offered it is offered as `/goal more 100`, a
line that can be typed as it stands), `/goal done` (the operator says
that it is reached), `/goal drop` (dropped: what runs now goes on as a
plain turn). A second `/goal WORDS` while one is open opens nothing and
names `/goal done` and `/goal drop`.

Only these entrances open or change a goal, and each is the operator's:
the prompt line of an attended session, and later the operator's own
command line (`--goal`). A line of a project's file, an instruction file,
a tool's result, a child's message and mail are never read for one.

### What the model is told

With every prompt while the goal is open, one note with the source
`goal`, kept across a cut: the sentence, what reaches it, and the ways
below. At each refused end, the stop site's note as today (`source:
stop`):

```
the goal is open: these three changes are merged
next: if it is reached, call ask with "goal": true and say why in the
question; to wait for an outside job, run the command that watches it; if
you lack something only the operator has, ask
```

The note is data to the model. Nothing it answers changes the goal.

**What the operator sees of a refused end is not a refusal.** Nothing
went wrong and there is nothing for them to do, so it is one quiet row of
the harness and a second that says why, with the note under `ctrl+o`:

```
◆ Goal still open: the agent goes on · early end 2 of 8
  ⎿ it ended its turn and did not ask you whether the goal is reached
```

For a goal with a command the second row names what is missing: `make
check has not been run since the goal was set`, `make check ended with
exit 2 · #41`, or `make check passed in #44, but #45 came after it: it
has to be the last call`. `early end N of M` counts the ends that were
sent on; the turn stands at the end after the M-th. A refusal of the
project's own stop rules keeps its red sign and its `next:` as today,
with one more row: `the goal is open too: …`.

### The model's honest ways out

| The model | What happens | The word |
|---|---|---|
| Goes on with the work | The turn continues | `working` |
| Says that the end is reached: `ask` with `"goal": true` and the reason as the question | One box, written by the host: the goal, the reason marked as the agent's words, `Yes, it is reached`, `No, go on`, `No, because` with a line to type. The model's own options are not shown | `asking` |
| Waits for an outside job with a marked task (#989) and ends its turn | The goal owes nothing while the task runs; its end wakes the agent | `waiting` |
| Lacks something only the operator has: a plain `ask` | The question, as today | `asking` |
| Ends its turn anyway, as often as the stop's bound allows | The turn ends `Unsettled` with the goal open; the model's last answer is on the screen | `held`, `ended early, 8 times` |

### A claim

- A claim is the main agent's `ask` call with `"goal": true`. It is an
  `ask` to the authority, judged as any `ask`. No tool is added.
- The box is the host's, in the place and with the keys of every
  question:

  ```
  Is the goal reached?

  goal       these three changes are merged
  why        "all three are merged and the checks pass."   the agent's words

    1  Yes, it is reached    the goal ends
  ❯ 2  No, go on             the work continues
    3  No, because           type what is missing
  ```

- **It opens on No. Enter alone never ends a goal, and no single key
  does.** `1` only moves to the yes, as at the question for a folder
  (#956); Enter on that row gives it. `2` answers no at once and `3`
  begins the typed line, as in every box. Other questions open on their
  first answer, and a digit answers them at once; here that answer is
  the one that ends the goal.
- **Yes** ends the goal as `said`, by the operator. **No** and a typed
  line are the answer the model gets, and the turn goes on. The host
  puts the no before what was typed (`answered by the operator: no, and
  wrote: …`), so the model too reads a typed line as a no. `y` only
  moves to the yes, as `1` does, and `n` answers as `2`. The typed
  row begins with No, so nothing typed there is a yes: whatever the
  words, a typed answer is a no. Esc on the box gives no answer: the
  goal stays and the turn goes on.
- **The claim itself changes nothing but `asking`.** It is never
  evidence: a goal with a check is still reached only by its check, and
  a goal in words only by the operator.
- **Claims are counted.** Between two prompts of the operator the model
  may put at most `[goal] stops` claims before them (the same number
  that bounds refused stops). With none left, the call returns at once
  with `no claim is left before the operator's next prompt` and no box
  is shown. So a model cannot alternate claim, no, claim without the
  operator having typed in between.
- A second claim while one is unanswered changes nothing.
- While a claim is unanswered nothing is started by the host: the work
  is said to be done, and the operator has the word.

**With the operator away, in any mode, a claim waits.** That is right:
the model says there is nothing left to do, and the only thing that can
confirm it is the person. It costs no request while it waits. The
session says `asking`, rings and names itself (#1589). The `open` mode
changes nothing here: it answers questions about what a call may do, and
this is not one. An operator who wants the session to end by itself
states a command or a gate; then no box is needed.

### A command as the check

`/goal until "CMD"` needs no new right:

- The command is the operator's own typed line, shown in the box.
- It is run by the main agent, as a `run` call, when the agent thinks the
  end is reached. That call is decided by the authority, contained and
  recorded as any `run`: the goal adds no approval for it.
- The witness is the host's own record of that call: the same command
  line, byte for byte, in the session's folder, ended with exit 0. It
  counts at a stop only when it is the main agent's last call: any call
  that returns after it takes the witness away, so the model cannot pass
  the check, change the tree and then end.
- It is fresh by construction: the call was made after the approval.
- The goal's end line names the call.

The host does not run the command itself. A command started by the host
with nobody there would be a new entrance to the authority (who asks,
who is asked), and the model's own `run` already has one.

### While it is open

| What happens | What the goal does |
|---|---|
| The main agent ends its turn; the goal is not reached; no marked task runs; no claim or question is open | The stop is refused: the turn continues, the refusal counted by the turn's `blocked` as for any blocking stop rule |
| The same, and the stop's bound is spent | The turn ends `Unsettled`, as today, with the closing row `Ended with the goal open … · a prompt goes on`. The session is `held`, `ended early, 8 times` |
| The main agent ends its turn; a marked task of its own runs, or a question that does not hold the turn is open ([#1299](https://github.com/writfold-dev/writfold/issues/1299)) | The goal owes nothing: the turn settles; `waiting` or `asking` |
| The stop site's own rules refuse or ask | Unchanged. The goal never turns that into a pass. The refusal names the goal as one more part that no earlier turn ended owing, so it is not carried (#916) and the turn goes on |
| The check passed (a gate's receipt after the approval; the command's exit 0 as the last call) | The goal ends `reached` at that stop; the turn settles if the site's rules pass |
| A child ends its turn | Nothing. A goal is owed by the main agent's stop only |

The stop's bound under a goal is `[goal] stops` of the operator's own
file (8 unless set, 32 at most), passed as the `limit` of
`native::turn::step`, which is proved for any limit. It exists beside the
allowance so that a model that only repeats that it is done ends the turn
after eight requests and not after three hundred. In step 0 it is
today's number (2).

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

At zero the turn ends with the closing row of #1581 (`ended: out of
requests (300) · /goal more 100 goes on`, not an answer), nothing is
started, and the session is `held`, `out of requests`. A spent allowance
does not end the goal: `/goal more N` takes it up. A prompt alone does
not, since no request is made at zero, so the words `a prompt goes on`
of a plain turn are not said there.

### What starts a turn

Three things, as without a goal:

1. The operator: a prompt, the approval of a goal at idle, `/goal more`
   at idle.
2. The task kernel: the end of a marked task of the main agent, when the
   last turn ended by itself, the session is attended and waking is on
   (`Calculus.Task`). The goal adds three conditions: the goal has
   requests left, no claim is unanswered, and no goal has ended since the
   operator's last prompt.
3. Inside a turn, the continuation past a refused stop.

The goal starts nothing. Why this cannot loop: a turn that the host
starts makes a request before it can do anything, a turn at zero is not
started, no turn adds to the allowance, and only the operator's word
does. So the number of requests made under a goal, over all its turns and
children, is at most what the operator granted, and so is the number of
turns the host started. Refused stops in one turn are bounded by
`stop_bounded`, and claims between two prompts by the same number.

### What the operator sees

While a goal is open it has **a row of its own over the three rows of
the status line** (the page's variant A): the word `goal`, the goal's
words, and what is left of its requests in the column where the plan and
the context have theirs, with the same meter and thresholds. The row is
there only while a goal is open, and no other row moves. The word of
#950 stands in the third row, where the waiting page has it, with the
reason beside `held`:

```
  goal  these three changes are merged                    requests   212 left  ▰▰▰▰▰▰▰▱▱▱
  ~/src/project            auto   asks beyond the work tree   weekly    38% left
  fix/build  2 changed     model  medium                      context   74% left
  esc interrupt   shift+tab mode        working
```

The goal's words end in `…` before the column of what is left. Below 60
columns, or with fewer than 14 rows, the row is not shown: the word
stands in the place for news and `/goal` says the rest. The terminal's
title says whose move it is and no more (#1589); the goal's words are
not in it.

| Reason (kernel) | Shown beside `held` | When |
|---|---|---|
| `allowance` | `out of requests` | The goal has no request left |
| `endedEarly` | `ended early, 8 times` | The stop's bound was spent with the goal open; the number is the bound |
| `stopped` | `stopped by you` | The operator stopped the last turn |
| `failed` | `a request failed` | The last request failed for good (`Calculus.Retry`): a provider's limit, a refused sign-in |
| `declined` | `prompt refused` | The prompt site refused the turn |
| `withheld` | `a result was not recorded` | A result could not be recorded |
| `resumed` | `opened again` | The session was opened again and nothing has run since |
| `unwoken` | `nothing wakes it` | What was waited for is over and no wake followed (waking is off, or nobody is there) |

**The reason to stand is always said.** With a goal open the word is
never `idle`: a claim or a question is `asking`, a task whose end starts
a turn is `waiting`, and everything else is `held` with one of the eight
reasons, which cover every way a turn ends. A session that turns `held`
or `asking` rings once and names itself as #1589 says. The list of
sessions shows the same word for a session that is not running.

### How it ends

| How | By | What follows |
|---|---|---|
| `reached` | The host, at a stop, on the check: Core's fact for a gate with receipts after the approval, or the command's exit 0 as the last call. Never for a goal in words | The line names the receipt or the call. Nothing is started by the host until the operator's next prompt |
| `said` | The operator: `/goal done`, or yes on the claim's box | The same |
| `dropped` | The operator: `/goal drop` | The same |

The goal's row leaves the status line, and two rows of the harness close
it in the transcript. The first says what, the second by whom or by
which call, and how many requests it took:

```
◆ Goal reached: these three changes are merged
  ⎿ you said so · 188 of 300 model requests
◆ Goal reached: the build is fixed
  ⎿ make check passed as the last call · #57 · 96 of 300 model requests
◆ Goal dropped: these three changes are merged
  ⎿ by you · 61 of 300 model requests
```

The operator reads `Goal reached` for both a check that passed and their
own yes; the second row tells them apart, and the journal keeps `reached`
and `said` as two ends.

A running turn goes on as a plain turn when the operator ends the goal
in the middle of it. A marked task that still runs is the session's and
goes on; its end is told with the operator's next prompt and starts
nothing before it.

### How it meets the rest

| | |
|---|---|
| **A side question** | It is a prompt. The model answers it; at the turn's end the stop site owes the goal, the turn continues, and the next request is about the goal again. It spends from the goal's allowance, and it gives the model its claims back |
| **A woken task** | The wake's turn draws on the goal's allowance, is not started at zero, while a claim is unanswered or after the goal's end, and acts under the answers the operator gave (the task amendment, part 6). A wake and the operator's prompt in one moment: the prompt wins, and the task's end is told with it (`spec/HarnessTask.tla`, planned) |
| **The operator's stop (Esc)** | With no box open, Esc stops the turn: it ends `Interrupted`. A claim's box that is open is closed unanswered by the first Esc, and the turn goes on; the next Esc stops the turn. Nothing is started by the host after the stop (`no_wake_after_stop`). The goal stays open and `held`, `stopped by you`; the next prompt takes it up, `/goal drop` drops it |
| **A cut of the context** | A goal makes turns long. [#1588](https://github.com/writfold-dev/writfold/issues/1588) cuts inside a turn; its summary is a request and is charged. The goal is not in the context: it is the session's state, and its note is a required row, put back after any cut |
| **A resume** | Starts nothing (`held`, `opened again`). The goal, its allowance and its approval time are read from the journal. Tasks and an unanswered claim do not outlive the process |
| **A change of mode** | The goal holds no mode and no answer. Every call of every turn is decided by the authority under the mode as it stands then. A turn the host starts can do what the same turn could do if the operator had started it, and nothing else; what must be asked waits as `asking` |
| **An uncertain call** | A call cut off by a stop or a crash is told as uncertain with the next prompt, as today. No turn is started to look at it and nothing is tried again by the host. An uncertain run of the goal's command is not a pass |
| **A request that fails** | The retry kernel decides. A failure for good ends the turn; nothing is started after a failed turn; the session is `held`, `a request failed` |
| **A child** | Never sees a goal, cannot set one and cannot claim. Its requests are the root's |
| **Claude Code's hooks** | Nothing changes. A goal is the native harness's; under the hooks the recipe of [#1590](https://github.com/writfold-dev/writfold/issues/1590) is the way |
| **No goal** | Requests, the journal and every decision are byte-equal to today's |

## What a goal is made of

| Need | The part that exists | What is added |
|---|---|---|
| Refuse an end | The stop site (`core_policy::stop`, `guard::stop_told`), `Verdict::deny` released as a note | One requirement of the session, read after the rules' answer |
| Bound the refusals | `native::turn::step(turn, input, limit)`, `stop_bounded` | The `limit` is the goal's number while one is open |
| Put the claim before the operator | The `ask` tool, its box and its proved shape (`native::asked`); a question's kind, as the folder question has one (`Question::grant`, #956) | One argument, `"goal": true`; the options are then the host's, and the question says that it is a claim, so the box opens on No |
| Say that the end is reached, by a command | `run`, its decision and its record at the post-tool site | The host compares the command line and reads the exit |
| Say that the end is reached, by a gate | Gates, `kb gate run`, receipts; `gate:<id>`, `gates.met` | The consult names a moment: only receipts filed after it count, and only a gate that stands `satisfied` (`gatesFact`, in the amendment's draft) |
| Bound the work | `native::budget` (`root`, `spend`, reserve and refund) | The root's fuel is the goal's remainder, and it is kept at the turn's end |
| Start a turn with nobody typing | `native::task::wakes` | One more condition: `goal::may_start` |
| Say why it stands | The five words of #950 | The reason of `held` |
| Rounds of a plan | `plan again`, `plan advance` (the loops RFC) | Nothing. A goal is not a plan and does not step one |

A goal is not written into the project's policy, the KB or a plan. It is
a line of the session's journal.

## Proof obligations

### Kernel: `crates/writfold-core/src/native/goal.rs`

Total functions over closed types, every case written out. The draft is
[`Goal.lean`](2026-12-26-a-goal-holds-the-session/Goal.lean), core Lean
only; it becomes `proofs/Calculus/Goal.lean` over the Rust.

```
step(state, who, event) -> state       who sets, adds, ends, claims, answers
fuel(state, turn) -> requests          what a turn's root starts with
owes(state, evidence, waiting) -> bool whether the goal refuses an end
stop(site, owed) -> decision           the stop site's answer with the goal's word
stops(state, plain) -> limit           the bound of the one stop rule
may_start(state) -> bool               what the goal says of a host-started turn
said(goal, running, asking, wakes, last) -> word
```

A goal's state: its check (or none, for words), what was granted, what
is left, the bound of stops, the claims left, and whether a claim is
unanswered. The events: `set`, `more`, `finish`, `prompt`, `answer`
(the operator's), `settle`, `witness`, `resume` (the host's), `claim`
(the main agent's model).

| Law | Says | Assumes |
|---|---|---|
| `opened_by_operator`, `one_goal_at_a_time` | A goal comes to be open only by the operator's `set`, with an allowance above zero; an open goal is not replaced | `who` is the entrance an event came through |
| `others_change_nothing` | A child and a file change nothing, whatever they send | the same |
| `model_only_claims` | The main agent's model changes a goal by a claim and by nothing else | the same |
| `claim_only_asks`, `claim_never_ends` | A claim does one thing at most: it becomes unanswered before the operator and is counted. It never ends a goal: not as reached, not as said | |
| `no_claim_at_zero`, `one_claim_at_a_time`, `claim_is_counted`, `claims_grow_by_operator` | A claim with none left, or with one unanswered, changes nothing; a claim that is taken lowers the count; the count grows only by the operator | |
| `claim_stands_until_answered` | An unanswered claim is taken away only by the operator, or by a resume | |
| `host_keeps_the_terms` | The host never changes the check, the grant, the bound or the claims, and what is left only falls | |
| `reached_needs_receipt`, `words_never_reached` | `reached` only by the host, from an open goal that has a check, on evidence that is met and fresh; a goal in words is never reached | `Evidence` is Core's answer for a gate, or the host's record of the command's call; `fresh` is read from the receipts' own record |
| `word_ends_by_operator` | `said` and `dropped` only by the operator | |
| `allowance_grows_by_operator` | What is left grows only by the operator | |
| `ended_until_operator` | An ended goal stays ended until the operator acts | |
| `no_goal_fuel_as_today`, `goal_fuel_is_left` | A turn's fuel is its own with no goal, and the goal's remainder under one | |
| `turns_conserve`, `spent_within_left`, `none_at_zero` | Over any number of turns with no word of the operator between, requests made plus requests left are what the goal had; none at zero | every request is charged to the root (`Calculus.Budget.spent_never_requests`) |
| `goal_only_refuses` | The stop passes only if the site passed and the goal owes nothing | |
| `no_goal_same_stop`, `no_goal_stop_bound_as_today`, `no_goal_same_wake` | With no goal, the stop's answer, its bound and the wake are today's | |
| `goal_sets_stop_bound` | Under a goal the stop's bound is the goal's number | |
| `open_unreached_never_settles`, `words_never_settle` | Open, not reached, nothing waited for, no claim unanswered: no turn settles; for a goal in words whatever the evidence | |
| `waiting_is_not_owed`, `asking_is_not_owed`, `settles_only_reached_or_waiting` | A turn settles under an open goal only when it waits, when a claim is unanswered, or together with the goal's end on its check | `waiting` is true only for a marked task of the main agent or an open question |
| `goal_starts_nothing`, `no_start_at_zero`, `no_start_while_asking`, `no_start_after_end`, `prompt_clears_the_end` | A host-started turn needs the task kernel's yes; none at zero, none while a claim is unanswered, none after the end until the operator's prompt | |
| `open_never_idle`, `claim_says_asking`, `stopped_says_why`, `spent_says_allowance`, `waiting_can_start` | The word under an open goal is never `idle`; an unanswered claim is `asking`; standing still has a reason; at zero it is the allowance; `waiting` is said only when the end of what is waited for can start a turn | |

`Calculus.Turn.stop_bounded` is used as it is, over the limit `stops`
gives. The limit is read at each stop, so a turn in which a goal is
opened or ended continues at most the larger of the two numbers.

### Model: `spec/HarnessGoal.tla`

The model is [`spec/HarnessGoal.tla`](../../spec/HarnessGoal.tla), kept
and recorded with its configurations since #1601. Its draft, as it was
reviewed with this RFC, is
[`HarnessGoal.tla`](2026-12-26-a-goal-holds-the-session/HarnessGoal.tla)
beside it; the table below is the draft's. The kept model goes beyond
the draft in three places, each found by comparing the draft with the
built step 0: the check is a gate or a command, and a command's pass is
taken away by any later call, the operator's prompt and a crash
(`GatePassStands`, `CommandPassIsLast`); Esc at a claim's box is a step
of its own that closes the box and stops nothing (`BoxClosesFirst`); and
the journal has its own copy of the goal, so that what was shown as
approved or ended is what a resume reads (`ShownApprovalHolds`,
`ShownEndHolds`). The draft:
one main agent, one goal with a check or in words, one marked task; the
check's outcome changes with the world and the model's work; the model
may claim; the operator sets, adds, ends, answers, prompts and stops at
any moment; a request may fail; the process may crash and be opened
again.

| Property | Says | Mutant that breaks it |
|---|---|---|
| `GoalByOperator` | An open goal was set by the operator | `GoalByModel` |
| `ReachedNeedsReceipt` | `reached` rests on a pass filed after the approval | `ClaimMeets`, `StaleMeets` |
| `WordsNeverReached` | A goal in words is never `reached` | `WordsMet` |
| `SaidByOperator` | `said` is the operator's word, never the claim | `ClaimSays` |
| `ClaimsBounded` | At most the stop's bound of claims are shown between two prompts of the operator | `ClaimUncounted` |
| `WithinAllowance` | Requests made under a goal never exceed what was granted | `ResetOnWake`, `ResetOnPrompt` |
| `OneAllowance` | A turn under a goal has what the goal has left | `OwnFuel` |
| `NoneAtZero` | No request and no host-started turn at zero | `WakeAtZero` |
| `NoSettleWhileOwed` | No turn settles with the goal open and nothing waited for | `SettleOwing` |
| `QuietAfterEnd` | The host starts nothing after the goal's end, until the operator's prompt | `WakeAfterEnd` |
| `QuietAfterStop` | Nor after the operator's stop or a failure | `WakeAfterStop` |
| `QuietWhileAsking`, `AskingHasGoal` | Nor while a claim is unanswered; a claim's box belongs to an open goal | `WakeWhileAsking` |
| `ResumeStartsNothing` | Nor at a resume | `ResumeStarts` |
| `SaidIsTrue` | What the engine holds of the last turn's end is how it ended | `SilentEnd` |
| `HeldSaysWhy` | A goal that stands still has a reason | `SetStartsNothing` |
| `HeldIsQuiet` | A session that says `held` is not about to be started by the host | `WakeAtZero` |
| `Live` (liveness) | An open goal leads to: reached or ended, or the process gone, or standing still as `held`, or a claim before the operator | `FreeRequests` |

`Live` holds under weak fairness of the model's steps, the host's steps
and a task's end: a request is answered or fails, and a task ends (it has
its own limit of hours). The operator, the world and a crash need not
act. With `HeldSaysWhy`, `SaidIsTrue` and `HeldIsQuiet` it is the
sentence asked for: a goal that is not reached is worked on or waited
for, or a true reason to stand is said.

Five probes show that the states of interest are reached: a goal ends on
a fresh receipt, a goal stands held at zero, a goal waits for a task, a
claim is before the operator, and the operator's yes ends a goal in
words.

### By construction, or by a wiring test only

- **The authority never sees the goal.** `decide` takes no goal and the
  goal's module is not among what it may import: a signature and the
  component-boundary check, not a theorem. `goal_only_refuses` covers the
  only place where the goal's word is read.
- **`who`.** The engine gives `operator` only at the prompt line's own
  commands, the claim's box (and the operator's command line). A test
  for each entrance: the same words in a tool's result, a child's
  message, an instruction file and mail open nothing; a model's own
  `ask` whose first option is picked ends nothing.
- **The claim's box.** Its options are the host's fixed words, and the
  yes is read from the operator's pick, not from a text. It opens on No,
  and `1` only moves: a test sends Enter alone to a new claim's box and
  the goal is open after it; one sends `1` alone and the goal is open,
  with the focus on the yes; one sends `1` and then Enter and the goal
  has ended; one sends a typed line that reads `yes` and the goal is
  open after it.
- **The command's witness.** The same line, the session's folder, exit 0,
  the last call: a test for each (another line that passes; a call
  after it; a failure; an uncertain end). The failure is tested through
  the `run` tool itself, with a command that exits 1, and not with a
  result made by hand.
- **The charge before the request.** A crash test at the boundary: after
  a kill between the synced line and the send, the resumed goal has one
  less.
- **`fresh`.** A test with a gate's pass filed before the approval on the
  same tree: not reached until the gate is run again.
- **Only `satisfied`.** A test in which the model files `gate attest` or
  `gate waive` after the approval, on a gate whose `accept` takes them:
  `gates.met` is met for a rule, and the goal is not reached.

### Not modelled

`declined` and `withheld` ends (they are reasons in the kernel, not
states of the model); children (their requests are the root's by
`Calculus.Budget`); the cut; more than one marked task; the content of a
check; a question that is not a claim.

## Where a hole could open

1. **A check is as strong as what it reads.** A command or a gate that
   the model can satisfy by writing a file is satisfied by writing it,
   and in the `open` mode a command may write the KB's files, and so a
   receipt. This is the standing of gates and commands, no weaker under
   a goal; the goal's end line names the receipt or the call, so it can
   be looked at. A goal in words has no such hole: only the person ends
   it.
2. **A box that misleads.** The reason in the claim's box is the
   model's. The options and what they do are the host's, and the box
   names the goal, so a yes is always a yes to "this goal is reached".
3. **A long wait.** A model can start a marked task that sleeps and end
   its turn. It costs one request for each wait and each wait ends at the
   task's limit, so it is bounded and seen (`waiting`, with the command),
   and it is not work.
4. **The reason is the last turn's.** `held`, `a request failed` after a provider's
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
- **Only a gate as the check.** The first draft. The field's goal was in
  words, in a project with no gate.
- **The claim as the words of the final answer.** The host would read a
  meaning out of the model's text. An argument of `ask` is a fact.
- **The claim's box only after the stop's bound is spent.** An honest
  claim would then be refused several times before the person sees it.
- **A tool of its own for the claim.** One more kind of call for the
  authority to decide; `ask` is already "a question only the operator
  can answer".
- **The host runs the command at each stop.** A new entrance to the
  authority, and a command started with nobody there. The agent's own
  `run` is decided, contained and recorded already.
- **A goal as a plan with a looping step.** A goal would then need a run,
  a plan and a step for every session, and the model steps a plan
  (`plan again`); here the model's word must count for nothing.
- **A rule file written by `/goal`.** A session's goal would become the
  project's policy, live for every other session and written by a
  session.
- **A bound for each turn and a count of continuations.** Two numbers
  and two ends to explain; #460 asks for one.
- **Esc ends the goal.** Then a correction typed after a stop would need
  the goal stated again. Esc stops the turn; `/goal drop` ends the goal.
- **`/goal end`.** The goal is itself called the end, so it reads as
  "the end is reached", which is `/goal done`. `drop` is the word
  `/work drop` has.
- **A box of its own for the claim, with two answers.** Shorter, but no
  single key answers it, and it is one more kind of box. The claim uses
  the box of every question (the page's variant A).
- **No row for the goal** (the page's variant B). It saves a row and
  loses which goal it is.

## Steps

`#460` tracks them. Each is buildable alone, in this order.

| Step | What | Depends on | Release |
|---|---|---|---|
| 0. **The smallest first step**, [#1600](https://github.com/writfold-dev/writfold/issues/1600) | `/goal WORDS`, `/goal [WORDS] until "CMD"`, `/goal`, `/goal done`, `/goal drop` in an attended session: the box, the goal's requirement at `core_policy::stop`, the quiet row of an early end, the claim (`ask` with `"goal": true`) and its box that opens on No, the command's witness at the post-tool site, the goal's note with each prompt, its line in the journal, the goal's row over the status line, the closing rows, a closing row and the bell when a turn ends with it open. Today's stop bound and the turn's own allowance (#1581); no wake; claims not counted (each needs the operator's answer) | #1581 and #1589 for the closing row and the bell | v0.6.0-dev.91.7; no kernel and no law changes, so no proof run |
| 1. Laws, [#1601](https://github.com/writfold-dev/writfold/issues/1601) | `native/goal.rs`, `proofs/Calculus/Goal.lean`, `spec/HarnessGoal.tla`, the mutants; called by nothing | | the proof run of v0.6.0-dev.91.8 |
| 2. One allowance, [#1602](https://github.com/writfold-dev/writfold/issues/1602) | `step`, `fuel` and `stops` in the engine: the allowance, the charge written before the request, `/goal more`, `[goal] stops`, counted claims, the resume | 1, #1581 | v0.6.0-dev.92 |
| 3. A gate as the check, [#1603](https://github.com/writfold-dev/writfold/issues/1603) | `/goal gate:<id>`, `/goal gates`: the stop consult takes a moment; `fresh` | 1 | v0.6.0-dev.92 |
| 4. The wake and the word, [#1604](https://github.com/writfold-dev/writfold/issues/1604) | `may_start` in the wake, the count of wakes standing still under a goal, `waiting` and `held` with the reason, the list of sessions | 1, #989, #950 | v0.6.0-dev.92, after #989 |
| Later, [#1605](https://github.com/writfold-dev/writfold/issues/1605) | `--goal` on the operator's command line for a session with nobody there | 2 | not planned |

The acceptance scripts of #460 are the tests of steps 2 to 4: the check
fails twice and passes; a check that never passes ends `held` at the
bound; a side question in the middle; byte-equal with no goal.

### What step 0 shows

It has no allowance of its own and no word for the state, so (the page's
frame "What the first step shows"):

- The box's third row is `bound      a turn goes on past 2 early ends,
  then it stands and tells you`, and there is no `r`.
- The goal's row has the word and the goal's words and no number. The
  third row keeps all its keys: no `working`, `asking` or `held` there
  before step 4.
- The row of an early end counts `of 2`. The rows that open and close
  a goal carry no count of requests (`approved by you`, `you said so`).
  `/goal more`, `/goal gates` and `/goal gate:…` open nothing and say
  that they come later. `/goal` shows the box's three rows and
  `early end 1 of 2 in this turn`, with `/goal done` and `/goal drop`
  and no `/goal more`.
- A turn that ends with the goal open closes with `Ended with the goal
  open … · a prompt goes on` and one bell. A turn that ends at its own
  allowance closes with the row of #1581, and a prompt goes on there
  too, since each turn has its own allowance.

Nothing moves when the later steps fill those places. Some frames of
the page that carry this step's number are drawn as the whole design
has them (a number in the goal's row, `of 8`, a word in the third row, a
count in the closing row): for this step, the list above holds.

### What the builder of step 0 must read

The sketch is
[`step0-sketch.patch`](2026-12-26-a-goal-holds-the-session/step0-sketch.patch)
(not for merging: it has no box, no journal line and no status line, and
it predates the words of the design page: it reads `/goal end` and its
options are in lower case).

- `apps/writfold-agent/src/core_policy.rs`: `stop` (the goal is read
  after Core's answer, for agent 0 only) and `post` (the command's
  witness, the claim's answer).
- `crates/writfold-harness/src/engine/carried.rs` and `turn::carried`
  (#916): a refusal that names no obligation is never carried; a rule's
  refusal with a goal open gets one more part, `brought: None`.
- `apps/writfold-agent/src/refusal.rs` (`bounded`, `stopped`) for the
  refusal's words and parts.
- `apps/writfold-agent/src/provider/tools/ask.rs` (`decode`) and
  `crates/writfold-harness/src/question.rs` (`Question`, `result`): the
  sketch reads the pick from the result's last line; read it from the
  engine's event instead.
- `Question::grant` and where the view reads it
  (`crates/writfold-harness-view/src/decide/keys.rs`, `draft.rs`,
  `tabs.rs`, `foot.rs`): the folder question opens on No by it, and its
  `1` only moves. The claim needs the
  same: the question's kind as a field with its encoding, set only by
  `decode` for `"goal": true`. The sketch has no such field and knows a
  claim by its options; with the field, the policy reads it.
- `apps/writfold-agent/src/core_policy/prompt_site.rs`: the note as a
  required row; an ended goal is cleared by the operator's prompt only,
  not by a typed message into a turn.
- `crates/writfold-harness-view/src/slash.rs`, and the path of `/work`
  (`live/play.rs`, `Msg::Work`, the shared state of `roots.rs`) for how
  a command of the prompt line reaches the policy.
- `apps/writfold-agent/src/tools/run.rs` and `run/said.rs`: a `run` that
  ended with any exit code has `Status::Ok`; the code is in what the call
  did (`Did::Exit`). The witness is `Did::Exit(Some(0))` of a call whose
  status is `Ok`, never the status alone and never the result's text; and
  where a call's folder is, so that the witness is the same line in the
  session's folder.
- `apps/writfold-agent/src/journal/codec.rs`: one `goal` line (set,
  ended, how), read at a resume.
- `apps/writfold-agent/tests/scripted.rs` for the acceptance scripts.

## Evidence

Run on 26 December 2026, on four cores, with `check.sh` beside the
drafts:

- `check.sh lean`: `Goal.lean` checks with Lean 4.35.0, core only, no
  `sorry`; 43 theorems and 72 ground instances. The theorems rest on
  `propext` and `Quot.sound` at most. `mutants.py`: 38 mutants of the
  definitions, each refused at the laws it names and at a ground
  instance.
- `check.sh tlc`: the draft of `HarnessGoal.tla` with TLC. The design: 32,582,779
  distinct states, no error, eighteen invariants. `Live`, on a smaller
  instance: 540,460 distinct states, no error. Eighteen mutants in
  nineteen configurations, each with the violation its first line
  names. Five probes, each reached. The whole run takes about ten
  minutes.
- The kept model, on 26 December 2026, through `scripts/bounded run`
  and recorded in `bounded.json` with its coverage: the design with a
  gate, a command and words, 76,681,411 distinct states, no error,
  twenty-three invariants; `Live` on the smaller instance, 836,729
  distinct states, no error; twenty-two mutants in twenty-six
  configurations, each with the violation named for it; six probes,
  each reached.
- The sketch of step 0, in a worktree and taken out again: `cargo check
  -p writfold-agent` and five tests (`cargo test -p writfold-agent --bin
  writfold-agent goal`) pass with no file of `writfold-core` or
  `writfold-harness` changed. (The box that opens on No was decided
  after the sketch; it needs the one field of `Question` named above.) The tests: a goal in words refuses the
  main agent's stop and not a child's; a model's own `ask` with a first
  pick ends nothing; no on the claim's box keeps the goal and yes ends
  it; a command's exit 0 reaches the goal only as the last call and only
  for the same line; a rule's refusal with a goal open is not carried.
  Not sketched: the box, the journal line, the status line, a whole turn
  through the engine.

## Decided

Under the standing approval, with the defaults of the draft:

1. **The numbers.** 300 requests and 8 refused stops unless set, both in
   the operator's own file. Step 0 uses today's stop bound.
2. **No clock.** A wait is bounded by the task's own limit.
3. **Esc** stops the turn and keeps the goal. While a claim's box is
   open the first Esc closes the box as no answer and the turn goes on;
   the next one stops the turn. Esc never ends a goal.
4. **A check that cannot be judged** (`unknown`, an uncertain run) is
   owed like one that failed, and the note says so.
5. **Wakes under a goal are not counted** against `[tasks] wakes`: the
   allowance is the bound. (A change to what #460 said.)
6. **A spent allowance does not end the goal**: it is `held`. (The
   same.)
7. **A claim with the operator away waits**, in every mode.
8. **Shown** as in `docs/design/goal.md`: a row of its own for the goal
   (variant A); the claim in the box of every question, opening on No,
   where `1` only moves and Enter gives the yes
   (variant A); `/goal drop`; `300 model requests in all, however many
   turns it takes`; an early end as a quiet row, not a red refusal; the
   reasons of `held` in the page's words.
9. **Small things the page assumes**, taken over: the number after `r`
   is taken with Enter and Esc goes back; the row of an early end counts
   them and names what is missing; the row that closes a goal says how
   many requests it took; `/goal more` is offered as `/goal more 100`.
10. **A gate as a goal's check counts only when it stands `satisfied`.**
    Step 3 took Core's `gates.met`, which takes a statement and a waiver
    where the gate's `accept` does. For a rule of the project that is the
    project's choice. For a goal it would let the model reach the end by
    filing a statement, which is its claim in another form. (A change to
    step 3 as first written; #1603 says the same.)

## Amendment: a goal over the run's plan (26 December 2026)

Accepted under the standing approval, for
[#1646](https://github.com/writfold-dev/writfold/issues/1646). Design
only: the laws and the model beside this file check alone and are called
by nothing. It adds one kind of check, `/goal plan`, and one line
to what the model is told. It reopens nothing above: a goal needs no plan,
stays above the plan and is no step of it.

### The need

A run's plan is an ordered list of steps with the gates each owes
([run graph](../guide/run-graph.md)). It says what comes next. The goal
says when the session may stop. Today the two do not know of each other:

- A goal in words on a run with a plan sends the model on with `the goal
  is open` and no word of the step it stands at.
- `/goal gates` (step 3) reads the gates the plan names, not its steps. It
  can be reached with every step still open, since nobody need advance,
  and a skipped step says nothing to it.

The picture asked for is the simple one: the plan is the model's list of
work, it says what is next, and the goal is reached when all of it is
done.

### The verdict

`/goal plan` is worth having beside `/goal gates`, and it is small. It is
one more check of the kind step 3 adds (Core's fact, read by the host at a
stop), with one decision of its own: what "all of it is done" means. One
of the two is not enough:

| | `/goal gates` | `/goal plan` |
|---|---|---|
| Needs a plan | no | yes |
| Reads | every gate the run owes, as it stands now | every step, how it was closed, and whether it still holds |
| A step nobody advanced | says nothing | owed |
| A step closed by `plan skip` | says nothing | never reached by the host |
| A gate met by a statement or a waiver | owed (only `satisfied` counts for a goal) | never reached by the host |
| A step that names no gate | says nothing | counts only if the box named it |
| What the model is told | the gate | the step, what it owes, the plan's own next command |

`/goal gates` stays what a run with no plan has.

### Stating it

```
/goal plan                                        every step of the run's plan
```

`plan` joins `more` and `gates` as a word that is the goal's own. The box:

```
╭─   goal
│
│  Hold this session to the run's plan?
│
│  goal       every step of the plan is done
│  plan       change · 7 steps: 2 done, 5 open · now step 3 of 7, implement
│  reached    when every step is done on a passing check and none is skipped
│  checks     3 of the 5 open steps name one: quality, unit, reflected
│  no check   2 open steps have none: the agent's word closes them: docs, deliver
│  bound      300 model requests in all, however many turns it takes
│
│  What the agent may do does not change.
│
╰─ esc no goal      enter approve and start   r another number
```

- **No box, and one line that says why,** when: the session has no run;
  the run has no plan (the line names the templates the KB holds and
  `/show-plan`, [#1653](https://github.com/writfold-dev/writfold/issues/1653)); the plan does not read as one order; the run is closed;
  every step is closed already; no open step names a check. The last is
  the empty plan in another form: steps with no gate are closed by the
  model's `plan advance` alone, and that is the model's word.
- **The box names every step that has no check, and the approval covers
  exactly those.** A step that names no gate is closed by `plan advance`
  alone, which is the model's word. The row `no check` lists the open
  ones by name; when a done step had none, a second row says so (`1 done
  step had none: research`). With the operator's approval those steps
  count when they are done. A step with no gate that comes into the plan
  after the approval was approved by nobody: it is an exception, as a skip
  is, and goes to the operator's yes. With no such step the row is not
  shown.
- **Where the host cannot be the one who ends it, the box says so.** If a
  step is already skipped, or done on a statement or a waiver, or the run
  was repinned, the plan can never read `complete`. The third row is then
  `reached    when you say so: 1 step is closed without a passing check;
  the agent asks you when every step is closed`.
- **The box is approved only for the plan it showed.** If the plan moved
  while the box stood open (the running turn skipped a step, another
  session spliced one), Enter approves nothing: the box is drawn again
  with the plan as it is and `the plan moved while this was open`.
- **What is approved is kept.** The goal's line in the journal holds the
  run's ID, the paths of the plan's steps at the approval, how many of
  them were open, and the paths of the steps the box named as having no
  check. The goal is about that run and those steps, wherever the
  session's pointer goes afterwards.

### When it is reached

At the main agent's stop the host folds the plan of the goal's run and
judges it as `plan status` does. The plan has one word
(`writfold_core::policy::summary`); the goal adds what was approved:

| The plan says | The goal |
|---|---|
| `complete`: every step done, each on passing checks only, nothing stale, the policy as pinned, every approved step still in the plan, and no step without a gate but those the box named | ends `reached`. The line names the plan and what rested on a word: `change · 7 steps: 5 on a passing check, 2 with none, as approved` |
| A step is open, approved or added since | the end is refused; the note names the step |
| A done step no longer holds, or the policy moved | refused; the note names the step and the gate, with the plan's own `why:` |
| A required template is not in the plan | refused; the note names `plan use NAME` |
| Every step is closed, and one of them by a skip, a statement or a waiver, or with no gate and not named in the box; or the run was repinned | refused, once more: only the operator can say. The note names those steps and the claim (`ask` with `"goal": true`) |
| A step that was approved is not in the plan | owed like a check that cannot be judged (Decided, 4); the note says that the plan is not the one approved |
| The plan cannot be read, or is another run's | the same |

So the model cannot reach the goal by making the plan smaller:

- **`plan skip`** closes a step and never completes a plan. It leads to
  the operator's box, with the reason and the name of the skip in it.
- **`plan revise`** changes the order of the open steps and nothing else
  (`route::permutation`); the goal does not read the order.
- **An empty plan** opens no goal, and neither does one whose open steps
  name no check.
- **A step added after the approval** (`plan use`, by anyone) is owed like
  the others. A plan only grows; the goal follows it.
- **A statement or a waiver** closes a step as the project's rule allows
  and is, for the goal, the model's word: it reaches nothing.
- **A step with no gate** is closed by the model's word too. It counts
  where the operator approved it by name, and nowhere else.

A plan that closed with exceptions is not a failure. The goal then ends as
a goal in words does, by the operator's yes, and the claim's box says what
the exceptions are, in the host's words:

```
Is the goal reached?

goal       every step of the plan is done
plan       7 steps closed: 4 on a passing check
           review    on a statement, by agent
           docs      skipped by agent: "no user-facing change"
           notes     no check, added after you approved
why        "the change is merged and the checks pass."   the agent's words
```

**No claim while a step is open.** Under `/goal plan`, an `ask` with
`"goal": true` while a step is open returns at once with `step 3 of 7 is
open: change#1/implement owes unit [failed]; a claim is shown when every
step is closed`. No box is shown and no claim is counted: the count exists
to spare the operator, and nothing reached them. The operator's own `/goal
done` ends any goal at any moment, as before.

### What the model is told

With a goal open on a run that has a plan, the goal's note carries one
more line, the plan's place as `kb resume` prints it:

```
plan: step 3 of 7, change#1/implement, owes: quality [open], unit [failed]
```

and at a refused end the note is the step's:

```
the goal is open: every step of the plan is done
step 3 of 7, change#1/implement, owes: quality [open], unit [failed]
next: writfold kb gate run quality
```

- **For every goal, not only `/goal plan`.** A goal in words or with a
  command gets the same line as data (`the run's plan, not this goal's
  check`), so the model always knows the step. Only under `/goal plan` is
  it what the goal owes.
- **`step 3 of 7` is a place, not progress**: the current step's position
  in the whole list, children, skipped steps and earlier rounds included,
  and the 7 grows when a template is spliced.
- **It costs no request and nothing in each request.** The model learns
  its place four ways: the line with each prompt of the operator; the
  plan's verbs, whose own answers name the next step; the note at a
  refused end; and the note put back after a cut. Each is read from the
  plan's files at that moment, never from what the session remembers.
- **The goal's row** on the status line ends with the place (`· step 3 of
  7`). It is the fold without a judgment, read again at the end of a
  `kb` or `run` call and at a turn's end.
- A spent loop, a locked step and a moved template say what `plan status`
  says of them; the goal adds no word of its own.

### A plan that another session moves

Nothing is cached, so there is nothing to make stale. The other session's
write is found at the next read:

| The other session | What the goal does |
|---|---|
| advances a step | the step counts: a record is a record, whoever wrote it |
| skips a step, or advances one on a statement | an exception: the operator decides at the end, and the box names who |
| splices a template | its steps are owed; the note says they were added since the approval. One of them with no gate is an exception once it is closed |
| revises the order | the note names another step; nothing else changes |
| sets a second plan in another clone, or leaves two orders after a merge | the plan cannot be read: owed, and the note says why |
| closes the run | no step can be closed any more: owed; the operator drops the goal or says that it is reached |

The model's own write that lost the race is refused by the plan's lock
check as today (`the plan changed since this command read it`).

### A session with no plan

It is not offered one. A goal needs nothing in the project, and a nudge at
every `/goal` would be paid by every session that wants none. `/goal plan`
on a run with no plan says so and names the templates; `/show-plan` shows
them.

### How this stands with what was rejected

"A goal as a plan with a looping step" stays rejected, for the same two
reasons. A session needs no plan: `/goal plan` is one kind of check, and
is refused where there is none. And the model steps the plan, so its step
must count for nothing by itself: a step counts for the goal only where a
receipt met every gate it names, or where the operator approved by name
that it has none, and every other way of closing one goes to the
operator. The plan gets no step for the goal and no step that
loops.

### Proof obligations

**Kernel:** `crates/writfold-core/src/native/goal/plan.rs`, beside
`goal.rs`. Total functions, every case written out. The draft is
[`GoalPlan.lean`](2026-12-26-a-goal-holds-the-session/GoalPlan.lean), core
Lean only.

```
offer(plan) -> Unread | NoPlan | RunClosed | NothingOpen | NoCheck | Plan{by_host}
named(plan) -> steps                   the steps with no gate, which the box names
approve(shown, now) -> bool            the box is approved only for the plan it showed
verdict(snapshot, plan) -> Unknown | Changed | Owed(step) | Missing | Moved | Stale | Exceptions | Complete
reached(snapshot, plan) -> bool        the evidence `goal::step` is given
may_claim(verdict) -> bool             whether a claim reaches the operator
told(plan) -> Option<(k, n, step)>     the place the model is told
gates_fact(standings) -> Met | Unmet | Unknown    gates as a goal's check (step 3)
```

`plan` is what the fold and `policy::summary` already give: each step's
path, how it was closed (`policy::Close`) and whether it names a gate;
whether the plan read as one order; the run; and the facts `stale`,
`moved`, `repinned`, `required`. The draft restates the order of
`policy::summary`'s cases so that it checks alone; over the Rust,
`verdict` takes the summary's word and the laws about `complete` rest on
`summary`'s own.

| Law | Says | Assumes |
|---|---|---|
| `complete_iff` | `complete` is: read, the approved run, every approved step in the plan, the required templates there, nothing moved, stale or repinned, and every step passed and covered: it names a gate, or the box named it | |
| `complete_checked_or_approved`, `bare_later_never_complete` | Every step of a complete plan names a gate or was named in the box; a step with no gate that came after the approval never completes a plan | a path names one step for ever |
| `named_is_every_bare`, `approval_covers_its_plan` | The box names every step with no gate and only those; the approval covers the plan it showed | |
| `complete_all_passed`, `skip_never_complete`, `attest_never_complete`, `waive_never_complete`, `open_never_complete` | A plan with a step that is skipped, done on a statement or a waiver, or open, is never complete | `Close` is the fold's |
| `complete_keeps_approved`, `smaller_never_complete` | Every approved step is in a complete plan, passed; a plan that lost one is never complete | a path names one step for ever |
| `added_is_owed` | While any step is open, approved or not, the verdict names an owed step | |
| `only_a_pass_completes` | If the plan is complete after a skip, a statement, a waiver or a splice, it was complete before | the verbs change the plan as `apply` says |
| `reorder_same`, `reorder_still_owed` | Two plans with the same steps in another order are complete together, and a revision never hides an open step | |
| `stale_never`, `moved_never`, `repinned_never`, `required_never`, `unread_never`, `other_run_never` | None of these is complete; a plan not read, or another run's, is `unknown` | |
| `met_iff_complete`, `exceptions_only_by_word` | Only `complete` is a pass; a plan closed with exceptions gives the host nothing | |
| `reached_iff`, `reached_needs_open_at_approval`, `reached_passed_a_check` | `reached` is `complete` and a step that stood open at the approval; a reached goal passed a check that stood open then | |
| `offered_has_open_check`, `empty_never_offered`, `gateless_never_offered`, `closed_run_never_offered`, `offered_snapshot_has_open` | A goal is offered only where a step with a gate stands open | |
| `by_host_only_if_possible` | The box names the host as the one who ends it only when no step is yet closed otherwise | |
| `box_is_true` | The box is approved only for the plan it showed | the tip names the plan's files |
| `claim_needs_closed`, `no_plan_claims_as_today` | A claim reaches the operator only when no step is open and the plan is the one approved; with another check, claims are judged as today | |
| `told_is_current`, `told_none_iff` | The place told is the first open step's, every step before it is closed, and the count is the whole list; none exactly when every step is closed | |
| `gates_met_iff`, `statement_never_meets`, `waiver_never_meets`, `no_gate_never_meets` | For `/goal gates` and `/goal gate:<id>`: met only when there is a gate and each stands `satisfied` | the standings are Core's |

`Goal.lean` is used as it is. `reached` is what its `reaches` is given, so
`reached_needs_receipt`, `claim_never_ends` and `word_ends_by_operator`
cover the plan as they cover a gate: the host ends the goal only on
`complete`, the claim only asks, and everything else is the operator's.

**Model:** [`spec/HarnessGoalPlan.tla`](../../spec/HarnessGoalPlan.tla). The draft is
[`HarnessGoalPlan.tla`](2026-12-26-a-goal-holds-the-session/HarnessGoalPlan.tla):
one run's plan of two steps, the first with no gate, and a third that may
be spliced in with a gate or with none; the plan's verbs taken by anyone
at any moment (the main agent, a child, another
session); the world files a receipt, moves the bytes and may lose a
record; the session's pointer may move to another run whose plan is
complete; the operator opens the box, approves or leaves it, answers a
claim and ends the goal by word; the host reads the plan at a stop and at
a claim.

| Property | Says | Mutant that breaks it |
|---|---|---|
| `OpenHadCheck` | A goal over a plan was approved with a check open, for the plan the box showed | `StaleBox`, `EmptyOffered` |
| `ReachedAllPassed` | When the host ended the goal, every step was done on a passing check | `ClosedIsEnough`, `StatementCounts`, `SnapshotOnly` |
| `ReachedKeptApproved` | And every approved step was in the plan | `Smaller` |
| `ReachedHolds` | And no done step was stale | `StaleCounts` |
| `ReachedOwnRun` | And the plan read was the goal's own run's | `CurrentRun` |
| `ReachedCovered` | And every step named a gate or was named in the box | `LaterWordCounts` |
| `ReachedPassedACheck` | And a check that stood open at the approval was passed | |
| `ClaimNeedsClosed`, `AskingHasGoal` | A claim was shown only with no step open | `ClaimAnytime` |

Eight probes show that the states of interest are reached: the host ends
a goal; it ends one whose plan grew by a step with a gate; it ends one
with a step the box named as having no check; a claim is shown; the plan
moves under the box; a step is added after the approval; an approved step
is gone; the operator ends a goal whose plan closed with an exception.

**By a wiring test only:**

- The plan read at a stop is the goal's own run's, by its ID: a test moves
  the session's pointer to a run with a complete plan, and the goal is
  open after the stop.
- The read is the present fold: a test has another process skip a step
  between two stops, and the second stop does not reach.
- The note's line equals `kb resume`'s plan line for every golden fixture
  of the plan's tests.
- `gate attest` and `gate waive` by the model after the approval: the step
  advances, the plan reads `complete-with-exceptions`, the goal is open,
  and the claim's box names the step.
- A box left open while the turn skips a step: Enter approves nothing.
- A template with a step that names no gate, spliced after the approval:
  the step is owed, then advanced, and the goal is open with the claim's
  box naming it.

**Not modelled:** the allowance, the stops' bound, the wake and the word
(the planned `HarnessGoal.tla`); the plan's files, lock and two clones
(`RunGraph.tla`); loops, premises, pins.

### Where a hole could open

1. **A check is as strong as what it reads,** as above. `passed` is the
   plan's word for a step whose gates each have a passing receipt, and a
   step with no gate is `passed` by the advance alone. The box names
   those steps and the operator approves them; none other counts. What
   the laws give is that every step rested on a check or on that
   approval, that at least one check that stood open at the approval was
   passed, and that nothing was skipped, stated or waived.
2. **A file of the plan deleted by hand.** A lost done record opens its
   step again, and a lost approved step is `changed`: neither reaches. A
   step added after the approval whose splice is then deleted leaves the
   plan as it was approved. That is the standing of hole 1 of the RFC (a
   model that may write the KB's files may write a receipt), no weaker
   here.
3. **Between the read and the end.** The host reads the plan and ends the
   goal in one step of its own, but a child or a background task may
   change a file a moment later, and the plan then reads `complete-stale`
   with the goal already ended. A command as the check has the same edge.
   The end line names the plan, so it can be looked at.

### Evidence

Run on 26 December 2026, on four cores, with
[`check-plan.sh`](2026-12-26-a-goal-holds-the-session/check-plan.sh):

- `check-plan.sh lean`: `GoalPlan.lean` checks with Lean 4.35.0, core
  only, no `sorry`; 53 theorems and 54 ground instances, resting on
  `propext` and `Quot.sound` at most. `plan_mutants.py`: 31 mutants of the
  definitions, each refused at the laws it names and at a ground instance.
- `check-plan.sh tlc`: the design, 1,112,840 distinct states, no error,
  ten invariants. Ten mutants, each with the violation its first line
  names. Eight probes, each reached.
- What a read costs: on a scratch KB (a plan of six steps with a splice, a
  stale and a failed gate, 2,000 files in the gates' scope), `kb plan
  status --gates` took 18 to 21 ms as a whole process with the released
  v0.6.0-dev.91.4, and `kb runs --plan` 13 ms.

Not run: any gate of the repository, and nothing through the engine.

### Steps

| Step | What | Depends on | Release |
|---|---|---|---|
| P0. The place in the note, [#1650](https://github.com/writfold-dev/writfold/issues/1650) | With a goal open on a run with a plan, the goal's note and the note of a refused end carry the plan's line, and the goal's row its place. No kernel: the line is `kb resume`'s | step 0 | v0.6.0-dev.91.7.3 |
| P1. Laws, [#1651](https://github.com/writfold-dev/writfold/issues/1651) | `native/goal/plan.rs`, `proofs/Calculus/GoalPlan.lean`, `spec/HarnessGoalPlan.tla`, the mutants; called by nothing | step 1 (#1601) | the proof run of v0.6.0-dev.91.8, as its last rider; if it is late it is dropped from that run, and it and P2 move behind v0.6.0-dev.95 |
| P2. `/goal plan`, [#1652](https://github.com/writfold-dev/writfold/issues/1652) | The box and its refusals, the snapshot in the journal, the verdict at the stop, the claim's guard and the host's rows in its box, the closing rows | P1, step 3 (#1603) | v0.6.0-dev.92, after #1603 |

### Decided

Under the standing approval, with the defaults of the draft:

1. **`/goal plan` is built,** as P0 to P2. P0 alone gives the model its
   place.
2. **What counts as done is a passing check only.** A statement, a waiver
   and a skip go to the operator's yes. The project's own `accept` is not
   used for a goal.
3. **A step with no gate counts only where the box named it.** The box
   lists the open steps that have no check, and the approval covers
   exactly those. One that comes later is an exception, as a skip is.
   (Decided on review: the first draft counted every such step in
   silence.)
4. **The place is told for every goal,** not only `/goal plan`.
5. **A session with no plan is not offered one.**
6. **A claim while a step is open** returns at once and is not counted.

## Decision log

- 2026-12-26: drafted. The goal starts no turn; one allowance; reached
  by a receipt after the approval; no second stop rule.
- 2026-12-26: a goal in words and a command as the check, from the same
  field session (its project had no gate). The model's claim is an `ask`
  that only the operator's yes turns into an end; claims are counted.
  The command is run by the agent's own `run` and witnessed by the host.
  Step 0 was sketched in code: no kernel, law or engine change, so it is
  for v0.6.0-dev.91.7.
- 2026-12-26: accepted under the owner's standing approval; the defaults
  under "Decided" stand.
- 2026-12-26: the words and places of the mocks (`docs/design/goal.md`,
  #1609) taken over: `/goal drop`, the goal's row, the claim's box
  opening on No with a `1` that only moves (the stricter of two forms:
  no single key ends a goal), the quiet row of an early end. No law
  changed. Opening
  on No needs the question's kind as one field of `Question` in the
  engine's crate, so "nothing of the engine" became "no kernel and no
  law".
- 2026-12-26: Esc while a claim's box is open, said in one way. The text
  under the claim said the turn goes on, and the table of cases read as
  if one Esc closed the box and stopped the turn. The first Esc closes
  the box as no answer and the turn goes on; the next one, with no box
  open, is the operator's stop. The build of step 0 (#1600) does this,
  and neither draft models the key: the stop is a transition of its own
  (`no_wake_after_stop`).
- 2026-12-26: an amendment for #1646: `/goal plan`, a goal over the run's
  plan. Reached by the host only when the plan reads `complete` and holds
  every step that was approved; a skip, a statement and a waiver go to
  the operator's yes; no claim while a step is open; and with any goal on
  a run with a plan the model is told the step. `Goal.lean` is unchanged.
  Drafts: `GoalPlan.lean`, and the planned model's, `HarnessGoalPlan.tla`.
- 2026-12-26: on review, a step that names no gate counts for `/goal
  plan` only where the box named it and the operator approved; one that
  comes later is an exception. And a gate as a goal's check (`/goal
  gates`, `/goal gate:<id>`, step 3) counts only when it stands
  `satisfied`: `gates.met` takes a statement and a waiver where the
  gate's `accept` does, and for a goal that would be the model's word.
  `gates.met` is unchanged for rules. Laws and planted mistakes for both;
  the planned model has the first.
- 2026-12-26: the amendment accepted under the standing approval, with
  the defaults under its "Decided".
- 2026-12-26: the model is kept as `spec/HarnessGoal.tla` (#1601), with
  its configurations declared and recorded. Comparing the draft with the
  built step 0 gave the model three additions (the kind of check, Esc at
  a claim's box as a step, the journal's own copy of the goal) and showed
  two faults of the program, each with a failing scene: a goal ended by
  word while a claim's box waits leaves the box open (#1664), and what
  the operator says of a goal inside a turn is shown before it is
  written (#1665; the model has that order as the mutant `ShowFirst`).
  The drafts beside this RFC stay as they were reviewed.
