---
rfc: "2026-12-23-background-tasks"
title: "Background tasks: a command an agent leaves running, what it may touch, what the model is told, and when it ends"
status: accepted
implementation: partial
authors: [Fable]
created: 2026-12-23
updated: 2026-12-23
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
`spec/HarnessTask.tla`, checked, before the engine changes.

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
| The network | When asked and answered, as for a `run`. Then it shares the machine's network: it reaches the internet and whatever listens on this machine, and a port it opens can be reached from this machine | A dev server is for looking at |
| Without the network | No port of it can be reached from anywhere but itself | Each sandbox has a network of its own |

A task that must write tracked files (a formatter that watches) is
refused with `next: run it in the foreground`.

### Leaving it running is part of what is asked

- The box that asks about the call says so in its head (`run, and leave
  it running`) and names what the task may write and reach.
- A session approval made for a command line that was not lasting never
  covers a lasting one, and the other way round.
- A session approval of a lasting command line covers exactly that command
  line, with no word more or less. A call that ends is covered by a word
  prefix; under a prefix any script of a project (`npm run`) would run for
  eight hours unwatched.
- A session approval of folders or of a host made for a lasting call also
  covers a foreground one. One made for a foreground call never covers a
  lasting one: a host opened for a call of seconds is not a host opened
  for eight hours unwatched.
- The box for a lasting call says that it lasts, so the operator knows
  what the yes is for.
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
- **The owner's own call that returns the end is the telling**: its
  `stop`, or a `wait` that returns because the task ended. A `wait` that
  ran out of time is not. It counts once the result is released into the
  conversation, also when the turn is stopped right after, and no note
  follows.
- **At a context cut** the digest lists the tasks that run, with their
  commands, as it keeps the loaded skills.
- The session's instructions gain two sentences: what `background` is
  for, and that a task's output is read and never arrives by itself.

### When the session is idle

A task can end with no turn running. Claude Code wakes the model then.
So does this harness, with bounds.

Only a session whose operator types at a terminal is ever woken. A run of
one prompt, a piped run and a sitting a program drives never wake by
themselves.

- When a task ends, no turn runs, and the last turn ended by itself, the
  host starts a turn whose prompt is the note above. The transcript shows
  it as the host's, not the operator's.
- **At most three wakes after the operator's last prompt.** After the
  third, notes wait for the operator, and the row says so.
- **Never after a stop.** If the operator ended the last turn with Esc,
  nothing starts until they press Enter; the note waits.
- **Never for the operator's own stop.** A task they stopped from its row
  wakes nobody: they know it ended. Its note goes with their next prompt.
- **Never with no operator.** A sitting a program drives ends with its
  turn, and its tasks with it.
- **Never over the operator.** While there is text in the prompt box, or a
  question, a list or a screen is open, the wake waits; what the operator
  sends then carries the note.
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
  `coverage=partial`, it never meets a `saw:` requirement (the record
  under it is `unknown`: a `part` record could meet a requirement for
  some lines), and it is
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
| A start that could not be carried out: its line not written, or no process | `not started: <why>` |

- **A failed start** is taken only from a running task, ends it and frees
  its place; its number stays used, and an exit that comes after changes
  nothing. It is told when the starting call's result is released to the
  owner, not before: after a crash or an interrupt in between it is noted
  like any other end. It never wakes the model.
- **An exit is heard after its output.** The last lines are the ones that
  matter (the error of a failed build). The host hands the end to the
  kernel only when the output is at its end, or after a short bounded wait
  where something the task left behind holds the pipe open; the end then
  says that output may be missing.
- **A stop is decided, then the process is killed**, so the kill's exit
  never rewrites who stopped it. Bytes still in the pipe are dropped.
