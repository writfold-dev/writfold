---
rfc: "2026-12-23-driven-by-a-program"
title: "Driven by another program: what a sitting with no operator may do, how it asks, and what it gives back"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-23
updated: 2026-12-23
issue: "https://github.com/writfold-dev/writfold/issues/1070"
milestone: "v0.6.0-dev.91"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Driven by another program

Accepted on 23 December 2026 under the owner's standing approval.

## Summary

`writfold-agent --prompt` already runs one turn on the real model with no
terminal, through the same engine, policy, tools, journal and sandbox as the
interactive session. Another agent can call it today. This RFC makes that door
safe and usable, and builds nothing else:

- one new law: a sitting with no operator continues only a session that never
  had one, never starts inside a session's command, writes only when it is
  alone in the work tree, and uses a plan sign-in only when the operator's own
  file says so;
- it works as a delegated worker does, over several turns: a question the
  model asks ends the turn and is handed to the caller, who answers by going
  on with the same session. The answer is a program's word and approves
  nothing;
- the turn is read-only unless the invocation asks to write, narrowed by the
  kernel that narrows a child;
- the prompt may come on standard input, the answer alone goes to standard
  output, and one host line on standard error names the session and how it
  ended;
- two bounds the caller can lower, and three exit codes.

It adds no server, no protocol, no event format and no flag that approves
anything. The harness stays one process with one way in.

## Motivation

Field experience running agent flows: an agent in one tool wants a second
opinion, a drawing or a draft from a model its own tool cannot run. With the
harness, the only way known was to drive the full-screen terminal through a
pseudo-terminal, which is slow and breaks on a redraw. `--prompt` does the same
work without a terminal, but it is one sentence in the guide and was missed.

Read against the code at `origin/join/89`, `--prompt` has these gaps for a
calling program:

- The prompt is one argument: a large diff does not fit, and it shows in the
  process list.
- Standard output is the whole transcript with gutters, wrapped at 100
  columns. The answer is not apart from it.
- The session ID is not printed, so a caller cannot go on with a session
  unless it chose the ID.
- In auto mode an edit and a contained write are held, and nobody watches.
  There is no way to ask for less.
- The model's `ask` is answered at once with `unanswered: no operator`
  (`engine/questions.rs`), so a worker that needs one fact from its caller
  can only guess or stop, and the caller cannot tell a finished turn from a
  question.
- A call refused for want of an operator is said to the model and not to the
  caller, who is the only one that could take it to a person.
- The only bounds are the session's own: 100 requests a prompt, and no end by
  the clock.

And two faults, both about resume:

1. A sitting with no operator can continue the operator's own session.
   `--resume` with no ID takes the last written session of the work tree, and
   `--session ID` opens any journal of the KB's folder. The model gets the
   operator's conversation back and answers the caller from it. The session's
   folder approvals come back as well: `folders_covered` does not look at
   whether an operator is present, and `raise` consults a session approval
   before it refuses for want of an operator. A program then reads folders
   the operator approved for a session they were watching.
2. The operator's bare `writfold --resume` picks the last written session,
   which after a caller's turn is the caller's. `/resume` lists such sessions
   unmarked.

An issue alone is not enough: this adds flags, an output line, exit codes and
a law.

## Behaviour

### The command

```sh
git diff main | writfold-agent --prompt - 2>review.log
writfold-agent --resume 4f2a91c0 --prompt "And the error path?"
writfold-agent --write --requests 60 --seconds 1800 --prompt - <task.md
```

