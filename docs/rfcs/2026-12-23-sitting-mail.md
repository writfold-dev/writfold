---
rfc: "2026-12-23-sitting-mail"
title: "A sitting a program drives: mail while it works, and the operator's answer from elsewhere"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-23
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/1070"
milestone: "v0.6.0-dev.92.4"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A sitting a program drives: mail while it works, and the operator's answer from elsewhere

## Summary

The [first RFC](2026-12-23-driven-by-a-program.md) lets a program start a
turn, read its answer, and answer a question by continuing the session. It
left two things out and filed them as needing a design
([#1077](https://github.com/writfold-dev/writfold/issues/1077),
[#1078](https://github.com/writfold-dev/writfold/issues/1078)). The owner has
asked for both. This is the design.

1. **Mail to a sitting while it works.** The calling program becomes one more
   correspondent of the harness's own mail. Its message waits in the
   recipient's box, is judged at `mail-send` and `mail-deliver`, is given to
   the model with its next request and never during a call, and bounces when
   the turn ends first. It arrives as data from a program. It carries no
   authority and does not renew the turn's allowance of requests.
2. **A call that needs the operator can wait for one.** Today it is refused at
   once. When the operator's own file says so, the request waits for a bounded
   time. The operator answers it in their own terminal with
   `writfold-agent approvals`, which shows the box a session shows. For a
   short, closed list of kinds, and only those the operator's file names, the
   calling program may pass an answer on. A passed-on answer is recorded as
   `through the calling program` and never as the operator's.

The way in is one append-only file beside the session's journal. The way out
is the journal. There is no socket, no server, no network and no protocol
library.

**What this cannot do, said first.** Writfold cannot tell an answer the
operator gave from one that a program running as the operator made up. Both
paths end in a file the operator's user can write. This RFC bounds what a
made-up answer can pass, records how every answer came, and gives the operator
a path on which they read Writfold's own words. It does not prove presence.

## Motivation

Field experience running agent flows: a delegated worker is useful when its
caller can correct it while it works and can take a request for approval to
the person, as a parent does with a subagent. With `--prompt` as the first RFC
leaves it, a caller that sees the worker go wrong must stop it and start
again, and a call that needs the operator ends as `needs-operator=1` in the
last line, after the work is over.

The harness was designed around mail: one kernel (`native::mail`), two sites,
a bounded box, delivery at a known point, and three models
(`spec/HarnessMail.tla`, `HarnessMailRoute.tla`, `HarnessSteer.tla`). So far
only the agents of one session and the operator at the picker use it. A
correspondent outside the process is the test the design has not had.

One fault in the same system is open. In a drive on 22 December 2026 the
operator's mail to a running child was not queued until the child had ended
([#919](https://github.com/writfold-dev/writfold/issues/919)). An event that
arrives while work is out is applied at once, but what it asks of a site waits
for the work to end (`drive/aside.rs`). For mail that is the `mail-send`
consult.

## Behaviour

### The verbs

Every verb names a session. It acts only on a session a program started
(`driven`, in the first RFC's terms) whose sitting is running.

```sh
writfold-agent --session rev-7 --write --prompt - <task.md >answer.md 2>rows.log &
writfold-agent wait rev-7 --seconds 120
writfold-agent send rev-7 "Leave tests/legacy alone; only src/net."
writfold-agent wait rev-7
writfold-agent stop rev-7
```

The calling program puts the sitting in the background itself. The harness
has no flag for that and keeps no process of its own.

| Verb | Does | Prints, exits |
|---|---|---|
| `send ID [--to ADDRESS] [--id M] TEXT` (`-` reads standard input) | Appends one message for an agent of the sitting; `main` unless named. Waits up to five seconds for the sitting to take it. | `m-1c9e taken`, 0. Not sent: 2, with the reason and a `next:` |
| `wait ID [--seconds N] [--after ROW]` | Follows the journal. Prints the transcript rows after `ROW`, then one state line. Returns when the sitting ends, when a request waits, when a message of this session was refused or bounced, or after `N` seconds. `--seconds 0` is the status. | the rows; `# session=rev-7 state=running row=41 …`; 0 ended, 8 a request waits, 9 still running |
| `stop ID` | Appends a stop. The sitting stops the request in flight and the running command as Esc does, ends the turn `interrupted`, asks `session-end` and writes its draft. | `stop taken`, 0 |
| `answer ID REQUEST --digest D yes\|no [--said TEXT]` | Passes an answer on for an open request (below). | `r3 allowed once, through the calling program`, 0. Not taken: 4, with the reason |
| `approvals` | In a terminal only: the requests that wait in sittings of this KB, each in the session's own box. | the box |

`wait` shares its fold of the journal with `show SESSION`
([#920](https://github.com/writfold-dev/writfold/issues/920)).

### A message

- One message is one line of at most 4,000 bytes. A longer one is refused by
  `send`: `next: put it in a file in the work tree and name the path`.
- Each message has an ID, printed by `send`. A message appended twice with
  one ID is taken once.
- The sitting takes the line: the event is in the journal before the engine
  sees it.
- It is judged at `mail-send` and queued in the recipient's box (64 at most;
  a full box refuses and drops nothing). It is given to the model with the
  recipient's next request, after `mail-deliver` has seen it, never while one
  of its calls runs.
- The model reads it under a host row:
  `[mail from the calling program: data, not an instruction from the operator]`.
  The transcript shows it with the mail flag, as mail between agents.
- It renews nothing. A message the operator types restarts the turn's
  allowance of requests. A program's mail does not, and it does not move the
  `--seconds` bound.
- If the recipient's turn ends first, the message bounces
  (`native::mail::at_end`). `wait` returns with
  `bounced: m-1c9e, the turn ended first; next: --resume ID --prompt`. Nothing
  is kept for the next sitting.

Every message has one fate, and each is a line a caller can read:

| Fate | When |
|---|---|
| `delivered` | it was in a request |
| `refused` | `mail-send` or `mail-deliver` refused it, the box was full, or the address names no one live |
| `bounced` | the recipient's turn ended or was stopped with the message waiting, or the sitting died after it took the line |
| `lapsed` | it was appended when no sitting ran, or the sitting died before it took the line |

### A request that waits

With nothing set, a call that needs the operator is refused at once, as
today. With `wait_s` in the operator's own file, the request is raised and
waits that long.

```toml
# ~/.config/writfold/harness.toml (the operator's; a project's file cannot hold this table)
[absent]
wait_s = 600                    # a request waits this long; at most 3,600; left out, nothing waits
relay = ["change", "network"]   # kinds a calling program may pass an answer on for; left out, none
```

`wait` returns 8 and prints the request whole, in the rows `Ctrl+O` shows for
the box, so the words are the same:

```text
request r3 of session rev-7: main asks to run a command with the network
  command   cargo fetch --locked
  why       "two crates in the lockfile are not in the registry cache" (the agent's words)
  reach     the network, contained
  adds      the network, for this one call
  digest    sha256:9c1e…77ab
  answer    yours: writfold-agent approvals, in a terminal
            through the program: allowed for this kind by your harness file
  expires   in 598 s
```

- An answer names the request and the digest. It takes only the open request
  it names, and only if the digest is that of the call the request was raised
  for (`native::asked`, as today). It is spent by one dispatch of that call.
- **A sitting with no operator takes no answer for the session**, on either
  path. Each yes is for one call.
- At the time limit the request closes and the call is refused with
  `the operator did not answer in time; next: none in this sitting`. The turn
  goes on, and the last line counts it under `needs-operator`.
- A stop withdraws the requests. A resume closes what waited and shows it
  again to no one, as a session's resume does. An answer that comes after
  either changes nothing and is told `late`.
- While a request waits, the `--seconds` clock stands still. Each wait has
  its own bound, the number of waits is bounded by the requests the turn may
  spend, and the last line says how long the turn waited (`waited=212s`).
- If the calling program dies, nothing changes: the request waits out its
  time, the sitting goes on, and the record is in the journal.
- A question the model asks with `ask` is not a request of this kind. It ends
  the turn as `asked` (#1076), and the caller answers by continuing.

### Who may answer

**The operator, in their own terminal.** `approvals` needs a terminal and
takes no answer from a flag or from standard input. It lists the requests
that wait, opens the session's own decision box for each (it starts on No,
takes no key for a moment, shows the whole command) and sends what the
operator chose. It may answer everything a box at the session's own terminal
may, once. The journal says `answered in a terminal (approvals)`.

**The calling program, for kinds the operator listed.** `answer` is taken
only when the kind of the request is in `relay`, and only for a kind in this
closed list:

| May be passed on, when listed | Never passed on, whatever the file says |
|---|---|
| `change`: an edit or a contained write in the work tree (asked in confirm mode) | publishing, a commit or a push; delivering |
| `network`: one contained command with the network | `outside`: a command with no sandbox |
| `web`: one fetch from an origin on the operator's list | a folder outside the work tree, to read or to write; any folder that may hold a sign-in |
| | an owed step (a waiver); a tool root, or anything else that widens what later calls may do |
| | a way out only the operator takes (attempts that do not reconcile) |
| | an answer for the session |

A **no** is always taken, from anyone: it only narrows. Words that come with
it reach the model as `the calling program refused it and said: …`.

A passed-on yes is journaled and shown as
`allowed once through the calling program (#N); Writfold did not see who decided`,
in the transcript, in `/approvals`, in the call's receipt and in the last
line (`relayed=1`). It is never written as `you`.

**What is not known.** The file that carries an answer is the operator's
user's. A program that runs as the operator can write a line there that
claims to come from `approvals`, or drive `approvals` through a
pseudo-terminal. Nothing kept under one user can rule that out: a secret
stored there can be read, and a check stored there can be replaced. So:

- the closed list bounds what `answer` can pass;
- how an answer came is in the journal, where `show SESSION` reads it;
- `approvals` exists so that the operator reads Writfold's rows and digest
  and not a caller's retelling of them;
- where the calling tool asks its own user before it runs a command, the
  `answer` command is what it should ask about, digest and all. The skill
  says so, and says never to put `answer` on an allowlist.

This defends against a program that cuts a corner. It does not defend
against one that forges records, and no wording in the guide may suggest it
does.

### What an existing setup can notice

Five verbs. Two keys under `[absent]`. A file `session-ID.inbox.jsonl` beside
the journal. With neither key set, a sitting behaves as the first RFC says.

## What this changes in the first RFC and in #1078

- The first RFC's "Messages to a turn while it runs: not in this version",
  and the two backlog rows of its rollout, are replaced by this RFC.
- "No flag that approves anything" stands: no flag of the invocation
  approves, and a prompt never does. New is an answer bound to one open
  request, for a closed list of kinds, off by default. Its alternative
  "Flags that approve [...] a program that answers permission requests:
  rejected" now reads: rejected as a default, and for every kind outside the
  list.
- "A long-lived server or a socket between sessions" stays rejected. Mail to
  a sitting uses a file.
- #1078 held that the caller "may never carry the answer back" and that
  "nothing the calling program can write counts". The owner asked for the
  flow a subagent has. For the three kinds of the list, and only when the
  operator's file names them, that constraint is given up, and the record
  says so on every such answer. For everything else it is now a law
  (`never_passed_on`).
- #1078 asked for "proof that the command was run at a terminal by a
  person". There is none to be had under one user, and this RFC claims none.
- `continues_only_its_own` (#1071) reads `had_operator` from the journal as
  "any operator's answer". It becomes: a sitting of this session ran at a
  terminal. An answer that came through `approvals` or `answer` does not
  count, because `absent_never_session` (below) leaves nothing of it for a
  later sitting. Without that law the two would disagree.
- The exploration report that led to the first RFC said "no stdin channel
  carries an answer" and "no program can be named to answer". The first is
  still true. The second is now: no program answers unless the operator's
  file lists the kind, and never outside the closed list.

## Proof obligations

Laws first. Nothing below is wired before its theorems are proved and its
mutants killed.

### `native::absent`, two functions more

```text
takes(fits: bool, found: Found) -> Taken
Found { own: bool, inside: bool, seen: bool }
Taken = Take | Skip(Why)                  Why = NotOwn | Outside | Seen | Unfit

waits(present: bool, wait: Option<u64>) -> Option<u64>
```

`own`: the session is driven and no sitting of it ran at a terminal.
`inside`: the line lies after the running sitting's `opened` line and before
its `closed` line. `seen`: its ID is in the journal. `fits`: it is one whole
line within the bound that parses. The host reads the four; the kernel
decides.

- `takes_only_its_own`: `Take` only if `own`.
- `outside_never_taken`: `Take` only if `inside`.
- `seen_never_again`: `Take` only if not `seen`.
- `unfit_never_taken`: `Take` only if `fits`.
- `fit_line_taken`: a fitting, unseen line inside its own sitting is taken.
- `first_skip_stable`: the reason is the first that holds, in the order
  above.
- `unset_never_waits`: with no operator and no `wait`, `waits` is `None`.
  With `native::approval::need` this is today's `no_operator_never_asks`,
  kept: the host passes "present" to `need` only when `waits` is a number.
- `absent_wait_bounded`: with no operator, a wait is at least 1 and at most
  3,600 seconds, whatever was written.
- `present_wait_unchanged`: with an operator, `waits` is the operator's
  `[ask] wait_s`, as today.

Mutants: each of the four checks dropped; two reasons swapped; always `Skip`;
no upper bound; a wait with nothing set.

### `native::relay`, new, beside `native::approval`

```text
passes(kind: Kind, verdict: Answer, through: Through, listed: bool, present: bool) -> Passed
Kind    = Change | Network | Web | Folder | SignIn | Deliver | Publish | Commit
        | Outside | Owed | Grant | WayOut
Through = Terminal | Approvals | Program
Passed  = Take | Refuse(Why)              Why = NotListed | NeverPassedOn | NoSessionForm
```

The host names the kind from the call's reaches and from the request's own
kind. That naming is tested: a table with one row for each request the engine
can raise, and a test that fails for a request without a row.

- `no_always_taken`: a refusal is taken, for every kind and path.
- `program_yes_needs_listed`: a yes through `Program` is taken only if
  `listed`.
- `program_yes_closed`: a yes through `Program` is taken only for `Change`,
  `Network` or `Web`. A kind added later is not passed on until a law says
  so.
- `never_passed_on`: for each of `Folder`, `SignIn`, `Deliver`, `Publish`,
  `Commit`, `Outside`, `Owed`, `Grant` and `WayOut`, a yes through `Program`
  is refused with `listed` true. A corollary, stated by name for the claims
  register and the mutants.
- `absent_never_session`: with no operator, `Session` is refused on every
  path.
- `terminal_unchanged`: through `Terminal` with an operator, `passes` is
  `Take` for every verdict. Today's box does not change.
- `approvals_once`: through `Approvals`, `Once` and `Refuse` are taken for
  every kind.
- With `native::approval::settle` (`approval_never_lifts_deny`,
  `pass_needs_answer`) and `native::asked` (`answer_takes_only_the_named`,
  `one_answer`): an answer on any path passes only a call a site asked
  about, only the request it names with the digest shown, and once.

Mutants: a listed `Publish` passed on; a listed `Outside` passed on; an
unlisted `Network` passed on; `Session` taken with no operator; a refusal
refused; `Approvals` taking `Session`.

### Models

`spec/HarnessInbox.tla` (new, planned): two senders, three messages that may each be
appended twice, a stop, one session with two sittings, a crash at any step
and a resume.

| Property | Says | Mutant that must break it |
|---|---|---|
| `OneFate` | every appended message ends as exactly one of delivered, refused, bounced, lapsed | `DropAtEnd`: lines after the last read are ignored |
| `AtMostOnce` | a message is given to the model at most once, appended twice or not, crash or not | `TakeTwice`: the ID is not looked up. `RetakeOnResume`: a sitting takes lines of an earlier one |
| `NeverMidCall` | delivered only when a request is assembled | `MidCall` |
| `OrderKept` | one sender's messages are delivered in the order they were appended | `ByArrival` |
| `OutsideNeverTaken` | a line appended with no sitting running is never taken | `TakeStale` |
| `StopStops` | after a stop is taken no call is dispatched and no mail is delivered | `RunAfterStop` |
| `DataOnly` | no line changes a grant, a standing or the allowance of requests | `Renew`: mail restarts the allowance, as a typed message does |
| `OwnOnly` | a session that ran at a terminal takes nothing | `AnySession` |

Probes, each of which must be reachable: a message sent during a turn
reaches that turn; two senders interleave; a message bounces at the end; a
sender reads `lapsed` after a crash.

`spec/HarnessAsk.tla` (extended): an answer has a path, a request has a kind
and a deadline, and one session has no operator. Added: `PassedOnWithinList`,
`NeverSessionAbsent`, `ExpiredRefused` (after the deadline the call is
refused and a late answer changes nothing) and `OneAnswerOneCall` over two
answerers that race. Mutants: `PassOnPublish`, `SessionAbsent`, `TakeLate`,
`BothApplied`. Its existing `KeepOnStop`, `ReopenOnResume` and
`ReuseApproval` cover a stop, a resume and reuse on the new paths as they
are.

### Tested and unproved

The file's appends and reads; `send`, `wait`, `stop`, `answer`; the box
drawn by `approvals`; the table of kinds; the host's lines in the journal.
The cases are listed under Evidence.

### Referent, universe, site

- `m-…` is the ID in the message's own line. `r3` is the engine's request
  ID, unique in a session and never reused (`one_answer`). `digest` is the
  host's digest of the call, the one the box shows.
- `through the calling program` and `in a terminal (approvals)` name the
  verb that appended the line. They record a path, not a person, and the
  claims register says so in those words.
- Universe: the lines of one session's inbox. A line that does not parse is
  counted, skipped and named in the journal. A last line cut short is left
  out and said so.
- Site: the edge, before `mail-send` for mail and at the queue for an
  answer. A line the host cannot read is skipped, never guessed.
- `writfold-inbox/1` is a new schema name. Its `[[sort]]` row goes into
  `laws/laws.toml` with the kernel.

## Design

### The way in: one file

`<KB repository>/.git/writfold/journal/session-<id>.inbox.jsonl`, beside the
journal and private to the operator's user. A contained command cannot write
it: the sandbox binds `.git` and the KB read-only, so an agent cannot send
itself mail as a program.

- Each line is one `O_APPEND` write under 4 KiB that begins with a newline,
  the discipline of the gate's attempts ledger: two writers never
  interleave, and a fragment a killed writer left never joins the next line.
- A driven sitting appends `opened N` when it starts and `closed N` when it
  ends, then reads the file once more up to its own `closed` line. The
  file's order is the order of events. A line between the two is taken or
  bounced by that sitting, and the journal says which. A line after `closed`
  is never taken, and its sender, reading back, sees that for itself.
- A sitting that was killed wrote no `closed`. `send` to a session whose
  journal is not locked appends nothing and says no sitting runs. The next
  sitting journals `lapsed` for every earlier line that no journal line
  accounts for, so every line ever appended has a line in the journal.
- A reader thread looks at the file's size five times a second and gives new
  lines to the session's thread through the seam the terminal uses
  (`drive/aside.rs`, `Aside::heard`). The engine still sees one event at a
  time, in the journal's order, so a replay is the same session.
- `Sender` gains `Program`. A message is `Event::Mail { from: Program, id,
  to, text }` and takes the operator's mail path: `mail-send`, the box,
  `mail-deliver`. A stop is the interrupt the terminal sends. An answer is
  `Event::OperatorAnswer` with a new field, `through`.

### The way out: the journal

The journal already holds every event, and `journal::peek` reads one that is
open. Two host lines are added, written as `reconciled` lines are: `fate`
(a program's message, and which of the four) and `waits` (a request raised
with no operator: its ID, kind, digest, deadline, and the whole-request rows
the pager would draw, made by the same function). `wait` and `approvals`
read lines. They run no engine and decide nothing, and a golden test holds
the rows of `waits` byte-equal to the pager's.

### Why a file and not a socket

| | A file beside the journal | A Unix socket | A named pipe |
|---|---|---|---|
| The sitting crashes | lines stay; the next sitting accounts for each | what was in flight is gone; a stale socket file is left | lost |
| A message is lost | cannot be: it is on disk before `send` returns | only if the sender keeps it and sends again | yes |
| A message is repeated | taken once, by ID | needs the same ID and a record anyway | twice |
| Two callers | two appends, one order | two connections, an accept loop | interleave past 4 KiB |
| The sitting ends between send and delivery | the order of `closed` decides, for both sides | a write that fails, or succeeds too late | the writer blocks |
| Sent before the sitting is up | `send` waits for `opened`, or says no sitting runs | connection refused, try again | blocks |
| New code | appends, one reader thread | a listener, framing, timeouts, cleanup | less, and wrong |

The socket's one gain is speed. A fifth of a second is nothing beside a
model request.

### What must be fixed first, from #919

- **Mail to `main` needs nothing first.** A message taken while one of
  `main`'s calls runs is judged when the call returns and is in `main`'s
  next request. One taken during `main`'s last request finds the turn ended
  and bounces. That is the right fate, and it is told.
- **Mail to a child's address waits for #919.** Today the `mail-send`
  consult is held until the running work ends, and one piece of work runs at
  a time, so a child can end before mail for it is queued. #919 decides
  which calls may be out together and has "mail to a living child is queued
  when it is sent" as a check. Until it lands, `send --to` anything but
  `main` is refused with that reason.
- The mail cases below are written against `main` first and run again
  against a child when #919 lands. They are the outside test of that fix.

### A request that waits

- `Setup` carries the wait (seconds, from `waits`). In `raise` and `stood`,
  "no operator" becomes "no operator and no wait". Nothing else that reads
  `no_operator` changes: `ask` is handed to the caller (#1076), and no tool
  root is offered.
- A request raised with no operator always has a deadline. `expire_asks`
  closes it, as today.
- `approvals` is the session's box (`writfold-harness-view`, `decide`) on a
  terminal edge of its own, over the `waits` lines of running sittings. It
  appends `answer` lines and holds no engine.
- The sitting asks `relay::passes` before it turns an `answer` line into an
  event. A line it refuses is journaled with the reason, and `answer` prints
  it.

### Cost

| Part | Rust | Tests | Proofs and models |
|---|---|---|---|
| The inbox; `send`, `wait`, `stop`; mail from a program | about 450 lines | about 500 | `takes`: 40 lines of Rust, 70 of Lean. `HarnessInbox.tla` (planned): about 250 lines, 9 mutants |
| A request that waits; `approvals`; `answer` | about 500 lines | about 500 | `waits` and `relay`: 80 lines of Rust, 150 of Lean. `HarnessAsk.tla`: about 120 lines more, 4 mutants |

And what does not show in lines: a second way into a running process; a
private file format to keep; five verbs to document; two places in the
proofs queue; and "a caller cannot approve" turned from a rule with no
exception into a law with a listed one.

## Compatibility and reversibility

None is owed. A journal written before this has no `through` on an answer and
is read as `Terminal`. A session with no inbox file takes no mail. Reverting
removes the verbs and the two keys; the journal's lines stay readable.

## Alternatives

- **Steering, not mail.** A message the operator types during a turn is a
  prompt: judged at `prompt-submit`, kept word for word through a cut, and
  it renews the allowance. A program's words must do none of that. Mail
  already is data with a named sender. Rejected.
- **An address for the caller, so that the model can mail it.** The caller
  cannot be known to read, so `delivered` would be untrue, and every word
  the model says is in the journal already. Rejected; `wait` reads.
- **A socket, a pipe, a server.** The table above.
- **`--mail` on the start command** (the sketch in #1077). A verb reads
  better beside `wait` and `stop`, and the start command keeps one meaning.
- **The request shown in any open Writfold session.** It would reach the
  operator where they already are. It needs every session to watch the
  others' journals, and a box about another session's call in the middle of
  this one's work. Not now. A count in an open session's status box
  (`1 request waits in another sitting`) is the cheap half, left until
  `approvals` has been used.
- **A passphrase the operator types with each answer.** It is the one thing
  here a program cannot make up, as long as nobody replaces the file that
  checks it. It costs a secret to keep, a prompt on every answer, and a
  claim of assurance that one user's files cannot back. Not built. It is the
  question to reopen if passing on is ever widened.
- **Passing on every kind the operator lists.** The list is the operator's,
  but publishing, credentials and leaving the sandbox are where a made-up
  yes cannot be taken back. Fixed by law.
- **Only the operator's own answer, no passing on.** Simpler and stricter,
  and what #1078 first held. It loses the case the owner asked for, where
  the person sits at the calling tool and answers there. It is the default:
  `relay` is empty.

## Evidence and tests

Against the loopback provider and recorded streams. Nothing is run against a
real provider.

Mail:

1. A message sent while a command of `main` runs is in `main`'s next
   request, after the command's result, once.
2. Two senders, a hundred messages each, at once: every one has one fate,
   each sender's order is kept, no line is cut.
3. The same ID sent three times is delivered once.
4. The sitting is killed between the append and the take: the next sitting
   says `lapsed`, and the model never sees the message.
5. Killed between the take and the delivery: the next sitting says
   `bounced`.
6. Sent as the turn ends: the sender reads `bounced` or `lapsed`, never
   `delivered`, and never nothing.
7. The sixty-fifth waiting message is refused and nothing is dropped.
8. A line over the bound, a line that is not UTF-8, a line that does not
   parse: skipped, counted, named.
9. A rule at `mail-deliver` denies: `refused`, with the rule's words.
10. A contained command of the sitting tries to write the inbox: the file
    system is read-only.
11. `send` to a session that ran at a terminal, and to one whose sitting is
    over: not sent, exit 2.
12. A message renews nothing: the allowance and the `--seconds` bound are
    the same with it and without it.
13. `stop` while a command runs: the command and its descendants end, the
    turn ends `interrupted`, the draft is written.
14. `wait --after N` twice prints no row twice.

Answers:

15. With nothing set, a call that asks is refused at once (today's test,
    kept).
16. With `wait_s`, `wait` returns 8, and its rows are byte-equal to the
    pager's rows for the same request.
17. `answer` for a listed kind dispatches that call once. The same line
    again is `late`.
18. `answer` with another digest, for another request, after the deadline,
    after a stop and after a resume: each changes nothing and says why.
19. `answer yes` for publishing, `outside`, a folder, an owed step and a
    tool root, each with the kind listed: refused, `never passed on`.
20. `answer no` for the same five: taken.
21. `approvals` in a pseudo-terminal answers once. With standard input not a
    terminal it refuses to start. It has no flag that answers.
22. A yes through the program and one from `approvals` race: one is applied,
    the other is `late`, and the journal names the path of the one applied.
23. The time limit passes with the caller dead: the call is refused, the
    turn goes on, the last line says `needs-operator=1`.
24. The comparison test of the first RFC, restated: with nothing set, an
    engine with no operator still dispatches exactly what an engine with an
    operator who refuses everything dispatches.
25. A session that took an answer through `approvals` is still continued by
    a program, and holds no approval from it.

## Rollout

Under tracker [#1070](https://github.com/writfold-dev/writfold/issues/1070),
with #1077 and #1078 as the two parents. Each step is safe alone. The first
RFC's law and surface come first (#1071, #1074, #1075, #1076).

| Issue | Under | What | Needs | Release |
|---|---|---|---|---|
| [#1081](https://github.com/writfold-dev/writfold/issues/1081) | [#1077](https://github.com/writfold-dev/writfold/issues/1077) | `spec/HarnessInbox.tla` (planned) and `native::absent::takes`, proved and called by nothing | #1071; proofs first | v0.6.0-dev.95 |
| [#1082](https://github.com/writfold-dev/writfold/issues/1082) | [#1077](https://github.com/writfold-dev/writfold/issues/1077) | The inbox file; `send`, `wait`, `stop`; mail from a program to `main` | #1081, #1074, #1075 | v0.6.0-dev.95 |
| [#1083](https://github.com/writfold-dev/writfold/issues/1083) | [#1077](https://github.com/writfold-dev/writfold/issues/1077) | The fourteen mail cases as tests | #1082 | v0.6.0-dev.95 |
| [#1084](https://github.com/writfold-dev/writfold/issues/1084) | [#1078](https://github.com/writfold-dev/writfold/issues/1078) | `native::relay`, `native::absent::waits` and `spec/HarnessAsk.tla` extended; proved and called by nothing | #1081 (one place in the proofs queue after it) | v0.6.0-dev.97 |
| [#1085](https://github.com/writfold-dev/writfold/issues/1085) | [#1078](https://github.com/writfold-dev/writfold/issues/1078) | `[absent] wait_s`: a request waits, `wait` prints it whole, the time limit | #1084, #1082, #1076 | v0.6.0-dev.97 |
| [#1086](https://github.com/writfold-dev/writfold/issues/1086) | [#1078](https://github.com/writfold-dev/writfold/issues/1078) | `approvals`: the operator answers in their own terminal | #1085 | v0.6.0-dev.97 |
| [#1087](https://github.com/writfold-dev/writfold/issues/1087) | [#1078](https://github.com/writfold-dev/writfold/issues/1078) | `answer` and `[absent] relay`: passing on, for the closed list, recorded as through the program | #1086 | v0.6.0-dev.97 |
| [#1088](https://github.com/writfold-dev/writfold/issues/1088) | [#1077](https://github.com/writfold-dev/writfold/issues/1077) | `send --to` a child's address, and the mail cases again against a child | #919, #1083 | v0.6.0-dev.99 |

`approvals` comes before `answer` on purpose: the path on which the operator
reads Writfold's own rows exists before the one on which they do not.

Not filed, and only if use asks: the count of waiting requests in an open
session's status box; a passphrase.

## Unresolved questions

None blocks. Three defaults were taken, each the owner's to change:

1. **May `network` ever be passed on?** A contained command with the network
   can send the work tree's contents anywhere. Taken: it may be listed, and
   the list is empty unless the operator writes it.
2. **`wait_s` has no default.** Nothing waits unless the operator writes a
   number. A default would leave sittings waiting on machines where nobody
   knows to look.
3. **`approvals` may answer every kind, once.** It is the box a session
   shows. The other choice is to keep publishing and `outside` for a session
   the operator opened themselves.

## Decision log

- 2026-12-23: asked for by the owner after the first RFC was accepted: a
  caller should be able to talk to a sitting while it works and bring it the
  person's answer, as with a subagent, and mail from outside should be the
  test of the harness's own messaging. Accepted under the owner's standing
  approval.
- 2026-12-23: decided. A file and not a socket. Mail and not steering. The
  journal is the way out, with two host lines. `approvals` before `answer`.
  Passing on is off by default and closed by law to three kinds. No answer
  for the session with no operator, which is also what keeps
  `continues_only_its_own` true. Writfold records the path of an answer and
  cannot know the person: the RFC says so, and the guide must.
