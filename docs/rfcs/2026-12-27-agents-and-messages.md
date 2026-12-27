---
rfc: "2026-12-27-agents-and-messages"
title: "Agents and messages: a tree of lifetimes, one queue for each agent, and an event loop in place of rounds"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-27
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/1826"
milestone: "v0.6.0-dev.91.7.6"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Agents and messages

A draft. It answers the owner's questions about subagents: how well they
are built, whether they belong in the harness calculus, whether they are
efficient, whether everything is a message, what names an agent, and what
to build on. Everything in it was measured on the published
v0.6.0-dev.91.7.2 or checked before it was written down. Nothing is built.
The drafts beside this file
([`2026-12-27-agents-and-messages/`](2026-12-27-agents-and-messages/)) were
run: two Lean files with 40 planted mistakes and one TLA+ model with
thirteen, each refused. The second Lean file is built on the pool of agents of the
harness calculus and adds no relation of steps of its own.

## Summary

Subagents in Writfold are safe and slow. What a child may do, spend and
write is proved and holds in the program. But children advance in rounds,
a parent can do nothing while they work, and nobody outside can speak to a
session. Four faults were measured and a fifth was found by reading; four
are filed as bugs and one widens an open issue.

This RFC decides five things.

1. **No new calculus.** An agent is the worker row of the
   [harness calculus](https://github.com/writfold-dev/writfold/pull/1750).
   What that calculus left open is filled with one structure, a tree of
   lifetimes, and one law, stated once for a child's turn, a task and a
   question: started once, ended once, told once
   ([#1745](https://github.com/writfold-dev/writfold/issues/1745)).
2. **An event loop in place of rounds.** An answer or a result is applied
   when it arrives, and the journal holds that order. Calls of different
   agents run together where the calculus says they are independent.
3. **A child rests and is continued.** An agent keeps its context for the
   session; each of its turns is a started thing with one result. A
   message from its owner to a child that rests starts its next turn. So
   "mail" and "continue" are one call, and a child that needs an answer
   ends its turn with the question. Nothing ever waits upwards; every
   other wait has a deadline or is refused at once. That is the whole
   argument against deadlock.
4. **One queue for each agent, and one name.** What another agent or a
   program says to an agent waits in one queue, stamped by the host with
   who said it. The person's words and the host's notices that something
   ended have places of their own. All are read at one point, the border
   of a request. An agent has one name,
   its path, for a person, a model and a program. Whom an agent may write
   to is a relation of the tree, not a matter of knowing a name.
5. **A message from outside reaches any session**, not only one that a
   program started. It is from `program`, it is data, it never answers for
   the person, and in a session with a person it is held for them unless
   their own file says otherwise.

Several machines: not as live messages, now or later. What crosses
machines is a record in the knowledge base
([many writers](https://github.com/writfold-dev/writfold/pull/1785)).
A name keeps a session part so that this is not blocked.

## Motivation

The owner asked, before the milestones are curated: how well are
subagents built and where can they be better; should a subagent be part
of the harness calculus or be built on it; is the implementation
efficient in its class; do things run in parallel where they can and wait
only where they must; is everything a message, also to the agent that
drives a session, so that a program outside can speak to it while it
works; what names an agent; is a calculus needed for that; and which
literature to build on. Field experience running agent flows says the
same from the other side: a parent that waits for its slowest child, and a
session nobody can reach from outside, are what is missed first.

## What was measured

The published binaries of v0.6.0-dev.91.7.2, a scripted provider on the
loopback that records every request and when it came, a home of its own,
throwaway KBs, `writfold-agent --prompt`. Counts decide; times are from a
busy machine.

### What holds

| Asked | Found |
|---|---|
| Starting 1 and 4 children | The first request of each child reaches the provider 28 to 34 ms after the parent's answer. Four children: four requests in flight at once. A child that reads one file costs 2 requests. The journal of a session with four such children is 16.8 kB in 92 lines. |
| Starting 16 at once | None starts (see F1). The limits are eight calls in a response and eight live children. |
| What a child shares with the others | One engine thread, one journal, one tool slot for the whole session, the provider's limit, the session's index. Not shared: its conversation, its read witness, its tree when it asked for one. |
| How a parent learns of an end | As the result of its `spawn` call, in the order the calls were written. There is no other way: the parent is inside `spawn` until every child of the step has ended. |
| A message to a sibling, to a niece (`main/c1/g0`), to oneself | Queued, delivered once, in order, with the recipient's next request. |
| A message to a child that has ended | Refused: `main/c2 has ended; nothing was queued. What it did: read agent:3`. |
| A message to nobody | Refused: `no agent at main/zz`. |
| A message to the parent | Queued, and delivered only after every child of the step has ended. A child cannot be answered while it works. |
| A message from the parent to a working child | Only in the same response as the `spawn`; it arrives with the child's second request. |
| A stop of a tree | `SIGINT` ends the session in 0.2 to 0.5 s and `SIGTERM` in 0.7 s; all six processes below it are gone (commands in the sandbox; a command that runs outside it and leaves its group is not the harness's to end); a child's own tree is sealed and kept; the next prompt names each child and where to read what it did. |
| A crash of the host | `SIGKILL`: the commands die with the host. A resume replays 42 events, says of the running command that it could not write and is not run again, and starts no child again. |
| Two children changing one file | The second child that asks for the shared tree is refused before it starts. Two children with a tree each: the first `adopt` applies, the second is refused whole. |
| The kernels | Each function of `fleet` (five), `mail` (two), `budget` (three) and `grants` (four) has one caller in the harness, and `fleet::adopt` two. `grants::child`, which the guide names, has none: `grants::lend` does its work. |

### What does not hold

**F1. A response with more than eight calls leaves every call unanswered**
([#1820](https://github.com/writfold-dev/writfold/issues/1820)). After 16
`spawn` calls in one response the next request held 16 `function_call`
items and no `function_call_output`.

**F2. A child that had ended is told as "made no report"**
([#1821](https://github.com/writfold-dev/writfold/issues/1821)). A child's
last word, its `done` and its stop verdict were in the journal. A sibling's
command was running when the turn was stopped. The parent was told that
the child "was stopped with the turn and made no report".

**F3. Children advance in rounds**
([#919](https://github.com/writfold-dev/writfold/issues/919), which named
tools only). Requests of a round go out together, and the driver waits for
every answer before it applies any. Two children, one whose provider
answers after 5 s: the quick one had its answer at 0.74 s and made its next
request at 5.79 s. And one call runs at a time for the whole session: two
children that read one file each waited 6 s for a third child's `sleep 4`.
So the time of a fleet is the number of rounds times the slowest answer of
each, plus the sum of every agent's tool time.

**F4. An address can name two live agents**
([#1822](https://github.com/writfold-dev/writfold/issues/1822)). A name is
taken as written: `x#2`, then `x` twice, gives `main/x#2`, `main/x#2`,
`main/x#3`. Mail to `main/x#2` was refused as ambiguous, so the proved
kernel held and nothing was misrouted.

Three more things are not faults and are answered by the design:

- **Three names for one agent.** A model is told `c0 is at address
  main/c0`, reads `agent:1`, and receives `[mail from agent 1, ...]`. It
  can send only to the path and is told the sender only by number.
- **A read-only child is sent every tool.** A child's first request is
  15,111 bytes: 14,660 are 16 tool definitions, 886 the instructions, 58
  the task. `edit`, `commit`, `publish`, `worktree`, `adopt` and `spawn`
  are among them and are refused if called.
- **Nobody outside can speak to a session.** This is planned for a session
  that a program started ([#1082](https://github.com/writfold-dev/writfold/issues/1082)),
  not for one a person sits at.

### Promises of the RFCs and models, against the program

| Promise | Where | In the program |
|---|---|---|
| A child holds at most what its parent holds | `Calculus.Grants`, `native::grants` | holds (one caller, `lend`) |
| Fuel is reserved and given back once | `Calculus.Budget`, `native::budget` | holds |
| One writer to a tree; adoption once, onto a base that did not move | `Calculus.Fleet`, `native::fleet` | holds |
| Mail is queued exactly when one live agent holds the address | `Calculus.Mail`, `route` | holds; its premise does not (F4) |
| Mail still waiting at the end is all returned | `Calculus.Mail`, `at_end` | holds for what waits in the box, and is true by definition: `at_end(n)` is `{bounced: n, kept: 0}`. Mail that a request had taken and holds for `mail-deliver` is outside it ([#1835](https://github.com/writfold-dev/writfold/issues/1835), by reading) |
| A child that had reported gives its report | guide, [#1064](https://github.com/writfold-dev/writfold/issues/1064) | does not hold (F2) |
| Requests of agents that are ready together are in flight together | guide | holds for the first request of a round only (F3) |
| No child outlives the turn that asked for it | `HarnessFleet`, `NoOrphan` | holds in every run measured; one path by reading is [#1835](https://github.com/writfold-dev/writfold/issues/1835) |

Two faults of the kind the other studies found are in the models.
`spec/HarnessFleet.tla` has a child's end (`Finish`) and the giving of
its result (`Resolve`) as two steps, but not what lies between a child's
last word and its end: the stop site's verdict, the seal, the count. F2
is there. And `spec/HarnessMailRoute.tla` takes it as given that the host
assigns one address to one agent, which the program does not ensure.

## Against the others

Read from their documentation on 27 December 2026 and never run. A cell
says "not read" where the page did not say.

| | Writfold 91.7.2 | Claude Code | Codex | opencode | pi | oh-my-pi |
|---|---|---|---|---|---|---|
| Start children | `spawn`, several in a response, the parent waits | in the foreground or the background | threads; "waits until all requested results are available" | child sessions that "always run in the background" | none: it "skips features like sub-agents" | `task`: "fan out subagents in parallel, optionally workspace-isolated" |
| Depth, and how many | 2 levels, 8 live | 3 levels by default, 64 at once (32 on a small machine) | a cap an operator sets | the built-in general agent starts none | | not read |
| Speak to a working child | no, after the response that started it | by name; a message to an ended one continues it from its transcript | a person switches to a thread and types there | not read | | a hub to steer one; `wait` returns on a result, a peer's message or a steer |
| A message from outside | no | a socket for each session, the user's alone; between tool calls, or a new turn when idle; held or refused by setting | not read | not read | JSON lines on standard input, by the program that started it | not read |
| What a message may do | data; judged at two sites | "can't answer a permission prompt on your behalf" | not read | not read | a prompt, a steer, a follow-up or an abort, by the program that started it | not read |
| A child's rights | a proved meet with the parent's; what it may ask the person is a second set | tool lists; the lead's mode; prompts go to the main session | "Subagents inherit your current sandbox policy" | its own configured permissions | | not read |
| Two writers | one writer to a tree; a tree of its own; `adopt` judged, never merged | a worktree by option; teams: "Two teammates editing the same file leads to overwrites" | not read | not read | | worktrees and other backends |
| A budget | requests reserved out of the parent's and given back | a turn limit an agent | not read | `steps` an agent | | not read |
| After the host stopped | the journal is replayed; children are told as stopped | teams: "Exiting and resuming leaves in-process teammates stopped" | not read | not read | | not read |

**What a user can do there and not here.** Go on working while children
work. Speak to a child after it started, and continue one that ended.
Start more than eight. Send a message into a running session from another
program, and have a resting session start a turn on it. See a child's
result arrive when that child is done and not when the slowest is.

**What is better here.** A child's rights are a proved narrowing, at any
depth, with what it may ask the person as a set of its own. Requests are a
budget that is conserved, not a limit that is hoped for. Two writers
cannot meet in one tree, and taking a child's work is a judged call that
never merges. A stopped tree leaves nothing of what the sandbox holds
running, and says what each child did. None of the others documents any
of these.

**An honest rank.** For what a user can do with agents today: Claude Code
first, by a distance; oh-my-pi and Codex next; opencode; then Writfold;
pi last, by its own choice. For knowing what an agent did and what it
could not have done: Writfold first. The first rank is the one a user
feels, and F3 alone accounts for most of it.

## The basis

### What was weighed

| Candidate | What it would give | Verdict |
|---|---|---|
| **Agents as workers of the harness calculus**, with a tree of lifetimes in the driver's state | `start`, `tell`, `wait`, `stop` are already its acts; every line of a child is judged by the one judge; the lifecycle is one law over a kind | **taken** |
| An actor model [1][2] | one queue an agent, one message at a time, no shared state | taken as the picture of an agent. Not taken: a queue without bound, a name that works from anywhere, a send that is lost in silence |
| Supervision as in Erlang [3] | a parent is told once, with a reason, when a child dies | taken. Not taken: restarting by itself. A restarted child spends requests nobody asked for; the parent's model decides |
| Structured concurrency [4][5] | a child never outlives the block that started it; a stop goes down, an end goes up | taken, as the tree of lifetimes. The hand-over is its one exit and is an act of its own |
| CSP [6] | a meeting of two that both wait for | it is what `spawn` then `wait` is. Not offered between siblings: a meeting can deadlock, a queue cannot |
| Session types [7] | a conversation that follows its protocol and ends | not taken. The parties are models, which no type holds to a protocol; what would check them at run time is the state machine this RFC already has. The one idea kept: each relation has a small protocol, written down and model checked |
| A calculus of names (pi, join) [8][9] | channels that are passed in messages | not taken, on purpose. A name that arrives in a message and gives the right to send is exactly a message that raises rights. Our names are paths in a tree that is fixed at each start |
| A capability calculus [10][11] | authority that moves only with a reference | not needed as a calculus: authority moves only at `start`, downwards, by a meet that is proved. Three ideas kept: the host stamps the sender, so no message can claim one; a name is no authority, so whom an agent may write to, wait for or stop is decided by the tree and never by knowing a path; and a right that is lent (the plan, the one write of a shared tree, a reservation of requests) is a move with one holder at a time, not a copy [20] |

### What the calculus lacked, and what fills it

The harness calculus has workers that are started, told, waited for and
stopped, and says of them "arrive with tasks". Three things were open.

**A lifetime.** Every started thing has an owner: the call that started
it, a turn, or the session. When the owner ends, in whatever way, its
members are stopped first. A member is moved to a wider owner only by a
hand-over, which is a judged act. (The calculus calls the operations a
term may ask for its *scope*; this RFC says *lifetime* for its own
notion, so the two are not confused.) What is started is a turn of a
child, a task or a question. An agent is not a started thing: it is what
keeps a conversation and a tree between its turns.

**One lifecycle.** `none`, `live`, `ended`, `told`, with a result that is
fixed when the thing ends: what it said, `stopped`, or `lost` when the
host stopped while it was live. The law is stated over a kind that no law
reads, so a child's turn, a task and a question are three instances and
not three models.

**`wait` on a set.** `wait(handles, deadline)` answers with exactly one
of: `ended h r` for one handle of the set, which is then told; `due`;
`woken`, when something was put into the caller's own queue. With `wait`
on one handle, "whichever ends first" is defined by no client: it must
choose whom to wait for before it knows, and in one world that child never
ends (`wait_one_cannot_first`). A poll and a timer define it only by
waking without bound, which the performance gate forbids. The empty set
is allowed exactly with a deadline, so a timer starts no process. `stop`
does not release: the result still comes once, through `wait`. A handle is
a cell, so two acts on one handle run in the order written. Only the
owner of a handle may wait for it or stop it.

### What is proved, and how far

In Lean, for any number of agents and any length of run:

| Law | Where |
|---|---|
| Started, ended and told at most once each; told only after ended; for every kind (`once_each`, `kind_blind`). That each is reached is not a law of this file: a turn ends by its bound of requests, and it is told when its owner waits or ends | [`Lifetime.lean`](2026-12-27-agents-and-messages/Lifetime.lean) |
| The result is fixed once a thing ended: a stop after a report does not unsay it (`result_fixed`) | same |
| **What it had said is kept.** A result is how the thing ended (`settled`, `unsettled`, `stopped`, `lost`) and its last word that was applied before the end. However it ended, the result carries that word, and it is `settled` only if the stop site passed a word (`words_kept`; the ground cases `report_survives_stop` and `words_survive_stop`) | same |
| What the agents of a tree hold, plus what was spent, is what the person granted, through any starts, requests, returns to whoever owns the turn then, and new grants (`fuel_conserved`, `never_more`) | same |
| A queue with the program's two steps (a request takes what waits; the delivery site's verdict delivers or returns each; a stop may fall between): every accepted message is delivered once or returned once, what is delivered is in the order accepted, at most the bound waits (`box_sound`, `delivered_in_order`, `ended_accounts_for_all`) | same |
| `wait` on one handle cannot say who ended first; on a set it can (a ground case) | same |
| Where an agent waits only for what it owns, some live agent waits for no live agent (`someone_free`) | same |
| **Rights only narrow.** Where what each agent was granted at its start is below what its starter was granted, every line that ran, in every interleaving, was within the grant of every ancestor and was passed by the judge in the world it ran in (`within_every_ancestor`) | [`OnPool.lean`](2026-12-27-agents-and-messages/OnPool.lean), on the calculus's `Pool` |
| **A message that was sent changes no verdict on a call**, if `tell` writes no cell that verdict asks (`tell_keeps_verdict`). And a verdict that asks only cells no scope writes and no refusal marks is the same after any run (`pool_frame`, `verdict_fixed`) | same |
| **What an agent is left with is fixed by what it was shown** on its own lines, in two pools with other worlds, other agents and another interleaving (`pool_local`). An agent born in the middle of a run has its projection from where it was born (`born_projects`) | same |
| A handle that is a cell of the world and is moved only by acts of the lifecycle keeps the lifecycle and its result through any run of the pool (`handle_moves_forward`) | same |

In TLA+, with bounds (two children, one call each, two turns, one message,
one crash), in [`AgentLoop.tla`](2026-12-27-agents-and-messages/AgentLoop.tla) (planned):

| Property | Invariant |
|---|---|
| An answer that has arrived can be applied, whatever the siblings do | `Unheld` |
| Each turn gives one result, and none is buried under the next turn | `OneResult`, `NoneBuried` |
| A child whose end the stop site passed is told as its report; what it had said is never dropped; nothing is told as a settled report that the stop site did not pass. Through a stop, a crash and a resume | `ReportKept`, `WordsKept`, `NoFalseSettle` |
| No child works after its owner's turn ended | `NoOrphan` |
| While the parent waits, a child it waits for can move without it | `NotStuck` |
| A message from outside enters the conversation at most once, only after the person let it through, and one the journal heard is in a queue until it was seen | `NoDouble`, `PersonFirst`, `Remembered` |

The planted mistakes of the model are today's program (`Barrier` is F3,
`CutFinished` is F2) and eleven more: one for each invariant, two for
`NoDouble` and two for `Remembered`. The probe `LostInFlight` shows what is not promised: a child
that had said nothing when the host died is told as lost and is not
started again.

**What the laws take as given, said plainly.** The outside reviewer asked
of each law which premise carries the weight. The answers:

- `within_every_ancestor`: that a child is granted no more than its
  starter was granted. `native::grants::lend` returns a meet, so this
  holds. A scope here is the grant at the start and does not change. A
  right that is *lent* (the plan, the one write of a shared tree) leaves
  the lender while the borrower holds it; that is not a subset but a
  move, and it is the judge who reads who holds it now. Its law is "one
  holder at a time" (`Calculus.Fleet`, `Calculus.Grants`), not this one.
  The relation is who *started* whom, which never changes; a hand-over
  changes who is told and who may stop, not what the child may do.
- `tell_keeps_verdict`: that `tell` writes the tail of one queue and no
  cell that the verdict on a call asks. Its weight is on that one
  declaration, to be held by a test that sends mail and compares every
  verdict on a call before and after. It is not said of the sites that
  judge the message itself (`mail-send`, `mail-deliver`, `prompt-submit`,
  `model-request`): they read it, as they must. And today's `mail`, as a
  call, does what every call does under a goal with a check: it takes the
  check's witness away, which can turn the main agent's stop from passed
  to refused and never the other way. A message that continues a child is
  a `tell` and a `start`; what the start lends is the start's to answer
  for.
  `verdict_fixed` covers few real verdicts: a `read` writes what `edit`
  asks, a refusal marks a count that the next verdict asks.
- `pool_local`: that the agent was shown the same. It does not say when
  that is so; the next section does.
- `words_kept`: that a last word is applied, as an act of its own, before
  the end is given. "What it had said" means what was applied: an answer
  is applied when the engine takes it, which is when it is in the
  journal. An answer that had arrived and was not taken when the stop
  came is withdrawn with the request, and the result says `stopped` with
  the word before it, if there was one. The model has the same step
  (`Interrupt` at "arrived"), and a replay repeats it.
- `handle_moves_forward`: that every step that touches a handle is an act
  of the lifecycle. That is what "the kernel is called where the decision
  falls" means here, and the five places that give a result today are the
  five to change.
- `someone_free`: that an agent waits only for what it owns. A handle has
  no owner in the Lean file; that only the owner may wait or stop is the
  law of `native::wait`, still to state.
- `box_sound`: that a send, a take, a verdict, a stop and an end are the
  only steps that touch a queue. A first draft had take and verdict as
  one step and was true by definition where the program is not
  ([#1835](https://github.com/writfold-dev/writfold/issues/1835)).
- `fuel_conserved`: that a grant adds to what the root holds and takes
  nothing from a reservation. Today's `renew` sets the root's budget anew;
  with a child at work in the background that would forget the child.

**Still owed on the pool:** that an agent appears only after a line of its
starter that was passed. The calculus's `born` is free and leaves no line
in the pool's journal, so this is not stated by changing `Pool`: it is a
narrower relation beside the calculus, a pool whose births are licensed
by a passed `start` line of the owner, with a map into `Pool` that
carries every law above over. Then fuel as a cell of the pool, so that
`fuel_conserved` speaks of the same steps; and the swap of two
independent lines lifted from one run to the pool.

One line of the calculus's text is to amend, with no law: it says that a
timer is a process that sleeps, and here a timer is `wait` on the empty
set with a deadline.

### What stays deterministic when order follows arrival

Arrival order makes a run depend on timing. Two things do not.

1. **A replay is the same session.** The engine sees one event at a time,
   and an event is in the journal before the engine has it. The journal's
   order is the one order.
2. **An agent's history is a function of what it was shown** on its own
   lines (`pool_local`). So the question is through which cells another
   agent can change what it is shown. They are named, and they are more
   than a first draft of this RFC said:

   | Cell | Who else writes it | Kept from mattering by |
   |---|---|---|
   | The tail of its queue | whoever may write to it | the tree relation; read only at a request border |
   | A shared tree | the one agent that holds the write | one holder at a time |
   | Its handle | its owner (`stop`) | the lifecycle |
   | The knowledge base and its plan | any agent with `kb` | the KB's own rules; this is shared on purpose |
   | Git refs of the repository | any agent that commits | a tree of its own has a branch of its own |
   | What the person approved for the session | the person, asked by any agent | shared on purpose: one person |
   | Limits of the session (children at work, tasks, the provider's slots) | every agent | a refusal or a wait that is said |
   | The witness of a goal's check | every call of every agent takes it away; the main agent's stop verdict asks it | it moves a verdict only towards refusal, and the check is run again. That it never moves one the other way is owed as a law ([#1842](https://github.com/writfold-dev/writfold/issues/1842)) |
   | Numbers of calls and results in what it is shown (`result:7`) | every agent, by taking the next number | **to change**: numbered for each agent, so that a sibling's speed is not in a child's transcript |
   | The ledger's record number printed in each result (`record=ledger:SESSION#N`) | every agent, by taking the next number | **to change**, the same case: the reference an agent is shown counts its own records, and the ledger resolves it |

   A child in a tree of its own, sent no mail, that writes no KB record
   and stays within the limits has the same history however fast its
   siblings are, once the last two rows are changed. The witness of a
   goal's check is asked only by the main agent's stop. That is a narrower
   sentence than "does not depend on its siblings", and it is the true
   one.

What does depend on timing, and is said: the order of two messages from
two senders to one agent; which of two children a `wait` on a set
answers with; who is refused when two ask for the shared tree or the last
slot. Each of these is one journalled event, so a replay repeats it.

The join stays as it is: the results of one response's `spawn` calls are
released in the order written, whichever child ends first.

## Proof obligations

Before any wiring. Each kernel is called from the one place where its
decision falls, and each law has planted mistakes that must break it.

| Kernel in `writfold-core` | Decides | Law (Lean) | Called from |
|---|---|---|---|
| `native::lifetime`, new | the next stage and the result of a started thing, over a kind: `step(handle, act)`. A handle is one turn of one agent, the pair of name and turn. A result is one of four ways to end, with the last word that was applied: `settled`, `unsettled`, `stopped`, `lost`. Why a turn ended unsettled (`asks`, `not settled`, `out of requests`, `the provider refused`) is the turn kernel's and is carried beside | `once_each`, `result_fixed`, `words_kept`, `kind_blind`; on the pool `handle_moves_forward` | where a result is given: a child's end, a stop, a resume, a task's end, an answer to a question. Today that is five places with code of their own, and F2 is one of them disagreeing |
| `native::mail`, grown | whether a message is accepted (the sender's relation to the recipient, the bound, the sender's share), what a request takes, what a verdict delivers or returns, what a stop and an end return: `post(bound, box, act)` | `box_sound`, in place of `at_end`, which is true by definition | the two mail sites, a stop, and the close of an agent |
| `native::wait`, new | what a `wait` answers from the stages of its set, the deadline and the caller's queue | to state: only for handles the caller owns; it answers `ended h` only for a handle of the set that ended and was not told, exactly one; `due` only past the deadline; `nothing to wait for` when no handle of the set is live or untold; else it waits. `wait_one_cannot_first` is why it takes a set | the `wait` call, and the join of a `spawn` |
| `native::names`, new | whether a name is a slug, and the address a new agent gets | to state: no two agents of a session, live or ended, hold one address. The premise of `HarnessMailRoute` becomes a theorem | `add_agent` |
| `native::budget`, grown | reserve for a turn, spend, give back to whoever owns the turn then; a grant that adds and forgets no reservation; a reservation that moves with a hand-over | `fuel_conserved` says it for the whole tree | as today, and at a continue and a hand-over |
| `native::grants`, unchanged | a child's scope; what is lent and given back | `within_every_ancestor`, whose premise is `lend`'s meet; a lent right comes back at the end of the turn it was lent for | as today, and `give_back` at each turn's end; `grants::child` has no caller and goes, or is named as the same function |

Models: `AgentLoop.tla` goes to `spec/` with its mistakes. It adds what
`HarnessFleet.tla` has not: an answer that arrives and is applied in two
steps, and the steps between a child's last word and its result.
`HarnessFleet.tla` keeps what it alone says (adoption, the tree, fuel).
The inbox part is the model that sitting mail planned as
`HarnessInbox.tla`.

Three things the model does not have yet, each owed before the step that
needs it:

- **A lend and a give-back** (before step 4). "Lent for a turn" with a
  parent at work beside the child, a continue that lends again, and a
  stop between the last word and the give-back are interleavings that
  `HarnessFleet.tla` has only with a parent inside `spawn`. The
  invariant: a child that rests holds nothing lent.
- **A turn that a message or a notice starts** (before steps 5 and 6),
  with the one counter of wakes that are not the person's.
- **That a replay is the same session** is argued from the driver, which
  journals an event before the engine has it, and is checked by no
  property of the model. Its evidence is a test: the acceptance of
  [#1837](https://github.com/writfold-dev/writfold/issues/1837) replays
  the journal of the scripted session and compares the transcript. It is
  owed again before step 4, for a session with a child in the
  background.

Tested and not proved: the watch on the inbox file; the provider's
streams; the order in which slots are given, held by the counted gates
under Performance; the order of tool definitions, held by a test that
a child's list is one of three fixed lists.

Sites: none is new. A message from outside is judged at `mail-send` and
`mail-deliver` as the operator's mail is. `wait`, `stop` and the hand-over
are calls and are judged at `tool-call`. What is printed keeps its
referents: an address is the path, and the universe of `agents:` is what
the reader owns and its siblings, with the count of what it may not see
printed after it.

## Design

### The tree of lifetimes

```text
session ── agent main ── its turn ── spawn call ── turn 1 of child c0 ── a question to the person
   │                        ├─ turn 1 of child c1 (in the background, owned by the turn)
   │                        └─ a task of c0's (ends with c0)
   ├─ a task of main's (the session's from its start, as background tasks decided)
   └─ (handed over) turn 2 of child c2
```

Two things are kept apart. An **agent** holds a conversation and a tree.
It exists from its `spawn` until it is closed: by `stop`, by `adopt`, by
the close of the agent that started it, or by the end of the session. An
agent that is not working rests and costs no request. An agent has at
most eight children that are not closed; a ninth `spawn` is refused with
`close one first: stop NAME`. Nothing is closed to make room. A **turn** of an agent is a
started thing: it spends requests, it has one result, and it has an owner.

- `spawn` with nothing more is today's: the child's first turn is owned
  by the call, and the call returns when that turn ends. The child then
  rests.
- `spawn` with `"background": true` returns at once with the child's
  address. The child's turn is owned by the **turn** of the agent that
  started it. That agent goes on working, may `mail` the child, and takes
  its result with `wait`.
- **A turn does not end while it owns something live.** At the stop site
  the agent is told what it still owns: wait, stop, or hand over. And
  **every end of a turn closes what it owns**: settled, not settled, held
  by a rule, out of requests, refused by the provider, stopped. What is
  left is stopped first, and each result is in the journal before the
  turn's own end. The agent reads them with its next turn. Today only an
  interrupt stops the children, which is enough only because a parent is
  inside `spawn` until they end.
- **What is lent is lent for a turn.** The one write of a shared tree,
  the plan, and the reservation of requests go to a child's turn and come
  back when that turn ends, before the child rests. A resting child holds
  nothing that another agent could wait for.
- **A tree of its own is sealed when the agent is closed, as today**, and
  `adopt` closes a resting child first. So `fleet::adopt` and its law
  (once, onto a base that did not move) are unchanged, and `spawn` then
  `adopt` works as it does now. To go on after an adopt, start a new
  child.
- **The hand-over.** The main agent may hand a live turn of a child to
  the session. Its own turn then may end. When the child's turn ends, the
  host's notice starts a turn of the main agent, under the rules that
  background tasks have for a wake, as they stand with their amendment of
  25 December (a bound of three, none after the person stopped), and
  within the allowance of the prompt, or of the goal, that started the
  work. **There is one counter for every wake that is not the person's**:
  a marked task's end, the end of a turn that was handed over, and a
  message from outside where the person's file lets one wake all draw on
  the same three for one prompt, and only the person's next prompt sets
  it anew. A child may hand over only to its own owner, one
  level up. The reservation moves with the turn: what is left goes back
  to the new owner. Nothing outlives the session.
- **Tasks stay as they were decided** ([background tasks](2026-12-23-background-tasks.md)):
  a task of the main agent is the session's from its start, a child's
  task ends with the child, and only a marked task wakes. A task spends
  no request, which is why it may outlive a turn without a hand-over and
  a child's turn may not.
- **A goal** ([a goal holds the session](2026-12-26-a-goal-holds-the-session.md))
  counts what the session owns as open work: the session waits for it and
  does not ask for the next prompt meanwhile. This changes one law there:
  `settles_only_reached_or_waiting` lets the main agent's turn end while
  a marked task or an open question waits, and must count a turn that was
  handed to the session with them.
- **Children that start children** stay as they are: a depth the operator
  sets, two by default, and requests that come out of the starter's.

### A child rests, and is continued

A child's turn ends with its last message. That message is the result of
the turn, told once. The child then rests. At most eight children work in
a session.

**Told** means: a request of the owner that carries the result has left.
A `wait` that answers `ended h r` and the notice at the border both lead
there, and neither gives the result a second time.

**To continue a child, its owner writes to it.** `mail` to a resting child
of one's own starts its next turn, with what it knew, and with a new
reservation of requests (`"requests": N`, else the default of a child).
The call's result says which happened: `delivered to its turn` when the
child was working, `started turn 2` when it rested, `not started: ...`
when no requests or no slot were left.

**Only by a message written after its last result was told.** The host
compares two numbers: the request of the owner that carried the child's
last result, and the request whose answer holds the `mail` call. A
message from an answer that came before the result was told is returned:
`its turn ended before this was read; its result is in this request`.
The return gives no result and tells nothing; the result comes once, in
its own place. So two steers in one answer are both returned, an agent
has at most one result that is not told, a name points at one turn,
and a steer that arrives a moment too late does not start a turn nobody
asked for (`NoneBuried`). Only the owner's message continues a child; a
sibling's or a program's waits in the queue for the next turn.

The kernel's handle is the pair of name and turn: one started thing, and
a second `start` of it is refused. What an agent writes is the name, and
the name stands for the one turn of that agent that is not yet told.
There is at most one, by the rule above.

**When the person writes to a resting child**, their words are a prompt
and start a turn of it. That turn is the session's, as one that was
handed over. It spends a reservation out of the root's allowance, which
the person's prompt set anew as every prompt of theirs does. Its result
is shown to the person, and the agent that started the child reads it as
a notice at its next request; the notice starts no turn. It is no wake:
it is the person's own (question 13).

In the calculus this one call is two acts: a `tell`, and for a resting
child of the sender a `start`. The start is judged where every start is,
and lends the child no more than its grant.

**A child that needs an answer.** Two designs were compared: a child that
ends with a question, and a child that blocks while its question stands.
With rest they come to the same for the child: it ends its turn with the
question (its result says `asks`, which is not `settled`), it rests with
its context and its tree, and the answer continues it. What a blocking
question would add is a child that waits for its parent while its parent
may wait for it, which is the one ring this design can form (`AskUp` in
the model). So it is not offered. What that costs, said plainly:

- a child that owns a live turn or task of its own cannot end its turn to
  ask: it waits for it, stops it, or hands it up first;
- children started together in the foreground are joined in the order
  written, so the question of the first is seen when the last has ended.
  A parent that wants questions early starts children in the background
  and waits on the set.

**The person's box is a third case and stays.** A child's request for a
permission blocks that one call until the person answers
([#552](https://github.com/writfold-dev/writfold/issues/552)), or, with
nobody there, for the bounded time sitting mail gives it. The person is
no agent and waits for nobody.

**So nothing waits without an end.** A wait is one of three: for a live
turn or task that one owns (a forest: `someone_free`); with a deadline
(`wait` on the empty set, the person's box with nobody there, a call that
waits for a slot behind calls that each have a deadline of their own); or
it is not a wait: a full queue, a tree that has a writer, a ninth child
are refused at once, and the refusal says what would free it. `wait` on a
set in which nothing is live and nothing is untold answers at once with
`nothing to wait for`: a resting child does not end.

**What a parent is told when a turn ends.** Once: how it ended, and its
last word. The lifecycle decides four ways to end and no more. `settled`:
the stop site passed its end. `unsettled`: it ended by itself otherwise,
and the turn's own kernel gives the reason beside (`asks`, `not settled`,
`out of requests`, `the provider refused`). `stopped`: by its owner, or
by its owner's end. `lost`: the host stopped while it was live. Each
carries the last word that was applied before the end, so a turn that
was stopped after it had spoken is told as `stopped`, with what it said
(`words_kept`). Nothing is started again by the host.

### One queue for each agent

| Who said it | Stamped as | How the model reads it | Starts a turn of a resting agent |
|---|---|---|---|
| The person, typing | `operator` | a prompt | yes |
| Another agent | its path | mail, data and not an instruction | a resting child of the sender: yes. Anybody else: no, it waits |
| A program outside | `program` | mail from outside, data and not an instruction | only where the person's own file says so |
| The host | `host` | a notice: a turn or a task of yours ended, few requests are left | of one's own member that was handed to the session: yes, under the bound of wakes |

**The stamp is the host's** and is never read from the text. In the terms
of [who said it](https://github.com/writfold-dev/writfold/pull/1716),
`program` has no witness, and no witness is never the operator. On the
wire the stamp is not a line before the body: the host builds an envelope
with the author as a field of its own, and escapes in the body whatever
would read as an envelope, a note of the host or a prompt. A name that a
program gives for itself is a slug and is shown as `says it is NAME`.

**Who may write to whom** is a relation of the tree, checked by the host:
an agent may write to its owner, to what it owns, and to its siblings.
The person may write to any agent, and so may a program outside, under
what holds for it. Knowing a path is not enough, and a path that is not
in the relation is answered as one that does not exist.

**A notice of the host is not mail and takes no place in the queue.** It
is the stage of a handle (`ended` and not told), read at the same border.
There are as many as an agent owns, so they need no bound, and 64
messages cannot keep a child's end from its owner. The person's words
wait in a place of their own, as today.

The promises for mail, for every pair:

- **Once.** A message that was accepted is delivered once or returned
  once.
- **Order.** One queue has one order, the order of acceptance. So two
  messages from one sender to one agent arrive in the order sent, and
  among many senders in the order the journal holds.
- **Bounded.** 64 wait at most. 16 of the places are the owner's and the
  person's alone, and of the other 48 at most 16 are one sender's. So no
  agent, and no four of them, can keep an owner from writing to its own
  child. A send past either is refused to
  the sender with `the recipient reads at its next request; put it in
  your report, or wait`. Nothing is dropped and nobody blocks. A sender
  that tries again and again spends its own requests and no others.
- **When nobody reads.** When the recipient is closed for good, what
  waits, and what its last request held, is returned to its senders, and
  a later send is refused with where to read what the agent did.
- **When it is seen.** At the border of a request: never during a call and
  never in the middle of a model's answer.
- **A crash.** An accepted message is in the journal, with its text,
  before its sender is told "queued". A resume rebuilds the main agent's
  queue from it. Children are not started again, so what waited for them
  is returned.

A message is no record of the knowledge base. It is traffic of one
session, and a session's private state stays outside the KB
([native agent RFC](2026-12-16-native-agent.md)). What must outlive the
session or reach another machine is written as a record.

### One name

| | Today | Proposed |
|---|---|---|
| An agent | a number (`agent:1`), a path (`main/c0`), a display name (`c0`, `c0#2`) | **the path**, everywhere: `read agent:main/c0`, `[mail from main/c0 ...]`, the ledger's actor. The number stays inside the engine |
| A name a model gives | anything | a slug: lower-case letters, digits, `-`; 1 to 32; a letter first |
| A second of that name | `name#2`, counted over addresses that start alike | `name#2`, counted over agents of that name under that parent, ended ones too; with slugs it cannot collide |
| A session | `--session ID` or a generated one | unchanged. Unique in a repository's private directory, which is all that local delivery needs |
| The full form | | `SESSION/PATH`, for a program: `writfold-agent send rev-7 --to main/c0 ...` |
| A machine | | no part of a name now. A session ID that a machine makes is random, so two machines do not collide; a part before it is free for later |

- **Reuse.** An address is never given twice in a session.
- **A resume** keeps every name: they are replayed from the journal.
- **A rename.** A session's title is not its name. An agent is not
  renamed.
- **A fork or a rewind** makes a new session with a new ID. Paths start
  again under it.
- **What a name permits.** Nothing by itself. To write to an agent the
  sender must hold `mail` and stand in the tree relation to it; to stop,
  to wait for or to adopt, the agent must be one's own. To read: an agent
  reads the transcript of what it owns and the results of its siblings.
  From outside, the inbox is the user's alone.
- **Who is there.** A model reads `agents:` and gets what it owns and its
  siblings: path, state (`works`, `rests`, `closed`), turn, requests used.
  A person has the rows and the picker. A program runs `writfold-agent
  agents SESSION`, which reads the journal and starts nothing.
- **A name that has ended** is refused to the sender, with where to read.

### The event loop

- **Applied on arrival.** A model's answer, a call's result, a line of the
  inbox, a key: each is one event, journalled and applied when it comes.
- **Judged one at a time.** The engine is still one function over one
  state. A verdict, its note in the judge's books and the start of what it
  passed are one step, in the journal's order, for every agent of the
  session. Only the performing overlaps: a command is a start, then moves
  of the world inside its box, then an answer that is one more event. The
  harness calculus names this as what an event loop owes ("Who meets a
  rely"), and the loop keeps it: no two verdicts are ever in progress.
- **What runs together.** The calculus's table decides, from what each
  call declares: reads together; a command that may write runs alone in
  its tree; calls in different trees together. So children with a tree
  each are fully parallel, and readers of one tree are too.
- **How many.** Four calls out at once and eight requests, by default;
  the person's file may change both. A slot is held only by a call that
  performs something (`run`, `read`, `edit`, `search`, `web` and their
  like). `spawn`, `wait`, `mail` and `adopt` are acts of the engine and
  hold none, so a parent that waits for its children never holds what
  they need. A call takes its slot at its start: after the verdict, and
  after the person's answer where the verdict asked them. A call that
  waits for the person holds no slot, since a box with a person there has
  no deadline. A call that must wait for a slot does so in the order
  written, behind calls that each have a deadline of their own.
- **Fairness.** One provider's limit is one queue served in turn, agent by
  agent, so one child's stream of requests does not starve a sibling. A
  second provider has its own.
- **A stop** of one agent withdraws its own calls and those of what it
  owns, and nobody else's.
- **A deadline.** `wait` takes seconds. A `spawn` may name `seconds`; a
  child past it is stopped and its result says what it had said.
- **A result too large** stays as it is: cut, with where the rest is.

**How many calls a response may hold.** Eight today, and the ninth refuses
all of them. A response's calls are a cost already paid. Proposed: up to
32 calls are taken; they run as slots allow, in the order written, and
the surplus waits. A response with more than 32 is refused whole, as
today's law says (`batch_refused_whole`): none runs, and each call has
its refusal as its result. A `spawn` past the eight children at work is
answered alone: `not started: eight children work; wait for one`. The
bound stays a number in the proof (`batch_bounded`).

**Which tools a child is sent.** A read-only child needs `read`, `search`,
`kb`, `skill`, `mail`: 3,090 of today's 14,660 bytes. A shorter list
costs the shared start of the request, which a provider may count as
cached. A first draft wanted every child's list to be a prefix of its
parent's; the reviewer showed that this cannot be, since grants are
fourteen independent switches and not a chain. So there are three fixed
lists, each a prefix of the next: the reading tools; those and `edit`,
`run`; those and the tools of the root. A child is sent the shortest list
that covers its grant, and the judge still refuses what the grant does
not hold. A declared profile is sent its own list in the fixed order, the
same bytes for every turn of every child of that profile. In counts, per
request and in bytes charged in full where nothing is cached: 14,660
today; 3,090 for a child that reads; about 6,000 for one that writes. The
field report in [#1066](https://github.com/writfold-dev/writfold/issues/1066)
saw no caching at all, where the cut saves 11,570 bytes on every request
of every read-only child.

### A message from outside

The design of [sitting mail](2026-12-23-sitting-mail.md) stands: one
append-only file beside the journal, a message taken once by its ID, the
journal as the way out, no socket. This RFC changes five things.

1. **Any session, not only one a program started.**

   ```sh
   writfold-agent agents               # the sessions of this work tree that run, and their agents
   writfold-agent send SESSION [--to main/c0] [--id M] TEXT    # `-` reads standard input
   ```

   `send` finds the session in the private directory of the repository it
   is run in. As sitting mail has it: `send` appends nothing when no
   sitting holds the session's journal, and for a sitting that ends
   meanwhile the order of its `closed` line in the file decides.
2. **In a session a person sits at, the inbox takes messages only.** A
   stop or an answer written there is refused and shown. The person is
   there to stop and to answer; a program is not asked.
3. **Who it is from.** `program`. A program may add `--from NAME`, a slug,
   which is shown as `says it is NAME` and decides nothing. Who a message
   is from is decided by the host, not by the writer; what the person
   trusts is read when a session starts.
4. **What it may cause.** It is data. The model may act on it within what
   the session already holds. It never answers a box and is never a
   prompt of the person. In a session **a person sits at**, a message
   from outside is held by default: the last row says `1 message from
   outside waits`, Enter on it shows it, and the person lets it through
   or drops it. Held, let through and dropped are states in the
   journal: after a crash and a resume a held message is held again,
   neither let through nor lost, and a dropped one stays dropped
   (`PersonFirst`, `Remembered`). `[outside] accept = true` in the
   person's own file lets them through unasked, and `wakes = true` lets
   one start a turn of a resting main agent. A project's file can set
   neither. A turn that a message starts is under the rules of every wake
   that is not the person's, and draws on their one counter: it spends
   from the allowance of the last prompt and does not renew it, there are
   at most three wakes of any kind for one prompt, and none after the
   person stopped. In a session a program started,
   nothing changes from sitting mail: a message is taken while the turn
   runs, the sitting ends with its turn, and what comes later is bounced.
5. **How the session notices.** The file is watched, not looked at five
   times a second: a session at rest does not wake
   ([one owner of the screen](https://github.com/writfold-dev/writfold/pull/1808)).
   Where the system offers no watch, a timer of one second.

**When the person types at the same moment.** There is one order, the
journal's. The person's words are a prompt and the program's are mail;
both go into the next request in the order the journal took them, each
in its envelope. A message never lands in the draft the person is typing,
and a key that was meant for the draft never lets a held message through:
the row is chosen first.

**How it is shown.** In the transcript: `◆ Mail(outside → main)` with
`held`, `queued`, `delivered with this request`, `dropped` or `returned`.

**What this cannot do**, as sitting mail says of itself: a program that
runs as the person, outside any sandbox, can write what the person can
write. This design does not tell the two apart; it bounds what a message
can cause and records how each came.

### Several machines

Not now, and not later as live messages. Over a link that may lose a
message, two machines cannot come to know together that one arrived
[21][22], and without a bound on delay a sender that hears nothing cannot
tell a lost message from a slow one, which is also why no protocol decides
among several machines when one may stop [12]. A request that is sent
again with a key is still possible, and every provider request is one. What this design takes from that: within one process there is one
log and nothing to agree on; from outside the process a message is an
append and a key, so sending it again is safe [13][14]; across machines the
only channel is a record that both sides can write and a sync that merges,
which the many-writers RFC designs. What must not be blocked, and is not:
a name has a session part, a session ID does not depend on a machine,
order is never taken from a clock [15], and a result may be `lost`.

## The model's side

### When to start a child

Published evidence, read on 27 December 2026:

- A system of several agents used about 15 times the tokens of a chat,
  and a single agent about 4 times; it did 90.2% better than one agent
  on its makers' research evaluation, on work that splits; "most coding
  tasks involve fewer truly parallelizable tasks than research" [16].
- Across five architectures, several agents help on work that splits and
  hurt on work that is one sequence; agents that work apart without
  speaking multiply errors by up to 17.2 [17].
- Such systems fail in 14 ways, in three groups: how the system is
  specified, how the agents fit together, and how a result is
  checked [18].
- "Actions carry implicit decisions, and conflicting decisions carry bad
  results": two children that each decide something the other must know
  give two results that do not fit [19].

So the description of `spawn` tells the model three things, and no more:

1. **Start a child for work that reads much and reports little**, and
   that needs no decision of yours while it runs: a search across many
   files, a check, a review. Its value is the context it keeps out of
   yours.
2. **Do not split one change between two children.** One writes; others
   read. Two children that must agree should be one.
3. **A child costs a fixed part before it does anything.** Today that is
   one request of about 15 kB; say so, with the number that then holds.

**What a brief must hold** [16]: the aim; what to return and in which
form; what to read and what to leave; where it ends. And what the harness
adds by itself: its address and its parent's, what it may do and ask,
what it may spend.

**What comes back.** The child's last message, exactly; what it changed,
by path; what it could not do; what it cost. A report is bound to its
invocation as today.

### Counters

No design on fashion: these are counted in our own sessions, from the
journal, before any limit is moved.

| Counter | Why |
|---|---|
| Children started a turn; of those, how many made two calls or fewer | a child that small is all fixed cost |
| A child's requests and tokens beside its parent's | what delegation costs |
| The bytes of a child's first request, by part | the fixed part |
| A report's bytes beside the tokens the child read | what was kept out of the parent's context |
| Paths a parent read again after a child's report named them | a report that was not trusted |
| Messages sent, delivered, returned; children continued | whether speaking to a child is used |
| The time a parent waited, beside the time its slowest and quickest child took | what rounds cost, and what the loop gives |
| Spawns refused, by reason; children stopped; results `lost` | where limits bite |
| Wakes that were not the person's, by what woke (a task, a handed-over turn, a message from outside), and those refused at the bound | whether one counter of three is the right size |

## Performance

Requirements, each a counted gate over a scripted session.

| What | Today | Gate |
|---|---|---|
| Work to start a child with no tree of its own | first request 28 to 34 ms after the parent's answer; processes were not counted | 0 processes started, 0 model requests before its own first |
| A read-only child's first request | 15,111 bytes | at most 4,500 bytes without a profile |
| A child beside a slow sibling | its next step waits for the sibling's answer (5.05 s late in the measurement) | its next request leaves before the sibling's answer arrives |
| Two readers beside a command | both wait for the command (6 s) | both are done before the command ends |
| Wakeups while a parent waits and nothing arrives | by reading, one every 5 ms while work is out (`drive/aside.rs`, `BEAT`) | 0 |
| Wakeups of a session at rest with an inbox | planned: 5 a second | 0 where the file can be watched |
| Bytes journalled for one message | not yet counted | measured first; then at most its text and 300 bytes, in two lines |
| A response with nine calls | one request wasted, nine calls unanswered | nine results |

## Compatibility and reversibility

Nothing is owed to earlier sessions. `spawn` without `background` returns
as today, so a model that knows nothing new loses nothing. What differs
for it: the child rests where it used to be closed, so mail from its
owner continues it where it used to be refused, and `adopt` closes it
before it takes its tree. Each step of
the rollout ships alone and can be taken back alone. The journal gains
events; a journal of an earlier release is not read by a later one, as
today.

## Alternatives

- **Keep rounds and only run calls together.** It leaves the larger half
  of F3: a child still waits for the slowest answer of each round.
- **A thread for each agent.** It gives the speed and loses the one order
  of the journal, and with it the replay. The engine stays one function
  over one state.
- **A child that blocks on a question to its parent.** See above: it is
  the one ring, and rest gives the same without it.
- **Teams of equals, each a session, with a shared list of work.** The
  published limits of such a design (no nesting, a lead that cannot
  change, members that stay stopped after a resume, two members writing
  one file) are the cost of having no tree. Not taken; the tree of
  lifetimes gives messages between siblings without it.
- **A socket for messages from outside.** The table in the sitting-mail
  RFC stands: a file loses nothing at a crash and needs no listener.
- **A call `continue` beside `mail`, and a handle for each turn**
  (`main/c0@2`), which the outside reviewer proposed against a steer that
  arrives late and starts a turn by accident. Not taken: a child is
  continued only after its last result was told, so the late steer is
  returned with the result, an agent has at most one result that is not
  told, and the agent's name is handle enough. Of the reviewer's other
  half, "what is lent is lent for a turn" is taken. A seal at each turn's
  end was taken at first and withdrawn after round 2: a turn that changes
  nothing has no commit to seal, and a second adopt finds the base moved
  by the first. `adopt` closes the child, and the kernel stays as it is
  (question 11).
- **A sender that is woken when the recipient's queue has room**, in
  place of a refusal. Not taken: it is a wait on an agent one does not
  own, which the forest forbids. The share of 16 keeps one sender from
  filling a queue, and a sender that insists spends only its own
  requests.
- **A new calculus with parallel composition.** It would be a second
  account of the same steps. The harness calculus's pool is that account.

## Evidence and tests

What was measured for this RFC was measured by scripts over a scripted
provider on the loopback. Each becomes a test of the harness, counted and
not timed:

- 1, 4 and 16 children in one response: requests in flight together, and
  that every call has a result;
- a quick child beside a slow one: the order in which requests arrive at
  the provider shows whether the quick one was held;
- readers beside a command; a stop while a sibling's command runs, with a
  child that had said its last word; `SIGKILL` and a resume;
- mail to a sibling, a niece, oneself, the parent, an ended agent, nobody;
- two children and one file, in the shared tree and in trees of their own;
- odd names: `x#2` then `x` twice, `a/b`, `..`, the empty name;
- a message from outside: written while the host is down, written twice
  with one ID, and the host killed between taking it and delivering it.

`sh check.sh lean` and `sh check.sh tlc` beside this file check the
drafts; they run in no gate until the kernels exist.

## Rollout

Each step ships alone. The order matters where it is said.

| Step | What | Issue | Size | Before it |
|---|---|---|---|---|
| 0 | The repairs | [#1820](https://github.com/writfold-dev/writfold/issues/1820), [#1821](https://github.com/writfold-dev/writfold/issues/1821), [#1822](https://github.com/writfold-dev/writfold/issues/1822), [#1835](https://github.com/writfold-dev/writfold/issues/1835) | S each | |
| 1 | The event loop, first half: `AgentLoop.tla` (planned) into `spec/`; an answer is applied when it arrives; and, of [#919](https://github.com/writfold-dev/writfold/issues/919), the part for requests: a request that an applied event asks for leaves while other work is out. Calls still run one at a time | [#1837](https://github.com/writfold-dev/writfold/issues/1837) | M | |
| 2 | The lifecycle over a kind as a kernel, called where a result is given; every end of a turn closes what it owns | [#1745](https://github.com/writfold-dev/writfold/issues/1745), [#1844](https://github.com/writfold-dev/writfold/issues/1844) | S | with or before [#989](https://github.com/writfold-dev/writfold/issues/989) |
| 3 | One name; the tree relation for mail and for reading; the envelope; `agents:` and `writfold-agent agents`; numbers of calls for each agent | [#1838](https://github.com/writfold-dev/writfold/issues/1838) | M | step 0 |
| 4 | Rest and continue; `wait` and `stop`; children in the background; what is lent is lent for a turn; `native::wait`, the grown `native::mail` and `native::budget` | [#1839](https://github.com/writfold-dev/writfold/issues/1839) | L | steps 1, 2 and 3; the model of a lend and a give-back; the replay property |
| 5 | The hand-over to the session, and notices that start a turn under the one counter of wakes | [#1840](https://github.com/writfold-dev/writfold/issues/1840) | M | step 4; the counter in the model |
| 6 | A message from outside to any session | [#1082](https://github.com/writfold-dev/writfold/issues/1082), changed | L | steps 1 and 3; the counter in the model |
| 7 | 32 calls a response; three fixed lists of tools | [#1841](https://github.com/writfold-dev/writfold/issues/1841); [#1066](https://github.com/writfold-dev/writfold/issues/1066) | S, M | step 0 |
| 8 | What is still owed on the pool: births licensed by a start, as a relation beside the calculus with a map into `Pool`; fuel as a cell; the swap | [#1842](https://github.com/writfold-dev/writfold/issues/1842) | M | the harness calculus; the swap before step 9 |
| 9 | The event loop, second half, the rest of #919: calls of different agents run together where the calculus says they are independent | [#919](https://github.com/writfold-dev/writfold/issues/919) | L | [#1678](https://github.com/writfold-dev/writfold/issues/1678), and the swap of step 8 |
| 10 | The counted gates and the counters | [#1843](https://github.com/writfold-dev/writfold/issues/1843) | M | step 1 for the first gates |

In each step the kernel and its law come first, with their planted
mistakes, and the wiring after: `native::lifetime` in step 2,
`native::names` in step 3, `native::wait` and the grown `native::mail` and
`native::budget` in step 4.

**What this changes in what is planned.**

- **dev.91.8.** [#1353](https://github.com/writfold-dev/writfold/issues/1353)
  (a child's rights are its parent's statements narrowed) is unchanged and
  comes first: the narrowing law over the pool is stated over it.
  [#951](https://github.com/writfold-dev/writfold/issues/951) is unchanged.
- **dev.92.** [#989](https://github.com/writfold-dev/writfold/issues/989):
  the tool that reads, waits for and stops a task should offer `wait` and
  `stop` over handles, so that step 4 adds children to it and no second
  pair of verbs. Its kernel takes the kind, as
  [#1745](https://github.com/writfold-dev/writfold/issues/1745) says; the
  law is in `Lifetime.lean`. A task's end is an event that arrives, so
  **step 1 must come before #989**, or a task's end is
  held as a child's answer is today.
  [#1678](https://github.com/writfold-dev/writfold/issues/1678) is
  unchanged and is needed before calls run together (step 9).
- **dev.93.** [#1066](https://github.com/writfold-dev/writfold/issues/1066)
  has its table now and a shape (step 7).
  [#1125](https://github.com/writfold-dev/writfold/issues/1125) is
  unchanged.
- **dev.95.** [#1082](https://github.com/writfold-dev/writfold/issues/1082)
  and [#1083](https://github.com/writfold-dev/writfold/issues/1083) change
  as said under "A message from outside": any session, `program` as the
  stamp, a watch in place of a timer, `agents`.
- **dev.97.** [#1086](https://github.com/writfold-dev/writfold/issues/1086)
  and [#1087](https://github.com/writfold-dev/writfold/issues/1087) are
  unchanged.
- **dev.99.** [#919](https://github.com/writfold-dev/writfold/issues/919)
  is cut in two: its part for requests is in step 1, with #1837, and
  precedes dev.92; its part for calls is step 9 and stays where it is.
  [#1088](https://github.com/writfold-dev/writfold/issues/1088) becomes
  needless as an issue of its own: `--to` is part of #1082 once there is
  one name. [#552](https://github.com/writfold-dev/writfold/issues/552) is
  unchanged; a question is a kind.
- [#1791](https://github.com/writfold-dev/writfold/issues/1791) (a second
  opinion in rounds) needs a child that is continued: after step 4.
- **Accepted RFCs.** Background tasks: its wake rules are taken for a
  handed-over turn and for a message from outside, and its bound of three
  becomes the one counter that all three draw on. A goal holds the session: one law counts
  a handed-over turn as waiting work (step 5). Sitting mail: unchanged
  for a driven sitting; an attended session gains an inbox that takes
  messages only (step 6).

## Unresolved questions

For the owner; a default is taken for each.

1. **A child in the background is owned by the turn, and a turn does not
   end while it owns something live.** Default: yes.
2. **A resting main agent starts a turn when a child it handed to the
   session ends.** Default: yes, within the allowance of the prompt that
   started the work, and never on mail from another agent.
3. **A message from outside to a session a person sits at is held for
   them.** Default: held; their own file can accept and can let it wake.
4. **A child never blocks on its parent.** Default: never; it ends with
   the question and is continued.
5. **32 calls a response, four calls and eight requests out at once,
   eight children at work in a session, eight children that are not
   closed for each agent.** Default: these numbers, the person's file may
   change them.
6. **The number leaves what a model sees.** Default: yes, the path is the
   one name.
7. **No restart by the host.** Default: none.
8. **Several machines.** Default: never as live messages.
9. **Whom an agent may write to and read.** Default: its owner, what it
   owns and its siblings to write; the transcripts of what it owns and
   the results of its siblings to read. Today any agent of a session may
   read any transcript of it and write to any path.
10. **A resting agent lives until it is closed**: by `stop`, by `adopt`,
    with the agent that started it, or with the session. Default: yes,
    and nothing is closed to make room; a ninth child of one agent is
    refused.
11. **`adopt` closes the child.** Default: yes, and the fleet's kernel
    stays as it is. The other way (a seal at the end of each turn, and an
    `adopt` of what was sealed since the last one) lets a child go on
    after its work was taken, and costs a new law for `adopt`.
12. **The goal's law counts a handed-over turn as waiting work.**
    Default: yes.
13. **The person writes to a resting child.** Default: their words start
    a turn of it that is the session's, spent from the root's allowance
    as their prompt set it; the result is shown to them and is a notice
    to the agent that started the child, which starts no turn. The other
    way: their words wait in the child's queue until its owner continues
    it, as a sibling's do.
14. **One counter for every wake that is not the person's.** Decided:
    yes, three for one prompt over marked tasks, handed-over turns and
    messages from outside together.

## References

1. C. Hewitt, P. Bishop, R. Steiger. *A universal modular ACTOR formalism
   for artificial intelligence.* IJCAI, 1973.
2. G. Agha. *Actors: a model of concurrent computation in distributed
   systems.* MIT Press, 1986.
3. J. Armstrong. *Making reliable distributed systems in the presence of
   software errors.* Thesis, KTH, 2003.
4. N. J. Smith. *Notes on structured concurrency, or: Go statement
   considered harmful.* 2018.
5. M. Sústrik. *Structured concurrency.* 2016.
6. C. A. R. Hoare. *Communicating sequential processes.* CACM 21(8), 1978.
7. K. Honda, N. Yoshida, M. Carbone. *Multiparty asynchronous session
   types.* POPL, 2008.
8. R. Milner, J. Parrow, D. Walker. *A calculus of mobile processes.*
   Information and Computation 100, 1992.
9. C. Fournet, G. Gonthier. *The reflexive chemical abstract machine and
   the join-calculus.* POPL, 1996.
10. J. B. Dennis, E. C. Van Horn. *Programming semantics for
    multiprogrammed computations.* CACM 9(3), 1966.
11. M. S. Miller. *Robust composition.* Thesis, Johns Hopkins, 2006.
12. M. J. Fischer, N. A. Lynch, M. S. Paterson. *Impossibility of
    distributed consensus with one faulty process.* JACM 32(2), 1985.
13. J. H. Saltzer, D. P. Reed, D. D. Clark. *End-to-end arguments in
    system design.* ACM TOCS 2(4), 1984.
14. P. Helland. *Idempotence is not a medical condition.* ACM Queue 10(4),
    2012.
15. L. Lamport. *Time, clocks, and the ordering of events in a
    distributed system.* CACM 21(7), 1978.
16. Anthropic. *How we built our multi-agent research system.* 2025.
    <https://www.anthropic.com/engineering/multi-agent-research-system>
17. Y. Kim and others. *Towards a science of scaling agent systems.*
    arXiv:2512.08296, 2025.
18. M. Cemri and others. *Why do multi-agent LLM systems fail?*
    arXiv:2503.13657, 2025.
19. W. Yan. *Don't build multi-agents.* Cognition, 12 June 2025.
    <https://cognition.com/blog/dont-build-multi-agents>
20. J. Boyland. *Checking interference with fractional permissions.* SAS,
    2003.
21. J. Gray. *Notes on data base operating systems.* In *Operating
    systems: an advanced course*, LNCS 60, Springer, 1978.
22. J. Y. Halpern, Y. Moses. *Knowledge and common knowledge in a
    distributed environment.* JACM 37(3), 1990.

Read on 27 December 2026 for the comparison: the published pages on
subagents, agent teams and messaging between sessions of Claude Code; on
subagents of Codex; on agents of opencode; the README and the RPC page of
pi; the README of oh-my-pi. References 1 to 15 and 20 to 22 are cited
from their standing in the field and were not read again for this RFC; 16
to 19 were. 12 was cited in a first draft for what 21 and 22 show; the
outside reviewer corrected it, and named 20.

## Decision log

- 2026-12-27: drafted from the study of agents and messages. Measured on
  v0.6.0-dev.91.7.2. `Lifetime.lean` checks with 19 planted mistakes
  refused; `OnPool.lean`, on the pool of the harness calculus (its
  `Term.lean` as of PR #1750), with 12; `AgentLoop.tla` (planned) with six planted
  mistakes and one probe.
- 2026-12-27: an outside review (Gemini Carbon, round 1), nine points and
  three ideas. Each was checked against the code before it was taken.

  | Point | Verdict |
  |---|---|
  | A held message from outside is let through or lost by a crash; the model had no held state | taken: held is journalled; `PersonFirst`, `Remembered`, two planted mistakes |
  | A message from outside could start turns without bound | taken: the bound of wakes and the allowance of the last prompt |
  | Two rows of "holds" are not so for mail that a request holds | taken, by reading: [#1835](https://github.com/writfold-dev/writfold/issues/1835), not reproduced; the queue's law now has `take` and `judge` as two steps |
  | Notices of the host share the bounded queue and can be refused | taken: a notice is a handle's stage and takes no place |
  | A sender refused at a full queue tries again without end | taken in part: a share of 16 and a refusal that says what to do; a wake on room is refused (Alternatives) |
  | A child owned by the call cannot rest; `adopt` on a resting child; a turn that ends otherwise than by a stop leaves its children; tasks are the session's already | taken: agent and turn kept apart, every end closes what it owns, tasks as decided (a seal at each turn's end was taken here and withdrawn in round 2) |
  | A steer that arrives late starts a turn and buries a result | taken as a rule (continue only after told; `NoneBuried`); the proposed `continue` call and turn handles are refused (Alternatives) |
  | `fuel_conserved` has no grant, and a hand-over loses a refund | taken: `grant` and a return to whoever owns the turn; `native::budget` grows |
  | `within_every_ancestor` is false for lent rights and after a hand-over | taken in the prose: the grant at the start and who started whom; a lent right is a move with its own law. The theorem is unchanged |
  | `verdict_fixed` covers almost no real verdict | taken: `tell_keeps_verdict` is the law for a message |
  | `pool_local` does not show that siblings do not matter; six cells through which they do | taken: the table of shared cells; numbers of calls for each agent |
  | `once_each` is "at most once"; `handle_moves_forward` and `someone_free` lean on their premises; a handle has no owner | taken: said so under "What the laws take as given"; the owner is `native::wait`'s law, to state |
  | The model said `HarnessFleet.tla` fuses a child's end with its result | taken: it does not; the sentence is corrected |
  | `Apply` let a last word count as settled before the stop site; `Tell` did not need a `wait`; `Unheld` was a liveness that a stop satisfies; removal from an append-only file | taken: `settled`, `words`, `Seal`; `Tell` under `wait`; `Unheld` as an invariant; the file is only appended to |
  | Ending with a question is weaker than blocking in three ways | taken: a result `asks`; the two costs are said |
  | Four more rings | refused as rings, with the rule that shows it: every wait that is not for an owned handle has a deadline or is a refusal |
  | A child's list of tools cannot be a prefix of its parent's | taken, with the reviewer's three fixed lists |
  | "Each call past 32 is refused" against `batch_refused_whole` | taken: more than 32 is refused whole |
  | The first half of the event loop is not alone if commands of an applied event stay held; step 4 needs step 3; kernels before wiring; the swap before calls run together | taken: the order of the rollout |
  | FLP cited for what the two generals show; ambient authority of a path; pi's RPC; "nothing running" | taken: [21][22]; the tree relation; both cells |
  | Idea: split notices from mail, authenticate the wire, gate the transcript | taken, but for the wake on room |
  | Idea: borrows for a turn, a seal for each turn, a hand-over that moves the debt | taken, but for turn handles and `continue`, and after round 2 but for the seal |
  | Idea: three fixed lists of tools | taken |

  After it: `Lifetime.lean` with 24 planted mistakes, `OnPool.lean` with
  13, `AgentLoop.tla` (planned) with twelve and one probe.
- 2026-12-27: round 2, the last, on the four points that were disputed.
  The reviewer held three of them and found seven contradictions.

  | Point | Verdict |
  |---|---|
  | Two steers in one answer: the first is returned and tells, the second starts a turn; or the result is given twice | taken: told is "a request that carries the result has left"; the return gives no result; the host compares the two requests' numbers |
  | A turn that changes nothing has no seal; a second adopt finds the base moved | taken: `adopt` closes the child, the kernel is unchanged (question 11) |
  | A session-wide bound on resting agents lets a sibling's children close one's own | taken: eight children that are not closed for each agent, and nothing is closed to make room |
  | Four senders of 16 fill a queue against its owner | taken: 16 places are the owner's and the person's |
  | A wake on room in a queue | the refusal stands; the reviewer agreed |
  | Foreground `spawn` calls hold the slots their children need | taken: `spawn`, `wait`, `mail`, `adopt` hold no slot |
  | `wait` on a resting child with no deadline never returns | taken: `nothing to wait for` |
  | `tell_keeps_verdict`: the sites that judge a message read it; a `mail` call takes a goal's witness away; a continue lends | taken in the prose: the law is of verdicts on calls; a continue is a `tell` and a `start`. Open: no law yet says that a `tell` only ever turns a verdict towards refusal |
  | Seven contradictions: the summary's one queue; a slot refused or waited for; a resting agent's end; a dropped message against `Remembered`; the count of wakes; the goal's law; a driven sitting | taken: each corrected; `Drop` and `DropForgotten` in the model |

  After it: `AgentLoop.tla` (planned) with thirteen planted mistakes and one probe
  (10,055 distinct states for the design). What is still open goes to
  the unresolved questions (11, 12) and to
  [#1842](https://github.com/writfold-dev/writfold/issues/1842).
- 2026-12-27: read by a referee of the project, who ran both drafts again
  and found one place where they disagreed, and six gaps.

  | Point | Verdict |
  |---|---|
  | The lifecycle's result (`report`, `stopped`, `lost`) had no place for what a stopped turn had said, while the model's `WordsKept` requires it; the text's list of results was wider than the kernel's | taken: a result is how it ended (four ways) and the last word applied; `words_kept`, `words_survive_stop`; three more planted mistakes, the model's `DropWords` among them; the reasons of an unsettled end are the turn kernel's |
  | The tie of a birth to a start cannot be stated on `Pool` without changing it | taken: a narrower relation beside the calculus, with a map into `Pool` |
  | A call that held a slot while it asked the person would wait without a deadline | taken: a slot is taken after the verdict and the person's answer |
  | Two shared cells were missing: the witness of a goal's check, the ledger's record number | taken: both rows |
  | "What it had said" against an answer that arrived and was not applied | taken: it means what was applied |
  | The model has no lend, no turn started by a message or a notice, no replay property | taken as owed: before step 4, before steps 5 and 6, and by the acceptance of #1837 |
  | "A handle is the agent's name"; who owns a turn that the person starts in a resting child | taken: a handle is name and turn; question 13 |
  | `wait` on the empty set against the calculus's line on timers | taken: one line of that text to amend |

  Decided by the owner's side on the same day: who a message is from is
  decided by the host, and what the person trusts is read when a session
  starts; one counter for every wake that is not the person's; the first
  step is #1837 with the part of #919 for requests.

  After it: `Lifetime.lean` with 27 planted mistakes, `OnPool.lean` with
  13, the model unchanged.
- 2026-12-27: accepted at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards).
  Reason: the referee's reading found it acceptable after one correction,
  which is in (a result keeps what a stopped turn had said); nothing in it
  opens the calculus. Owed before step 4: a lent tree in the model, the
  property that a replay gives the same state, and two rows in the table
  of shared cells. First release: v0.6.0-dev.91.7.6; the order is in
  `docs/writfold/release-plan.md`.
