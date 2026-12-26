---
rfc: "2026-12-23-background-tasks"
title: "Background tasks: a command an agent leaves running, what it may touch, what the model is told, and when it ends"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-23
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/951"
milestone: "v0.6.0-dev.92"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Background tasks

Accepted under the owner's standing approval. The view is drawn
([`docs/design/status.md`](../design/status.md#tasks),
[#950](https://github.com/writfold-dev/writfold/issues/950)) and has
waited for this. Every question has a default here, so nothing waits for
an answer.

## Summary

An agent may leave a command running and go on: a dev server, a watcher,
a long test. The owner has asked for it twice, as Claude Code has it.

- **The shape.** `run` with `"background": true` starts a task and
  returns at once with its number. One small tool, `task`, reads its new
  output, waits for it and stops it. `read task:N` reads any part of what
  was kept.
- **A task is not part of a turn.** The call that starts it returns and
  is released like any call. The task is the session's, owned by the
  agent that started it, with a start line and an end line in the
  journal.
- **Contained, always.** The same site, the same rules and the same
  answers as a `run` of that command. Never outside the sandbox. The work
  tree is read-only to it; it may write only into folders Git ignores,
  which the inventory does not walk, so no other command is blamed for
  what a task wrote.
- **Leaving it running is asked for.** An approval "for this session" of
  a command line does not cover leaving it running.
- **The model is told once.** Output is never pushed into a request. A
  task that ended is said in one note with its owner's next request, as
  mail is.
- **When the session is idle, the model is woken**, at most three times
  after the operator's last prompt, and never after the operator stopped
  a turn. It can be turned off.
- **A running task is never an outcome.** What is read from it is always
  partial, and the stop site is told that it runs.
- **It ends** by its own exit, by a stop (the agent's or the operator's),
  with its owner, with the session, or at eight hours. Nothing outlives
  the session, and a resume finds nothing running.

One new kernel, `native::task`, proved, and one model,
`spec/HarnessTask.tla` (planned: it comes with the kernel), checked, before
the engine changes.

## Motivation

`run` waits for its command, and a turn cannot end while a call runs. An
agent that needs a server either blocks on a command that never exits or
starts it with `&` in a sandboxed shell, where the harness neither sees
it nor ends it, and where it dies with that one command. Field experience
running agent flows: the second is what happens, and its output is lost.

This is an engine decision. It changes what may be running when a turn
settles, what a receipt can say, and what a stop stops.

## Behaviour

### Starting one

```json
{"command": "npm run dev -- --port 4010", "background": true, "why": "the pages under test"}
```

The call is judged where every `run` is, with the same facts and one
more: it is `lasting`. When it passes, the command starts and the call
returns at once:

```text
started: task 1 · npm run dev -- --port 4010
bound: the work tree read-only · writable: node_modules/.cache/, dist/ (ignored by Git) · network: no
read its output: task {"id": 1, "do": "read"} · stop it: task {"id": 1, "do": "stop"}
# task=1 state=running coverage=none
```

`timeout_s` is refused with `background`: a task has the session's limit,
not a call's.

### What a task may touch

| | A task | Why |
|---|---|---|
| The sandbox | Always. `outside` with `background` is refused, and so is a start where containment is not available | The harness must be able to end it and say what it could reach |
| The work tree | Read-only | A second writer would make every other command's `changes` unknown for as long as it ran |
| Folders Git ignores | Writable when the call asked `write`: the top-level ignored folders that exist at the start, at most 16, each named in the result | Build output is what a watcher and a test write. The inventory does not walk ignored folders ([#955](https://github.com/writfold-dev/writfold/issues/955)), so these writes change no other command's attribution |
| Named folders (`read`, `write` lists) | `read` as a `run`; a `write` folder outside the tree is refused | Same reason as the tree |
| The network | When asked and answered, as for a `run`. Then it shares the machine's network, and a port it opens can be reached from this machine | A dev server is for looking at |
| Without the network | No port of it can be reached from anywhere but itself | Each sandbox has a network of its own |

A task that must write tracked files (a formatter that watches) is
refused with `next: run it in the foreground`.

### Leaving it running is part of what is asked

- The box that asks about the call says so in its head (`run, and leave
  it running`) and names what the task may write and reach.
- A session approval made for a command line that was not lasting never
  covers a lasting one, and the other way round. A session approval of
  folders or of a host covers what it covers today.
- In auto mode a contained task that asks nothing but ignored folders
  starts without a question, as the same `run` would.
- With no operator, a task that would ask is refused, as a `run` is.

### The `task` tool

```json
{"id": 1, "do": "read"}
{"id": 1, "do": "wait", "seconds": 60}
{"id": 1, "do": "stop"}
```

- **`read`**: the output since this agent last read it, bounded as a
  `run`'s is (the first and the last part, the middle counted), with the
  lines it covers and whether the task still runs. Its trailer says
  `coverage=partial` while the task runs.
- **`wait`**: returns when the task ends or writes a line, or after
  `seconds` (60 if absent, 600 at most), with what `read` would give. It
  is a foreground call: Esc ends it and not the task. It exists so that
  nobody writes `sleep 30`.
- **`stop`**: ends the task and returns its end, as below.
- **`read task:1`** (the `read` tool) reads any lines of what was kept,
  as `read result:` does.
- An agent reads, waits for and stops its own tasks and those of its
  descendants. Another agent's task is `not yours`.
- Read-only calls: they need no approval and count in a batch as a read
  does.

### What the model is told, and when

- **Output is never put into a request by the harness.** The model reads
  it with a call.
- **A task that ended is said once**, in a bracketed host note with its
  owner's next request, after every result released before it, as mail
  is delivered:
  `[task 2 ended: exit 101 after 3 m 12 s · 96 lines · read: task {"id": 2, "do": "read"}]`
- The note holds no output. Several ended tasks are one note with a row
  each.
- **At a context cut** the digest lists the tasks that run, with their
  commands, as it keeps the loaded skills.
- The session's instructions gain two sentences: what `background` is
  for, and that a task's output is read and never arrives by itself.

### When the session is idle

A task can end with no turn running. Claude Code wakes the model then.
So does this harness, with bounds.

- When a task ends, no turn runs, and the last turn ended by itself, the
  host starts a turn whose prompt is the note above. The transcript shows
  it as the host's, not the operator's.
- **At most three wakes after the operator's last prompt.** After the
  third, notes wait for the operator, and the row says so.
- **Never after a stop.** If the operator ended the last turn with Esc,
  nothing starts until they press Enter; the note waits.
- **Never with no operator.** A sitting a program drives ends with its
  turn, and its tasks with it.
- Only a task of the main agent wakes. A child's tasks end with the
  child.
- A woken turn is a turn: every rule, gate and stop applies, and it has
  a turn's bound of requests.
- **What it costs:** model requests nobody typed for. With the bound,
  at most three turns. `[tasks] wake = false` in a harness file turns it
  off (a project's file can turn it off and not on); then a task that
  ended is a row and a note for the next prompt.

### A running task is not an outcome

- **What is read from a running task is partial.** Its trailer is
  `coverage=partial`, it never meets a `saw:` requirement, and it is
  never gate credit (`run_never_credits` already says that of every
  command).
- **The stop site is told.** The facts of a turn's end hold, for each
  task of the agent that runs, `task.running:<id>`. A stop rule may
  refuse a turn's end on it; the default flow does not.
- **A turn that ends with tasks running says so**: `settled · 2 tasks
  still running`, in the turn's last host row and in a driven sitting's
  host line.
- **A task's exit is never the turn's.** A turn settles by its own stop,
  as today. Nothing a task later does changes an ended turn.

### When it ends

| By | Said |
|---|---|
| Its own exit | `exit N` |
| The agent's `stop` | `stopped by <agent>` |
| The operator: `x` then `y` on its row | `stopped by you`. The target is fixed by identity at `x` |
| Its owner's end: a child that reports, fails or is stopped | `ended with <agent>`. The spawn's result names each such task and how to read it |
| The session's end, or `/clear` | `ended with the session` |
| Eight hours (`[tasks] hours`, at most 24) | `stopped at the 8 hour limit` |

- **Esc ends the turn, its calls and its children. It does not end the
  main agent's tasks.** A server that was left running on purpose should
  not die because one turn went wrong. The rows stay under the idle
  prompt with `x`. A child's tasks do end, with the child.
- Every end stops every process of the task (the sandbox ends with it)
  and writes the end line. A task that could write gets the inventory a
  stopped `run` gets ([#529](https://github.com/writfold-dev/writfold/issues/529));
  it covers the observed tree, which the task could not write.
- **The receipt of an end**: how it ended, when, lines and bytes written,
  what it was bound to, and `changes: none in the observed tree (it was
  read-only); ignored folders are not observed`.
- **Output kept**: as a `run`'s, the first part up to the retention limit
  and the last 48 KiB, the middle counted. A task is not stopped for
  writing much.

### Resume

Nothing of a task survives the process. A resumed session finds no task
running. For each task the journal shows as started and not ended:

- one note with the first request: `[task 1 (npm run dev) was running
  when the session ended. It is not running now.]`;
- it is counted with the uncertain calls when it could write or reach
  the network (`native::stopped::uncertain`), and not when it was bound
  read-only with no network;
- its number is never used again.

### Limits

| | Default | Where |
|---|---|---|
| Tasks running in a session | 4 | `[tasks] session` |
| Tasks running for one agent | 2 | `[tasks] agent` |
| A task's life | 8 hours | `[tasks] hours` |
| Wakes after the operator's last prompt | 3 | `[tasks] wakes`; `wake = false` |
| `wait` | 60 s, at most 600 | the call |

A project's file can lower each and cannot raise one. A start past a
limit is refused with the tasks that run and `next: stop one`.

### Children and budgets

- A child with `shell` may start tasks, within the agent's and the
  session's limits. A read-only child cannot.
- A child's tasks end when the child ends, in every way a child ends.
  With [#1064](https://github.com/writfold-dev/writfold/issues/1064), a
  spawn stopped by an interrupt names its child's tasks in the same
  result.
- A task spends no fuel: fuel is model requests
  ([#525](https://github.com/writfold-dev/writfold/issues/525)), and a
  task makes none. `task` calls are calls. A woken turn spends the
  session's requests like any turn.
- A child in a tree of its own: the task sees that tree, read-only, and
  its ignored folders.

### What an existing setup can notice

`run` takes `background`. A new tool, `task`. Rows under an idle prompt.
A turn may start by itself after a task ends, up to three times.

## Proof obligations

Formalization first. `native::task` and its proofs, and the model, land
before the engine or the tool changes; nothing calls the kernel until
then.

### Kernel: `crates/writfold-core/src/native/task.rs`

Total functions, proved in `proofs/Calculus/Task.lean`, each linked by
its `*_implements`.

```text
start(call: Asked, admitted: run::Admit, lasting_cover: bool,
      live: {agent, session}, limits) -> Start(Bound) | Refuse(Why)
ends(task, event) -> Keep | End(How)        event = Exit | Stop(id) | OwnerEnded(agent) | SessionEnded | Clock
tell(ended: Set<Id>, told: Set<Id>) -> Set<Id>
cover(running: bool, run_cover) -> Cover
wake(idle, untold, last_end, wakes, limit, operator, owner_is_main) -> Wake | Wait
```

| Law | Says |
|---|---|
| `task_within_run` | `Start` only if `native::run::admit` admits the same call. A task reaches nothing its foreground `run` would not: same site, same rules |
| `task_always_contained` | Never `Start` for a call that asked `outside`, or where containment is not available |
| `task_tree_read_only` | The bound of a `Start` never holds the work tree or a named folder as writable; its writable places are a subset of the unobserved folders the host named |
| `lasting_needs_its_own_yes` | A session cover made for a call that was not lasting never passes a lasting one (`native::approval`'s cover gains the bit, and `cover_same_reach` is restated with it) |
| `limits_hold` | `Start` only below both limits |
| `stop_names_identity` | `Stop(k)` ends task `k` and no other; a number is never used twice |
| `owner_end_ends` | `OwnerEnded(a)` ends every task `a` owns; `session_end_ends` every task |
| `told_once` | `tell` gives exactly the ended tasks not yet told; a task told is never given again |
| `running_is_partial` | `cover` of a running task is never whole or complete, so with `unknown_never_saw` it never meets a `saw:` requirement |
| `wake_bounded` | `Wake` only while `wakes < limit` |
| `no_wake_after_stop` | Never `Wake` when the last turn was ended by the operator |
| `wake_needs_operator`, `wake_needs_untold`, `wake_only_main` | Never `Wake` with no operator, with nothing untold, or for a child's task |

Mutants, each killed by a named theorem: `Start` for `outside`; the tree
writable; a foreground cover passing; a limit off by one; `Stop` by place
in the list; a child's task kept after its owner; `tell` giving a told
task; a running task covering whole; a fourth wake; a wake after a stop.

`native::turn`, `native::batch` and `native::run::attribute` do not
change. The starting call returns and is released by the laws that hold
today. `native::stopped::uncertain` is asked for a task as for a call.

### Model: `spec/HarnessTask.tla` (planned)

A root and one child; three tasks; an operator who prompts, stops a turn
and stops a task by its row; a clock; a crash and a resume. Steps: start,
write, exit, the agent's stop, the operator's `x` then `y`, a child's
end, an interrupt, a turn's end, a request (which delivers notes), a
wake, a crash, a resume.

| Invariant | Says |
|---|---|
| `NoOrphanTask` | No task is live whose owner has ended, and none after the session's end |
| `ToldOnce` | An ended task is in at most one note |
| `ToldAtBoundary` | A note goes with a request, never between a call's dispatch and its result |
| `StopByIdentity` | The task ended by `y` is the one that was focused at `x`, or none if it has ended since |
| `OneEnd` | A task has one end line, and its number is never used again |
| `LimitsHold` | Never more than the agent's and the session's limits |
| `WakeBounded`, `NoWakeAfterStop` | As the laws |
| `RunningNeverSettles` | No ended turn's record holds an outcome for a task that ran when it ended |
| `ResumeNoneLive` | After a resume no task is live, and each open one is told once |
| Liveness | Every ended task is told, if its owner makes another request; else it is in its parent's spawn result |

Mutants (each must fail): `KeepOnOwnerEnd`, `TellTwice`, `PushMidCall`,
`StopByPlace`, `WakeUnbounded`, `WakeAfterStop`, `ResumeRunning`,
`OutcomeWhileRunning`. Probe: a task that ends during an interrupt.

`spec/HarnessFleet.tla` is read against it: `NoOrphan` there is about
agents and stays; a child's end now also ends its tasks, which is this
model's.

### Tested and unproved

Starting and ending the process; that no process of a task is alive
after each kind of end and after the harness is killed (a test that kills
it); the output kept; the journal's two lines, the start written before
the process starts; which folders Git ignores; the sandbox binding the
tree read-only with those folders writable. **Noninterference:** a
session that starts no task sends the same requests and writes the same
journal as before.

- **Referent:** a task's row and receipt name the command, the agent, the
  bound and the times. `coverage=partial` names what was not read.
- **Universe:** the tasks this session started. After a resume the
  remainder is printed: which were running and are not.
- **Site:** `pre-tool-use` for the start, as for `run`. The stop site
  gets `task.running:<id>`.

## Design

- `crates/writfold-harness/src/engine/tasks.rs` (new): the roster, the
  notes, the wake; `event.rs`: `TaskStarted`, `TaskWrote`, `TaskEnded`,
  `Command::StopTask`. The engine asks `native::task` and holds no other
  decision.
- `apps/writfold-agent/src/tools/run/` : `background` in `args.rs`; the
  supervisor keeps a task's process and drains it; `tools/task.rs` (new).
- `crates/writfold-runtime/src/contain/sandbox.rs`: the tree read-only
  with named folders writable, which its `more.write` list already
  expresses.
- `apps/writfold-agent/src/journal/`: the two lines.
- `standings.rs`: the `[tasks]` table.
- The view is #950 and changes nothing here.

## Compatibility and reversibility

None owed. Without `background` nothing changes.

## Alternatives

- **A separate tool to start a task.** Two ways to run a command, judged
  at one site, drift apart. A flag keeps one.
- **Only `read task:N` and a stop flag on `run`.** A `run` with no
  command is a strange call, and `wait` has no home.
- **Let a task write the tree.** Then every command that runs beside it
  ends `changes unknown`, and #954's rule (a command is not blamed for
  what another program wrote) would have nothing to stand on.
- **A task outside the sandbox.** The harness could not promise to end
  it.
- **Esc ends tasks too**, as #989 first said. A stop should stop what the
  agent is doing; a server left running on purpose is not that, and it
  can write nothing that is observed. The row has `x`.
- **No wake.** The safest and what the first draft of #951 implied. Then
  a long test that fails while the operator is away is found an hour
  later. The owner asked for what Claude Code does; the bound and "never
  after a stop" are what make it safe to take.
- **Wake without a bound.** A task that ends wakes a turn that starts a
  task that ends: requests with nobody watching.
- **Push new output into the next request.** It changes what a request
  holds by something the model did not ask for, and breaks the stable
  start of a request (#912).
- **Tasks that outlive the session.** Out of scope, as #951 says.

## Evidence and tests

The proofs gate and the model before the engine. A scripted session: a
server started with the network, read by a second command, stopped; the
journal has the start and the end. A test kills the harness and finds no
process. Golden frames are #950's.

## Rollout

| Issue | What | Needs | Release |
|---|---|---|---|
| [#951](https://github.com/writfold-dev/writfold/issues/951) | This RFC; `native::task` proved; `spec/HarnessTask.tla` (planned) checked | nothing | v0.6.0-dev.92, in its claims run |
| [#989](https://github.com/writfold-dev/writfold/issues/989) | The engine, `background` on `run`, the `task` tool, the journal, the wake | #951; #954 and #955 in first | v0.6.0-dev.93 |
| [#950](https://github.com/writfold-dev/writfold/issues/950) | The rows and the count | #989 | v0.6.0-dev.93 |

## Unresolved questions

Each has a default, taken.

1. **Owner: waking the model when a task ends while the session is
   idle.** Taken: yes, at most three times after the last prompt, never
   after a stop, off with one key.
2. **Owner: Esc and the main agent's tasks.** Taken: Esc does not end
   them; `x` on the row does.
3. **Owner: a dev server in the operator's browser.** It needs the
   network asked and answered for the task. Taken: that is the way; no
   narrower "this machine only" rung is added now.
4. **Whether sixteen ignored folders are enough**, and whether nested
   ones are needed, is measured in #989 on three real projects.

## Amendment, 25 December 2026: waiting for an outside job, and being woken

Field experience: an agent opened two pull requests and had nothing left
to do but wait for their checks. The operator could not tell whether it
worked, waited or had finished, and had to ask. The agent said it would
watch; nothing was watching. What it asked for: register the checks as
something it waits for, go on with other work, and be resumed when they
end.

**Decided: no new kind of thing.** A wait is a background task whose
command watches (`gh pr checks 41 --watch`) and which the agent marked,
at its start, as one whose end wakes it. There is no `watch` tool, no
roster of waits, and no code in the engine that knows a forge. This
changes three things the RFC said above, and adds five small ones:

- **Only a marked task wakes** (it was: every task of the main agent).
- **A wake for a wait the operator was there for is not counted**; the
  bound of three is on waits started while they were away.
- **In `open` a task is not contained**, as no command is there.
- `wait` can wait for the end alone; the call's `why` is kept; five
  words say whose move it is; a title and a bell; a switch that is a
  setting.

Two of these are in the kernel and ride the proof run this RFC's laws
already have. The pictures are
[docs/design/waiting.md](../design/waiting.md) (#1488); each thing they
assume is [answered below](#the-pictures).

### 1. The watching command, step by step

Read against this RFC and the code built for it (`native::task`,
`engine/tasks`, `tools/run/tasks.rs`, `tools/run/leave.rs`).

| Step | As built | What breaks | The smallest change |
|---|---|---|---|
| Sign-in, in `confirm`, `auto`, `flow` | A task is contained: the home folder is hidden and no sign-in is inside | `gh` finds no token. A token in the system keyring cannot be reached from a sandbox at all, and `outside` with `background` is refused | None in the engine. The refusal's `next:` names the three ways that work: the sign-in's folder as a `read` folder with `GH_CONFIG_DIR` (asked every time, as any sign-in place); `GH_TOKEN` through `[run] env`, the operator's own choice; or the same command in the foreground with `outside` and `timeout_s` up to 3600 |
| The network, same modes | Asked with the lasting box; an answer for a foreground call does not cover a lasting one | Nothing. One box for each watcher, when the wait is registered and the operator is there | None. That box now also says `its end wakes the agent`: it is the yes the later wake stands on |
| `open` | The task is still contained, or refused where the free run makes the call `outside` | In the one mode where every other command has the operator's sign-ins the watcher has none, and `open` refuses for a missing setting, which it promises not to | **Kernel.** In `open` a task starts as a command does there: not contained, nothing asked (`task_contained_or_open`) |
| Eight hours | The clock counts the time the machine sleeps | A check still queued the next morning | None. `[tasks] hours` goes to 24, and a watcher started again costs nothing, because the outside service keeps the truth |
| Three wakes | Counted from the operator's last prompt | One pass, one failure and one repair use them up, before a second pull request is merged | **Kernel.** A wake is counted only for a wait that was started in a woken turn (2, below). `[tasks] wakes` in the operator's own file, at most 12 |
| Who pays, what stops a loop | The operator's plan; a woken turn has a turn's bound of requests | A loop needs a woken turn to start the next wait, and those are the counted ones | None beyond the line above. A prompt site may refuse a woken turn; then nothing wakes until the operator speaks |
| Exit codes | The note says `exit 1` and holds no output | `gh` exits 1 for failed checks, for a lost connection and, at once, for a branch whose checks have not appeared yet | None in the engine: the turn reads the last lines. The guide names the three |
| A flaky network, a laptop that slept | The watcher exits, or goes on at its next poll; past eight hours it is `stopped at the 8 hour limit` | A wake is spent to start it again | None. A watcher that tries again is the command's business |
| Output | The first part and the last 48 KiB are kept; a watcher that prints its table every ten seconds writes some 40,000 lines in eight hours | `task wait` returns at the first new line, so a model that waits on a talking watcher asks every ten seconds | `wait` takes `"until": "end"`: only the end, its time or Esc returns it |
| A session closed and resumed while the outside job ran on | The task ended with the session; the resume says once that it was running and is not | After a cut or a resume the agent no longer knows what it meant to do next | The task keeps the call's `why` (3, below). The agent starts the watcher again, and it reports the state the job has now |
| A child that waits | A child's tasks end with the child and never wake | A child can only call `wait`, 600 s at a time | None. A child reports "opened, checks pending" and the main agent holds the wait; or it waits with `"until": "end"`, one request each ten minutes |

### 2. The mark, and the bound

```json
{"command": "gh pr checks 41 --watch --interval 60", "background": true, "wake": true,
 "network": true, "why": "the checks of pull request 41; then merge it and rebase 42"}
```

- **`wake` is said at the start and not later**, by the agent, as an
  argument of the call that is judged and shown. Left out, the task is
  not waited for: a dev server that dies is a row and a note with the
  next prompt, and wakes nobody. (The RFC above woke for every task of
  the main agent. A server would then make every idle session say
  `waiting`.)
- The mark is the engine's from then on: it is in the start line of the
  journal, and whether a session waits is read from it and from nothing
  the model writes.
- Where a box is shown for the start it says so: `run, leave it running,
  and wake the agent when it ends`.
- `"wake": true` without `background`, from a child, or in a sitting
  with no operator is refused with its reason.

**The bound.** Three wakes after the last prompt stop a loop and also
stop honest work: a pass, a failure and a repair are three. What makes a
loop is a woken turn that starts the next wait. So:

- A task remembers how it was started: in a turn the operator's prompt
  began (**attended**), or in a woken turn.
- **The end of an attended wait always wakes** (when a wake is allowed
  at all: a terminal, nothing running, the last turn ended by itself,
  the operator not typing). The operator was there when
  it was registered, and each can end only once.
- **The end of a wait started in a woken turn wakes while fewer than
  `wakes` such wakes happened since the operator's last prompt.** Three
  by default.
- An operator who says "open these four and merge each when its checks
  pass" gets four free wakes for the four waits registered then, and
  three more for what a woken turn had to wait for again after a rebase
  or a repair.
- It still ends: attended waits are started only while an operator's
  turn runs, which has a bound of requests, and the others are counted.

**All and any** are the shell's: `gh pr checks 41 --watch && gh pr checks
42 --watch` ends when both passed or one failed; `wait -n` ends at the
first. One task, one wake. An agent has two tasks.

No polling by the model: the process polls; the model is told once.

### 3. No declared wait: the call's `why` is the label

A declared wait, with what the agent waits for and what it will do then,
would be a second roster with its own ends, telling and resume. What it
would hold is here already:

- **What it waits for** is the command, on the row.
- **What it will do then** is the call's `why`, in the agent's own words.
- The task keeps its `why`: in the start line of the journal, on the
  opened row, in the end note (`[task 2 ended: exit 0 after 14 m · 96
  lines · you said: the checks of pull request 41; then merge it and
  rebase 42 · read: …]`), in the digest of a context cut and in the
  resume's note. It is the model's text, shown and returned as such; the
  engine decides nothing by it.

So the plan survives a cut and a resume and the operator can read it.

### 4. What the turn does, and how the result is given

- **The turn goes on or ends, as the agent chooses.** It is never held
  open. With work left it goes on, and an end is told with its next
  request, after every result in it. With none left it ends (`settled ·
  1 task still running`), and the end of a marked task starts a turn
  whose whole prompt is the note.
- **Several ends are one note** with a row each, in the order of their
  end lines, and at idle one wake. It is counted if any of them is a
  counted one.
- **The operator is typing.** The wake waits only while they are at it:
  a key came within the last 60 seconds and there is text in the prompt
  box, or a list or a screen is open. What they send then carries the
  note. After 60 seconds without a key the agent is woken and the draft
  stays in the box, untouched: a forgotten half sentence does not stop a
  merge sequence overnight. An open question or permission box holds
  the wake for as long as it is open.
- **A prompt sent in the second the wake begins.** The engine takes one
  event at a time, in the order the journal holds. If the prompt is
  first, it begins the operator's turn and carries the note; the wake
  then finds a turn running and starts nothing. If the wake is first,
  the woken turn has the note, and the prompt is a message to a running
  turn: it is given at that turn's next step, once and in order, as
  `spec/HarnessSteer.tla` holds. Either way the note is in one request
  (`told_once`), the prompt in one, and nothing is lost or said twice.
  A message sent or queued is the operator's prompt and sets the count
  back to none.
- **Esc** in a woken turn stops it as any turn, and nothing wakes until
  the operator sends a prompt. Esc at the idle prompt ends no task. `x`
  then `y` on the row ends the watcher only: the outside job goes on,
  and the operator's own stop wakes nobody.
- **`/new` and `/clear`** end the session's tasks (`ended with the
  session`); nothing is told to a conversation that is gone.
- **Exactly once.** `told_once` and `ToldOnce` hold it. An end is told
  when the note or the result that says it is released into the
  conversation, which the journal keeps; a request that fails is sent
  again with it.
- **A crash between the end of the job and the wake.** If the end line
  was written, the resume tells it with the first request. If not, the
  task is `Lost` and the resume says that it was running and is not. A
  resume never wakes. For an outside job nothing is lost: the watcher
  run again gives the job's state.

### 5. What the operator sees

Five words, each a function of the engine's state and of nothing the
model said. Exactly one holds, or none.

| Word | Exactly when | Whose move |
|---|---|---|
| `asking` | A permission request or a question is open for the operator | Yours |
| `working` | Not asking, and a turn runs, while something runs beside the main turn (a child, a task) | Nobody's |
| `waiting` | No turn runs, and it goes on by itself: a marked task of the main agent runs whose end would start a turn if it came now; or an end waits only for the operator to stop typing (`waiting · goes on when you pause or send`, 60 seconds at most) | Nobody's |
| `held` | No turn runs, and something waits that will **not** go on by itself: an end that is not yet told and will not wake, or a marked task whose end would not wake. It says why and what to do: `held · 3 wakes used · send a prompt to go on`; `you stopped the last turn`; `waking is off` | Yours |
| `idle` | No turn runs, a task that is not marked runs, and nothing is owed: `idle · 1 running` | Yours |
| no word | Nothing beside the main turn. The working line and the box say the rest, as today | |

- **A plain turn with nothing in the background has no word**, as drawn.
- **`held` is the case that must be plain.** After the last counted
  wake, or after a stop, a job may still run while nothing will resume.
  That is not `idle`: it has the tone of what is owed, and the bell.
- `waiting` says the count once a counted wake was used: `waiting · 2
  of 3 wakes left`.
- **Of the six states that were suggested**: local commands and outside
  jobs are one thing, a task, with a row each; child agents have their
  rows; "waiting for a dependency" is `waiting`; "finished, not looked
  at" can exist only while nothing wakes, and is `held`; idle is `idle`
  or no word. No count of a kind stands on the line: the rows are the
  count.
- **A row** says `running` or how the task ended, then the last line it
  wrote, which for a watcher is its newest report. The engine does not
  read that line.
- **A woken turn** starts with the host's row: `◆ task 2 ended: exit 0`,
  and for a counted wake `· woken, 1 of 3`.
- **The terminal's title** is `<folder> · <word>` while a word stands,
  `<folder>` else; set when it changes, given back at exit.
- **One bell** (`BEL`) when the session comes to `asking` or `held`
  after a minute without a key. Never when a wake starts. `[screen]
  bell = false` turns it off. No desktop notification: terminals take
  three different forms, and a bell marks the tab in all of them.

<a id="the-pictures"></a>
**What the pictures assume**, by their numbers. Where one is changed,
this text holds.

| # | They assume | Here |
|---|---|---|
| 1 | A call named `Watch`; watches numbered apart from tasks | **Changed.** `run` with `background` and `wake`. One kind, one numbering, a task's limits. The rows are agents, then tasks |
| 2 | A watch knows its parts (`9 of 16`) and how it ended (`passed`, `2 failed`) | **Changed.** That needs code for each forge. The state is `running` or the exit; the last line of output stands where the count was |
| 3 | An end wakes only when no turn runs, three times at most, never after a stop; several ends are one wake | **Kept**, with the count of section 2: attended waits are free |
| 4 | The harness knows which tasks are waited for; the agent may say it at the start | **Kept**: `wake`, at the start, not waited for when left out |
| 5 | The first row of a woken turn is the host's; a dim row counts the wakes | **Kept.** The count is shown for counted wakes only |
| 6 | A job that ends while you type wakes all the same; sending resets the count and ends no watch | **Changed in its first half.** The wake waits while a key came within the last 60 seconds, with the word `waiting · goes on when you pause or send`; then the agent is woken and the draft stays as it is. The second half is kept |
| 7 | After the last wake nothing starts by itself; what ends is told once with the next prompt | **Kept.** The word there is `held`, not `idle` |
| 8 | An ended row stays until the next prompt | Kept |
| 9 | `x` then `y` ends the watching only, and wakes nobody | Kept |
| 10 | `esc` while it waits ends no watch | Kept |
| 11, 12, 13 | Eight rows before the fold on a tall terminal; ages in whole minutes; a short terminal shows the list on `↓` | Kept. They are the look's |

### 6. Authority after a wake

A woken turn is a turn. It holds what the session holds and no more, and
nothing is given because it was woken.

| Mode | A merge or a push in a woken turn |
|---|---|
| `confirm`, `auto` | Asked. The box waits for the operator as long as it takes: the word is `asking`, the bell rings once, nothing wakes while it is open |
| `flow` | A push of a branch the session made is covered if the operator answered for that branch in this session. A push to a default or protected branch and `gh pr merge` are asked, as above |
| `open` | Runs, nothing asked: that is the mode, and it is on the screen. Bounded by the count, each turn by a turn's requests |

- **A yes given earlier is still good, exactly as far as it reached.** A
  session answer names a command's words, a folder, a host or a branch,
  and was given for the session, not for a turn. A wake widens none and
  withdraws none. An operator who wants every unattended step asked uses
  `confirm`.
- **An unanswered question is never a yes**, by time or by a wake.
- The wake's prompt is the host's note and holds no output, so nothing a
  job printed arrives as an instruction. What the turn then reads of the
  task is a command's output, as always.
- With no operator there is no wake.

### 7. Evidence by layer

| Layer | Holds already | New |
|---|---|---|
| `native::task`, `Calculus.Task` | `no_wake_after_stop`, `operator_stop_never_wakes`, `wake_needs_operator`, `wake_needs_untold`, `wake_only_main`, `not_started_never_wakes`, `told_once` | **`wake_only_marked`**: never a wake for a task started without `wake`. **`wake_bounded`, restated**: a wake for a task started in a woken turn only while the counted wakes are below the limit; **`free_wake_was_attended`**: a wake that is not counted is for a task started in a turn the operator's prompt began. **`task_contained_or_open`** in place of `task_always_contained`: a start that is not contained only where the session holds the free run, never by an answer or a cover; `task_tree_read_only` for contained starts. Mutants: an unmarked task wakes; a task of a woken turn wakes uncounted; an answer starts a task outside |
| `spec/HarnessTask.tla` (planned) | `NoWakeAfterStop`, `ToldOnce`, `ToldAtBoundary`, `ResumeNoneLive`, a crash and a resume | A task carries `marked` and `attended`; a start in a woken turn is a step. `WakeBounded` is restated over counted wakes; `WakeOnlyMarked`; and that the wakes after one prompt are at most the attended waits plus the limit. Mutants `WakeUnmarked`, `FreeWakeFromWoken` |
| Tests only | | The words: over generated engine states at most one holds; `waiting` holds if and only if ending a marked task then starts a turn, and `held` if and only if it does not or an end is untold (the engine is asked, not a copy of the rule). The 60 seconds, with a given clock: a draft and a key 59 seconds ago hold the wake, 61 do not, and the draft's bytes are the same after. A prompt and a wake in either order: one note, one prompt. `wait` with `until`. The `why` in its five places. Title and bell from a recorded screen. In `open` a task ends with its process group; a program that leaves its group does not, and the guide says so |

`crates/writfold-core` changes: two fields of a task and the laws above,
in a kernel that is not merged yet. That needs **no proof run of its
own**; it is part of the run that takes this RFC's laws, and the model
is checked again there, which it is owed anyway.

### 8. What others do

Read from their public pages and repositories on 25 December 2026.

| Tool | What it has | What goes wrong there |
|---|---|---|
| Claude Code | Background shell commands with a task number; a `Monitor` tool that gives the model each line a script writes (5 minutes by default, 30 at most); wakeups the model schedules for itself, 1 minute to 1 hour; one footer count over shells, monitors, agents and schedules; a desktop notification in three terminals. A resume does not start commands or monitors again [1][2][3][4] | Its tracker holds reports of an end that never starts a turn, of the model waiting in a loop of short sleeps, of notices that cancel a permission prompt, and of notices that arrive after `/clear` [5] |
| Codex CLI | Background terminals, listed by `/ps`, with a footer count. The model polls them; nothing wakes it at idle. A `notify` program and terminal notifications for a turn's end and an approval [6][7] | Polling spends requests and the plan; requests for a wake at an end are open [8] |
| opencode | Its shell tool takes `background`, and such a call tells the session when it ends, with no time limit unless one is given [9] | Reports of a job that wakes a session its operator had interrupted or archived, and of a state that stays "running" [10] |
| pi | None, on purpose: its author's post says to use tmux. An extension can send a message that starts a turn [11][12] | The wake, its bound and what is shown are each user's own code |

Taken: the wake (Claude Code, opencode). Not repeated: a wake after a
stop or over the operator, a wake without a bound, output put into the
conversation line by line, polling by the model, and a state on the
screen that the engine does not hold.

[1]: https://code.claude.com/docs/en/interactive-mode
[2]: https://code.claude.com/docs/en/tools-reference
[3]: https://code.claude.com/docs/en/scheduled-tasks
[4]: https://code.claude.com/docs/en/terminal-config
[5]: https://github.com/anthropics/claude-code/issues
[6]: https://developers.openai.com/codex/config-advanced
[7]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/bottom_pane/unified_exec_footer.rs
[8]: https://github.com/openai/codex/issues
[9]: https://opencode.ai/docs/tools/
[10]: https://github.com/anomalyco/opencode/issues
[11]: https://mariozechner.at/posts/2025-11-30-pi-coding-agent/
[12]: https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/extensions.md

### 9. The order, and what is left before tasks can be switched on

The stack (#1183, #1185, #1186, #1188, #1195) is built and switched off
by a constant. What is left:

1. **Its own owed list**: the model checked again with its three later
   invariants, all fourteen model mutants (two were never run), and the
   calibration of 74 kernel and core mutants.
2. **It is a day behind `main` and conflicts in 46 files**, among them
   the approval kernel, the extracted proofs, the journal's codec and
   the status line, which is three columns now and has no counts.
3. **The re-architecture removes what its kernel stands on.** dev.91.8
   replaces `run::admit`, `Approved`, the grants and the four cover
   functions; `task::start` and the `lasting` bit are written over the
   permit there and proved in that run. dev.91.6 and 91.7 move the view
   and the modules the rows and the tool live in.
4. **This amendment**: the mark and the count; the law for `open`;
   `wait` with `until`; the kept `why`; the words, the title and the
   bell; `next:` on the refusal; and a switch that is a setting,
   `[tasks] on`, in the operator's own file.
5. A second review of the sandbox part, and the measure of ignored
   folders on three projects that #989 owes.

| When | What | Cost and risk |
|---|---|---|
| dev.91.5 | **Honest words, no engine change** (#1489). The session's instructions say that nothing runs once a turn has ended and nothing resumes it but the operator; and that to wait for an outside job the agent runs the watching command in the foreground with `timeout_s` up to 3600. The turn stays, the working line shows the command and its time, and the agent goes on when it ends | Two sentences and a section of the guide. No kernel, no proof |
| dev.91.8 | The kernel and the model with the laws of section 7, in that release's proof run | As planned: #951 is there already. The laws add mutants, not a run |
| dev.92 | The engine, the tool, the rows and the words (#989, #950, moved here from dev.93), behind `[tasks] on`, off unless the operator sets it. One rebase, after the last move of dev.91.9 | A session that starts no task sends the same requests and writes the same journal; the test exists. The cost is the rebase, done once |
| dev.93 | On by default | After use by its first operator |

**Not earlier.** In dev.91.4 or 91.5 the stack would put a change of the
approval kernel into a proof run planned without it, and the code would
be written again over the permit two releases later. A rebase before the
moves is a rebase done twice.

## Decision log

- 2026-12-23: accepted under the owner's standing approval. A flag on
  `run` and one tool `task`; a task is the session's and not a turn's;
  always contained, the tree read-only, writes only where the inventory
  does not look; leaving a command running needs its own yes; told once,
  never pushed; a running task is partial and never an outcome; ends
  with its owner and the session; a bounded wake when idle; Esc does not
  end the main agent's tasks. Limits: 4 a session, 2 an agent, 8 hours,
  3 wakes. Laws and the model before the engine.
- 2026-12-25: amended from field experience. Waiting for an outside job
  is a background task that watches: no declared wait, no watch tool,
  nothing in the engine that knows a forge. Only a task started with
  `wake` wakes. A wake for a wait started in an operator's turn is not
  counted; three for waits started in woken turns. In `open` a task runs
  as a command does there. The call's `why` is kept as the label. `wait`
  can wait for the end only. Five words from the engine's state
  (`asking`, `working`, `waiting`, `held`, `idle`), a title and one bell.
  `[tasks] wakes` at most 12; `[tasks] on`. Order: honest words in
  dev.91.5, the kernel in dev.91.8, the rest in dev.92 switched off, on
  in dev.93.
- 2026-12-25: the amendment accepted, with one change: a draft holds a
  wake only while the operator types (a key within the last 60 seconds);
  then the agent is woken and the draft is not touched. Taken as
  defaults the owner may change: #989 and #950 move to dev.92 behind
  `[tasks] on`, after dev.91.9; outside `open` no task runs uncontained,
  also not with a yes each time; the bell is on by default; three
  counted wakes, twelve at most; in `open` a woken turn merges and
  pushes unasked, bounded by the count.
- 2026-12-26: the bell, as built by #1589: besides `asking`, one bell when a turn ends without the model's answer and when a turn of five minutes or more ends, each only after a minute without a key. `[screen] bell = "asking"` keeps this RFC's rule, `false` none.