- `--prompt -` reads the prompt from standard input, at most what one prompt
  may attach (256 KiB, #1048). Bytes that are not UTF-8 refuse the start.
- **Standard output** holds the main agent's last message of the turn, exactly
  as the model wrote it, and nothing else. A turn that ended with no message
  prints nothing there.
- **Standard error** holds the transcript rows as they are committed, then
  `status:`, then one host line:

```text
# session=4f2a91c0 ended=settled requests=7/40 tokens=18204 model=gpt-6.3-astra effort=default sign-in=plan · Using ChatGPT plan
```

  `ended` is `settled`, `unsettled`, `declined`, `held`, `interrupted`,
  `bounded` or `failed`. `requests` and `tokens` are the fold of the journal's
  `released` and usage lines, as a child's manifest line is (#527).
  When calls were refused for want of an operator the line also holds
  `needs-operator=2 first="publish: route forge (publishing)"`: how many, and
  the first, so that the caller can take it to its own user. `ended` gains
  `asked` (below).
- `--resume ID` and `--session ID` go on with a session, as today, when the
  law below allows it.
- `--prompt /usage` is a reading, not a sitting, so the law is not asked and
  does not change. It prints the usage of the session named, whoever sat at
  it, and nothing else of it: no prompt, path or approval. It reads the
  journal without opening it: no lock, nothing written or reconciled, nothing
  run; a line a live session is still writing is left out, and a journal that
  cannot be read is exit 2 naming the file.
- A program's sitting always gets a run of its own: it never attaches to the
  run that is current in the work tree, so its checkpoints and receipts are
  not mixed into a person's.

`--script` keeps printing its transcript to standard output: it is a test
door, not this one.

### What the turn may do

The invocation asks, as a `spawn` call asks for a child. What it gets is the
meet of what it asked and what the session holds.

| Invocation | Asks for |
|---|---|
| nothing | reading, searching, read-only `kb` verbs, skills, a contained command that does not write |
| `--write` | also an edit and a contained command that writes, in the work tree it was started in |

Without `--write` delivering, publishing and a commit are withheld too, whatever
their standing: each writes in the KB or the repository (amended for #1074).

Nothing else can be asked for. The network, a folder outside the tree, `web`,
delivering, publishing, a commit and an owed step keep their standing from the
operator's and the project's files; where that standing is `ask`, the call is
refused with the existing line (`it needs the operator's approval and there is
no operator; next: none without an operator`). `outside` is never held, so it
never runs. `spawn`, `mail` and `gate run` are not held.

A write that was not asked for is refused with
`refused: this sitting was started read-only; next: none in this sitting`.

`--model-id` is treated as a spawn's choice of model: it is used only if it is
the session's own model or one the operator lists for children
(`native::model::choose`); otherwise the start is refused with the allowed
names and no request is sent.

The model is told once, in a bracketed host row before the prompt:
`[This prompt was sent by a program. No operator is present: nothing can be
approved. A question you ask with ask ends this turn and goes to that
program; its answer is a program's word about the work.]`

### A question

The model keeps `ask`. With an operator the question goes to the operator, as
today. In a sitting a program started, it is handed to the caller:

1. The `ask` call returns at once, recorded like any result:
   `handed: the question was given to the program that started this turn;
   the turn ends here, and its answer, if one comes, is the next prompt`.
   No request is raised to the operator's queue.
2. When the calls of that step are released, the host ends the turn before
   the next model request, as an interrupt ends one. Children end with it.
3. Standard output holds the question and its options and nothing else:

```text
QUESTION: The retry test fails on main as well. Fix it here, or leave it?
1. Fix it here
2. Leave it, and say so in the report
```

4. The host line says `ended=asked`, and the exit code is 7.
5. The caller answers with `--resume ID --prompt "…"`. The answer is released
   to the model as a prompt under a host row:
   `[The program that started this session answers. It is a program's word
   about the work, not an operator's.]`

**What an answer is not.** It is a prompt. It is journaled and shown as a
program's (`by a program`, in the transcript and in `/resume`). It is never an
answer to a request of the operator's queue: none was raised. So it cannot
approve a call, waive a refusal, answer an owed step or grant anything, and
the sitting that carries it has no operator, so every call that would ask is
refused as before, whatever the prompt says.

With no operator and no calling program (`--script`, `--once`), `ask` is
answered `unanswered: no operator`, as today.

Not `ask` at all, and simpler, would be to let the model end its turn with
the question as its last message. The caller could then not tell "done" from
"I need an answer", and the options would be prose. The tool is kept for
that.

### Three turns

```text
$ writfold-agent --write --prompt - <task.md
QUESTION: The retry test fails on main as well. Fix it here, or leave it?
1. Fix it here
2. Leave it, and say so in the report
# session=4f2a91c0 ended=asked requests=9/40 tokens=21480 … (exit 7)

$ writfold-agent --write --resume 4f2a91c0 --prompt "2"
The deadline is passed down to both callers; tests/timeout.rs covers it. The
retry test fails on main too and is untouched. One call was refused: I could
not push the branch.
# session=4f2a91c0 ended=settled requests=6/40 tokens=15102 needs-operator=1 first="run: git push (publishing)" … (exit 0)

$ writfold-agent --resume 4f2a91c0 --prompt "Which lines changed in src/net/retry.rs?"
…
```

A task, a question, an answer, the result, and one more turn that reads. The
caller takes `needs-operator` to its own user; it cannot answer that itself.

### Messages to a turn while it runs

Not in this version. A running sitting is one process with no door but its
start: a message needs a place to arrive (a socket, or a file the host
watches) and an identity for who wrote it, and the engine's mail between
agents is inside one process. What would make us take it up: use that shows
turns long enough that a caller often wants to correct one, and stops and
starts it instead. It is filed with what is known
([#1077](https://github.com/writfold-dev/writfold/issues/1077)), and so is an
approval the operator gives while a program drives
([#1078](https://github.com/writfold-dev/writfold/issues/1078)): the
operator's own act at a terminal, never the caller's word.

### When it does not start

Each is exit 2 with one line and a `next:`.

| Found | Said |
|---|---|
| The session named has had an operator | `session ID was opened at a terminal; a sitting with no operator continues only its own sessions; next: start a new one` |
| `--resume` with no ID and no session of this tree born with no operator | a new session starts, and says so (as today) |
| Started from inside a command of a sitting here (`WRITFOLD_AGENT_COMMAND` is set; not `WRITFOLD_SESSION`, which Claude Code's plugin also exports to its own commands) | `not started from inside session ID's command` |
| `--write` while another session of this work tree is open | `another session is open in this work tree; next: run it in a worktree of its own` |
| A plan sign-in, and the operator's file does not allow it | `this sign-in is your ChatGPT plan, and your harness file does not let a sitting with no operator use it; next: [absent] plan = true in ~/.config/writfold/harness.toml, or OPENAI_API_KEY` |

### Bounds and exit codes

- `--requests N`: the model requests the turn may spend, children's shares
  included. Default 40; at most 100, the session's own bound. It only lowers.
- `--seconds N`: the turn's time. Default 900; at most 3,600. At the bound the
  request in flight and the running command are stopped as Esc stops them, and
  the turn ends `bounded`.

| Code | Means |
|---|---|
| 0 | settled |
| 1 | interrupted, or failed for another reason |
| 2 | not started |
| 3 | unsettled: a stop still owed something |
| 4 | held or declined |
| 5 | bounded: the request or time bound ended it (new) |
| 6 | the provider refused for the plan's limit or the sign-in: do not call again (new) |
| 7 | asked: standard output holds a question; answer with `--resume ID --prompt` (new) |
| 8 | settled, but a change was refused for want of `--write`; the last line says how many calls (new) |

### The operator's file

```toml
# ~/.config/writfold/harness.toml (the operator's; a project's file cannot hold this table)
[absent]
plan = true      # a sitting with no operator may use the ChatGPT plan sign-in
```

A project file that holds `[absent]` refuses the start and names the line, as
`held` under `[effects]` does.

### At the terminal

`/resume` marks a session born with no operator (`by a program`), and one
that ended on a question says so. A bare
`--resume` passes over them. `/resume ID` opens one: from then on it has had
an operator and no program continues it.

### What an existing setup can notice

`--prompt` prints only the answer on standard output and the rows on standard
error. A `--prompt` turn no longer edits unless `--write` is given. A
`--prompt` turn on a plan sign-in refuses to start until the operator's file
allows it. A `--prompt` turn cannot continue a session that was opened at a
terminal. A `--prompt`
turn in which the model asks ends there with 7, where it went on before.

## Proof obligations

- **Kernel:** `crates/writfold-core/src/native/absent.rs`, two total
  functions.

```text
start(asked: Asked, found: Found) -> Start
Asked { write: bool, resume: bool }
Found { had_operator: bool, nested: bool, others_open: bool, plan: bool, plan_allowed: bool }
Start = Go | Refuse(Why)      Why = HadOperator | Nested | NotAlone | PlanNotAllowed
```

```text
question(operator: bool, driven: bool) -> Put | Hand | Unanswered
```

  `Put` raises the request to the operator. `Hand` ends the turn and gives
  the question to the calling program. `Unanswered` is today's answer.

  The host reads the journal (`had_operator`: any `Configure` with an
  operator, or any operator's answer), the environment (`nested`), the locks
  of the work tree's journals (`others_open`), the credential's kind (`plan`)
  and the operator's file (`plan_allowed`). The kernel decides.
- **Theorems** (`proofs/Calculus/Absent.lean`, linked by `start_implements`):
  - `continues_only_its_own`: `start` is `Go` with `resume` only if
    `had_operator` is false.
  - `never_nested`: `nested` gives `Refuse`.
  - `write_needs_alone`: `Go` with `write` only if `others_open` is false.
  - `plan_needs_word`: `Go` with `plan` only if `plan_allowed`.
  - `plain_start_passes`: with nothing found and nothing asked, `Go`.
  - `first_reason_stable`: the reason is the first that holds in the order
    above, so the line printed does not depend on the host.
  - `operator_is_asked`: with an operator, `question` is `Put`, whoever
    started the sitting.
  - `hand_needs_absence`: `Hand` only with no operator and a calling program.
  - `hand_raises_nothing`: `Hand` and `Unanswered` are not `Put`. With
    `Calculus.Asked` (`taken_were_raised`: what an answer took was raised)
    this gives the property that matters: a handed question can never be
    taken by an answer, so nothing a caller says is one.
- **Three more, added with the proofs (#1071).**
  - `seat(before: Sat, line: Journaled) -> Sat`, `Sat = Unsaid | Program |
    Person`: what a journal says of who sat at its session. `had_operator` is
    everything but `Program`. `program_only_when_said`: a journal is a
    program's only when its first mark says so and no later one says a person
    sat, so an empty journal, words before any mark and a journal from before
    the mark count as a person's. `a_person_stays`: after a person sat, no
    later line lets a program go on. An approval given from outside (#1078)
    is not a sitting and changes neither.
  - `counts(operator: bool, giver: Giver) -> bool`, `Giver = Person |
    Program | Unsaid`: what a session approval is worth. It counts only when
    an operator sits now and an operator gave it (`approval_counts_iff`).
    What a program answered is for that one call and is never kept
    (`programs_yes_never_counts`), a person who later opens the session
    included. With no operator none counts (`no_operator_no_allowance`), so
    the start check is not the only thing between a program and a person's
    approvals. A line from before the mark was given by a person.
  - `picks(operator: bool, sat: Sat) -> bool`: a `--resume` with no ID picks
    only a session of its own side (`bare_resume_stays_on_its_side`).
  - For #1072, tested and not proved: the start check reads the lines the
    journal's exclusive lock returned, before anything is written; a
    sitting's mark is journaled before anything a person says; a person who
    names a program's session is told in one line, before the first prompt,
    that a program had it and that no program can go on with it afterwards;
    the program that comes back is refused with that reason and a next step.
- **Mutants:** each check dropped (one theorem each); the order of two
  reasons swapped (`first_reason_stable`); always `Refuse`
  (`plain_start_passes`); `Hand` with an operator; `Hand` turned into `Put`.
- **A caller's answer approves nothing**, by laws that exist:
  `no_operator_never_asks` (`native::approval::need`: with no operator a
  call that would ask is denied, and the resumed sitting has none);
  `approval_names_its_call` and `pass_needs_answer` (only an answer to the
  open request of that call dispatches it, and a prompt is not one);
  `taken_were_raised` (above); `deny_rule_never_escalates` and
  `escalate_never_passes` for an owed step; and `continues_only_its_own`,
  so the session holds no approval a person ever gave.
- **The turn's end.** `native::turn` gets no new ending. The host ends the
  turn with the input an interrupt is (`interrupt_ends`), after the `ask`
  call was recorded and released (`release_needs_record`), and names the
  end `asked` in its own line, as it names `bounded`. `Ended` stays as it
  is.
- **Existing kernels, wired and not changed:** what the turn may do is
  `native::grants::child` over what the invocation asked (`grants_narrow`,
  `never_more_than_asked`) and `within` (`call_within_grants`); a question is
  a deny by `native::approval::need` (`no_operator_never_asks`); `outside` by
  `outside_always_asks` and `native::run::admit`; the model by
  `native::model::choose` (`spawn_outside_refused`); the requests by
  `native::budget::root` and `spend` (`spent_never_requests`).
- **Tested and unproved:** reading standard input; the two output streams;
  the host line's fold; the watchdog thread; reading `had_operator` from a
  journal; the locks. One engine test states the whole rule: for generated
  sequences of calls, an engine with no operator dispatches exactly the calls
  that an engine with an operator who refuses every question dispatches.
  Removing the start check, the narrowing or the no-operator refusal fails a
  named test.
- **Referent:** `session=` is the journal's ID; `ended=` is the main turn's
  end as the engine reported it, or `bounded` and `failed` from the host;
  `requests=` and `tokens=` are folds of the journal; `sign-in=` is the
  credential's kind, never a key or an account.
- **Universe:** the journals of this KB's folder for this work tree; a journal
  that cannot be read counts as having had an operator and as open (the
  stricter reading), and the refusal says which file.
- **Site:** before `session-start`. An input the host cannot read refuses the
  start.

## Design

- `apps/writfold-agent/src/absent.rs` (new): the flags, standard input, the
  start check, the bracket row, the watchdog over the existing `Cancels` and
  `Stops` handles.
- `apps/writfold-agent/src/session.rs`: the answer and the rows go to two
  writers; the host line; codes 5 and 6.
- `crates/writfold-harness/src/event.rs`,
  `engine/questions.rs`: `Setup`
  carries the grants the invocation asked and whether a program drives;
  `configure` narrows the main agent with `grants::child`; `question` asks
  `absent::question` in place of its own `no_operator` test, and on `Hand`
  records the call and ends the turn; the count of calls refused for want of
  an operator is kept for the host line.
- `apps/writfold-agent/src/journal/setup.rs`: the new field of `Configure`.
- `apps/writfold-agent/src/sessions.rs`,
  `crates/writfold-harness-view/src/sessions.rs`: the mark, and `latest`
  passing over sessions born with no operator.
- `apps/writfold-agent/src/standings.rs`: the `[absent]` table, the
  operator's file only.
- No protocol changes, so no new TLA+ model. `spec/HarnessAsk.tla` is the
  operator's queue, and a handed question never enters it; `NoOrphan` of
  `spec/HarnessFleet.tla` covers the children of a turn ended this way, as
  for any interrupt. The engine test that states it: after `Hand`, no
  request is open, no child is live and no call is unanswered.

A killed process leaves what any killed session leaves: the sandbox ends with
its parent, and the next resume says which call was running.

## Compatibility and reversibility

None is owed. A journal written before this RFC has no grants in its
`Configure` line and is read as a session that held everything; whether it had
an operator is read from the same line. Reverting is removing the flags: no
record's format changes except the one optional field.

## Alternatives

- **Do nothing but document `--prompt`.** It is the first step of the rollout
  and may be enough for a trial. It leaves the two faults open, which is why
  it is not the whole answer.
- **An MCP server mode.** A typed tool for callers that cannot run a command.
  It costs a JSON-RPC loop, version negotiation, cancellation, long calls
  against clients' timeouts and a process that lives as long as the caller.
  One vendor's CLI has since removed its own. No caller without a shell has
  asked. Rejected for now.
- **The Agent Client Protocol.** The agent asks its client to approve a call.
  For an editor a person answers. For a calling agent the caller would be
  approving, which this RFC forbids. It is the right design for an editor and
  a different decision. Rejected here.
- **A streamed event format, or JSON output.** The engine's events would
  become a public format, the cost the native agent RFC named when it declined
  a headless engine first. The rows on standard error are progress enough.
  A final JSON object can be added when a script needs a field the host line
  lacks.
- **A long-lived server or a socket between sessions.** The machinery RFC
  chose one process and no protocol; #458's paired sessions are not planned.
- **Flags that approve** (the network, `outside`, a program that answers
  permission requests, an automatic reviewer). Each lets the caller speak for
  the operator. Rejected.
- **Writing by default, as `--prompt` does today.** A reviewer should not be
  able to edit because a flag was forgotten. Rejected; `--write` restores it.

## Evidence and tests

- `apps/writfold-agent/tests/provider.rs` gains the cases above against the
  loopback provider: the answer alone on standard output; the host line;
  standard input; a refused write; `--write`; each refused start; a bound
  reached; a plan's limit answered with 6.
- The three turns as one loopback test: a task that ends `asked` with 7, an
  answer by `--resume`, the result. A generated test that no prompt text
  changes which calls are dispatched.
- The comparison test in `crates/writfold-harness`.
- A journal test: a session opened at a terminal is refused; one born with no
  operator continues; a session resumed at a terminal is refused afterwards.
- The proofs gate before the start check is wired; quality and unit as usual.
- Nothing is run against a real provider for this RFC.

## Rollout

Tracker [#1070](https://github.com/writfold-dev/writfold/issues/1070).
The faults first, with their law; the guide only after them, since it would
otherwise recommend a door with a known hole.

| Issue | What | Needs | Release |
|---|---|---|---|
| [#1071](https://github.com/writfold-dev/writfold/issues/1071) | Laws: `native::absent` (`start`, `question`), proved and called by nothing | nothing; proofs first | v0.6.0-dev.91 |
| [#1072](https://github.com/writfold-dev/writfold/issues/1072) | The two resume faults: a sitting with no operator continues only its own sessions; `/resume` marks them; a bare `--resume` passes over them | #1071 | v0.6.0-dev.91 |
| [#1073](https://github.com/writfold-dev/writfold/issues/1073) | The guide's section and the `second-opinion` skill, for what exists | #1072 | v0.6.0-dev.92 |
| [#1074](https://github.com/writfold-dev/writfold/issues/1074) | Read-only unless `--write`; never nested; `--write` only alone in the tree; a run of its own; the model through `choose`; `[absent] plan` | #1071 | v0.6.0-dev.94 |
| [#1075](https://github.com/writfold-dev/writfold/issues/1075) | `--prompt -`; the answer on standard output; the rows and the host line on standard error; `--requests`, `--seconds`; codes 5 and 6 | nothing | v0.6.0-dev.94 |
| [#1076](https://github.com/writfold-dev/writfold/issues/1076) | A question ends the turn as `asked` and the caller answers; `needs-operator` in the host line; the three turns in the skill | #1071, #1075 | v0.6.0-dev.94 |
| [#1077](https://github.com/writfold-dev/writfold/issues/1077) | A message to a turn while it runs (needs a design) | use | backlog |
| [#1078](https://github.com/writfold-dev/writfold/issues/1078) | An approval the operator gives while a program drives (needs a design) | use | backlog |

Later and only if use asks: a day's bound for sittings with no operator, a
clean stop on SIGTERM, a final JSON object. Not filed.

## Unresolved questions

1. **Owner: a ChatGPT plan sign-in with no person at the terminal.** OpenAI's
   pages for plan usage by open-source apps say nothing for or against use
   with no person present; their page for their own CLI says "API keys are the
   right default for automation"; the consumer terms forbid "automatically or
   programmatically extracting data or Output". Which terms govern this route
   is not stated on the pages read. So the default is off until the
   operator's own file says `[absent] plan = true`; `OPENAI_API_KEY` always
   works. **This is a default and not a reading of OpenAI's terms**: it
   leaves the choice with the person whose plan it is. It stays the owner's
   question and blocks nothing.

Settled on 23 December 2026: read-only by default, and `--write` on the
command is enough; 40 requests and 900 seconds; a program's sitting always
gets a run of its own.

## Decision log

- 2026-12-23: drafted from an exploration of whether the harness needs a
  headless mode. Finding: it has one (`--prompt`); what is missing is a law
  for resume, a narrower default and a cleaner output.
- 2026-12-23: accepted under the owner's standing approval. No server and no
  protocol. Settled: read-only by default, `--write` on the command is
  enough; 40 requests and 900 seconds; a program's sitting always gets a run
  of its own. The plan sign-in stays the owner's question, with the default
  off. The two resume faults are bugs in what ships today and go first, law
  before fix; the guide and the skill come after the fix, not before.
- 2026-12-23: changed on the owner's ask: it must work as a delegated worker
  does, over several turns, with questions. The draft took `ask` away. Now
  `ask` stays, and with no operator and a calling program a question ends
  the turn (`ended=asked`, exit 7) and the caller answers with
  `--resume ID --prompt`. Decided against the engine as it is: no new ending
  in `native::turn` (the host ends the turn as an interrupt does, after the
  call is recorded); one new kernel function, `absent::question`; the
  answer is a prompt and never an answer of the operator's queue, held by
  laws that exist. The host line names calls refused for want of an
  operator. Messages to a running turn stay out, with the reason.
- 2026-12-23: #1071: `seat`, `counts` with the giver of an approval and
  `picks` added to the kernel; silence in a journal counts as a person.