- **The clock does not jump with the wall clock and counts the time the
  machine sleeps** (`CLOCK_BOOTTIME` on Linux, `mach_continuous_time` on
  macOS): a task left for eight hours has had eight hours, awake or not,
  and ends at the first look after waking. The row shows the age the
  kernel is given.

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
- every end that was never said is said then too, one with an end line as
  well (a session that closed wrote "ended with the session", and the
  model has to learn that its server is gone), and a child's, which no
  longer exists, goes to the main agent;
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
start(asked, named folders, ignored folders, roster, place) -> Started{id, writable, network} | Refused(why)
apply(task, event) -> task      event = Exit | Stop(id) | OwnerEnded(agent) | SessionEnded | Clock
due(task, reader) -> bool;  noted(task, reader) -> task
resumed(task, owner_live) -> task
cover(task, run_cover) -> Cover
wakes(task, quiet) -> bool;  counted(wakes, by_operator) -> wakes
may(actor, owner, above) -> bool
```

| Law | Says |
|---|---|
| `task_within_run` | `Start` only if `native::run::admit` admits the same call. A task reaches nothing its foreground `run` would not: same site, same rules |
| `task_always_contained` | Never `Start` for a call that asked `outside`, or where containment is not available |
| `task_tree_read_only` | The bound of a `Start` never holds the work tree or a named folder as writable; its writable places are a subset of the unobserved folders the host named |
| `lasting_needs_its_own_yes` | A command's session cover never passes between lasting and not lasting, either way; a folder or host cover made for a foreground call never passes a lasting one (`native::approval`'s covers gain the bit) |
| `lasting_cover_same_words` | A lasting command cover is met only by the same words |
| `limits_hold` | `Start` only below both limits |
| `stop_names_identity` | `Stop(k)` ends task `k` and no other; a number is never used twice |
| `owner_end_ends` | `OwnerEnded(a)` ends every task `a` owns; `session_end_ends` every task |
| `not_started_only_from_running`, `exit_after_not_started_changes_nothing`, `not_started_never_wakes` | A failed start ends a running task once, frees its place, and wakes nobody |
| `told_once` | `tell` gives exactly the ended tasks not yet told; a task told is never given again |
| `running_is_partial` | `cover` of a running task is never whole or complete, so with `unknown_never_saw` it never meets a `saw:` requirement |
| `wake_bounded` | `Wake` only while `wakes < limit` |
| `no_wake_after_stop` | Never `Wake` when the last turn was ended by the operator |
| `operator_stop_never_wakes` | Never `Wake` for a task the operator stopped |
| `wake_needs_operator`, `wake_needs_untold`, `wake_only_main` | Never `Wake` with no operator, with nothing untold, or for a child's task |

Mutants, each killed by a named theorem: `Start` for `outside`; the tree
writable; a foreground cover passing; a limit off by one; `Stop` by place
in the list; a child's task kept after its owner; `tell` giving a told
task; a running task covering whole; a fourth wake; a wake after a stop; a wake for the operator's stop; a lasting
cover by a prefix.

`native::turn`, `native::batch` and `native::run::attribute` do not
change. The starting call returns and is released by the laws that hold
today. `native::stopped::uncertain` is asked for a task as for a call.

### Model: `spec/HarnessTask.tla`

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
| `WakeBounded`, `NoWakeAfterStop`, `NoWakeForOperatorStop` | As the laws |
| `RunningNeverSettles` | No ended turn's record holds an outcome for a task that ran when it ended |
| `ResumeNoneLive` | After a resume no task is live, and each open one is told once |
| Liveness | Every ended task is told, if its owner makes another request; else it is in its parent's spawn result |

Mutants (each must fail): `KeepOnOwnerEnd`, `TellTwice`, `PushMidCall`,
`StopByPlace`, `WakeUnbounded`, `WakeAfterStop`, `ResumeRunning`,
`OutcomeWhileRunning`, `NotStartedCountsAsTold`, `WakeForOperatorStop`. Probe: a task that ends during an interrupt.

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
| [#951](https://github.com/writfold-dev/writfold/issues/951) | This RFC; `native::task` proved; `spec/HarnessTask.tla` checked | nothing | v0.6.0-dev.92, in its claims run |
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

## Decision log

- 2026-12-23: accepted under the owner's standing approval. A flag on
  `run` and one tool `task`; a task is the session's and not a turn's;
  always contained, the tree read-only, writes only where the inventory
  does not look; leaving a command running needs its own yes; told once,
  never pushed; a running task is partial and never an outcome; ends
  with its owner and the session; a bounded wake when idle; Esc does not
  end the main agent's tasks. Limits: 4 a session, 2 an agent, 8 hours,
  3 wakes. Laws and the model before the engine.
- 2026-12-23: the yes for folders and hosts gains the bit too, in one
  direction: a yes to a lasting call covers a foreground one, never the
  other way round.
- 2026-12-23: while the laws were written. The owner's `stop` or `wait`
  that returns the end is its telling; every untold end is said after a
  resume; an exit is heard after its output; the clock counts sleep; only
  a terminal session is woken; a running task's record is `unknown`. The
  kernel calls `run::admit` itself, so a task cannot be started on another
  call's admission.
- 2026-12-23: `How::NotStarted` added, for a start whose line cannot be
  written or whose process does not come up: an exit would say a program
  ran. Told on release of the starting call's result.
- 2026-12-23: a wake waits while anything of the operator's is in the box
  or open. A woken turn's request carries the note and no prompt, so a
  rewind counts the operator's prompts and no other. The note reads
  `[tasks] task 2 ended: ...`, one line each.
