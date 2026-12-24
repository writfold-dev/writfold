---
rfc: "2026-12-24-approval-modes"
title: "Asked only to leave the sandbox: work folders, Git by the host, and four modes"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-24
updated: 2026-12-24
issue: "https://github.com/writfold-dev/writfold/issues/1291"
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Asked only to leave the sandbox

## Summary

The operator is still asked often, and most of the questions are "run this
outside the sandbox". They are asked because the sandbox is smaller than the
work: the work lies in a second repository or worktree, and Git cannot be
written. A mode that silences contained work removes none of them.

This RFC does three things, in this order:

1. **The sandbox holds the work.** A *work folder* makes a second folder part
   of the work tree with one answer. The host makes commits
   ([#853](https://github.com/writfold-dev/writfold/issues/853)) and
   worktrees. The `run` tool says which rung is the small one.
2. **Four modes, named by what they ask**: `confirm`, `auto`, `flow` and
   `open`. `flow` asks only when something leaves the sandbox. `open` has no
   sandbox and no questions, is entered only by a flag at start and is on the
   screen all the time.
3. **Questions that stay do not stop the work**: a call that waits is set
   aside and the agent goes on; several of one kind are answered together;
   and what ran unasked is listed, with a way to undo it.

The screens are in [docs/design/modes.md](../design/modes.md).

It amends the [operator decisions RFC](2026-12-18-operator-decisions.md)
("Auto mode"), [approvals by reach](2026-12-22-approvals-by-reach.md) (a
write folder can be covered, by a grant of its own) and
[committing from a session](2026-12-22-commit-from-the-session.md) (work
folders, the push answer).

## Motivation

### What was asked

Field experience with v0.6.0-dev.90.x, read from session journals of three
days: 18 permission requests and one `ask` question. Eight of the requests
fell in the first six minutes of one session, one every 45 seconds.

| Reach | Asks | Answered | Session answer possible |
|---|---|---|---|
| Network | 10 | 9 yes once, 1 no | none: every command was read by a shell |
| Folders to read | 3 | 3 yes; the session box ticked on the second | yes, and two later calls then ran unasked |
| `outside` | 5 | 4 yes once, 1 still open when read | never |
| A change, publishing | 0 | | |

The journal records an answer's time and not the request's, so a wait is
known only as the time between two answers, the model's time included: 8 to
160 seconds, a median near 30.

By what the command was for:

| Class | Asks | Worth asking | What makes it unnecessary |
|---|---|---|---|
| `outside`: the work lies in a second repository, in a worktree the agent made; Git writes there | 2 | once, as "work in this folder" | a work folder; `commit` and `worktree` made by the host |
| `outside`: looking for installed tools and reading files elsewhere, nothing written | 3 | no | `read` folders, which have a session answer; a description that says so |
| Network: reading a forge, a new one-line script each time | 5 | once | the network for the session in `flow`; then named hosts ([#982](https://github.com/writfold-dev/writfold/issues/982)) |
| Network: posting to a forge | 5 | yes, each; the one refusal was here | nothing; later a forge tool that shows the text ([#937](https://github.com/writfold-dev/writfold/issues/937)) |
| Folders to read | 3 | once each | built ([#981](https://github.com/writfold-dev/writfold/issues/981)); the answer was found on the second box |

About 7 of 18 were worth a question, and 5 of those were posts.

No `outside` call needed a socket, a service, a port or a sign-in. Each
needed a folder: to read it, to write it, or to write the Git directory that
belongs to it. The agent asked for the last rung because no smaller rung
writes a second repository, and because the description of `run` does not
say that reading elsewhere is `read`.

A session started inside a linked worktree meets the same wall with no
second folder at all: its index and refs lie in the main checkout's Git
directory, so every commit goes `outside`.

### How others do it

Read from their public documentation on 24 December 2026.

| Tool | The axes | Switching | Contained by | What it gives up |
|---|---|---|---|---|
| pi | None. It has no permission system and does not ask before a tool call; its documentation tells the user to put it in a container when stronger bounds are wanted. A gate can be written as an extension. [1][2][3] | Nothing to switch | Nothing | Any protection against a mistake or an injected instruction, unless the user builds it |
| oh my pi | An approval mode over read, write and exec tiers; `yolo` is the default; restricted folders ask even then [4] | A flag and a settings screen | Nothing: its documentation says approval is not containment | The default protects little, and a subagent runs without prompts once its task was approved |
| Claude Code | Six modes (manual, accept edits, plan, auto, don't ask, bypass); allow, ask and deny rules where deny wins; an optional sandbox for shell commands with an allowed-host list [5][6][7] | Shift+Tab, a start flag, a default in settings; bypass only from a flag; a project cannot make auto or bypass the default; the status bar names the mode | The sandbox is off by default and its own documentation does not call it a security boundary; in auto mode a classifier model judges each action | In auto, a model's judgment stands where a rule stood; the layers are many |
| Codex CLI | Two axes: a sandbox (read-only, workspace-write, full access) and an approval policy; optionally a reviewer model that answers for the user; a flag that drops both [8][9] | Flags, profiles and a `/permissions` screen | The operating system. The network is off in workspace-write, and `.git` stays read-only inside a writable root | A hard boundary means friction exactly where work needs the network or Git; with the reviewer, a model decides the escalations |
| opencode | Allow, ask and deny per tool and pattern; everything is allowed by default; answers once, always or reject [10][11] | An agent switch (build, plan); configuration, where a project overrides the user | Nothing: its security note says permissions are not isolation | Rules are advice, and a subagent's rights are its own, not a subset of its parent's |

Two of the five are quiet because they have nothing to ask about, and say so.
The two with a boundary meet Writfold's friction at the same two places, the
network and Git. Writfold already has the boundary; what it lacks is a tree
wide enough, a way to write Git that is not `outside`, and one word on the
screen that says how much is asked.

## Behaviour

Not open under any mode: a rule's deny is never a question and never lifted;
`off` stays off; `[outside] never` refuses; a child is never above its
parent; a project file never widens; every call is journaled with who held
it. Rewind takes back the conversation, not files: nothing here promises to
undo a change. The record lists what ran unasked; undoing from it is a design
of its own.

### Work folders

- A **work folder** is a folder the operator adds to the session. From then
  on it is treated as the work tree: bound writable for a command with
  `write`, read-only otherwise; `edit`, `read` and `search` take its paths;
  it is inventoried and its changes attributed; its
  `.git`, `.writfold/` and, for a linked worktree, its Git directories are
  read-only and reserved.
- It is added by `--work DIR` at start, by `/work DIR` in the composer, or
  by a box when a call names a folder to write: **Work in this folder for
  this session**, with the exact path, links followed. The box starts on No.
- Never a work folder: the home folder, the root, a folder that holds one
  of them or the work tree, a place that may hold a sign-in (the list of the
  folders box), a tool root.
- It lives in the session's journal. A resume keeps it and says so. A
  project file cannot name one. `/work` lists them, `/work drop N` ends one,
  and the place line shows `+N folders`.
- A write to any other folder is asked every time, as today.

### Git by the host

The session's Git directory is not made writable. The commit RFC's reasons
hold: hooks, the configuration (`core.fsmonitor`, a pager, an alias, a
credential helper, a filter), a rebase's todo list and a submodule's
directory each name a program that the operator's next `git` would run, as
the operator, outside any sandbox. A linked worktree adds the refs and
objects of every other worktree of the repository. Binding parts of `.git`
does not help, because Git writes its lock files at the top.

Instead the host does the few Git writes a session needs, as the operator,
with every hook off and the filter check of the commit tool:

- **`commit`** ([#853](https://github.com/writfold-dev/writfold/issues/853)),
  in the tree and in every work folder. A session started in a linked
  worktree commits with it and never asks for `outside`.
- **`worktree`**: a new branch and its worktree beside a repository that is
  the tree or a work folder. One box shows repository, branch, base and
  path; the yes also makes the new folder a work folder.
- **`push`** ([#858](https://github.com/writfold-dev/writfold/issues/858)),
  below.

`git commit`, `git add`, `git worktree add` and `git push` typed into `run`
are refused before any box, with one line that names the tool. Fetch and
merge are not host tools in this RFC: a contained `git fetch` cannot write
`.git`, and a base that is not here is the operator's to fetch. If use asks
for it, `worktree` and `commit` gain a fetch of one named remote.

### The smaller rung is said

The description of `run` says, in this order: reading elsewhere is `read`;
writing elsewhere is `write`, which the operator can make a work folder; a
commit is `commit`; a worktree is `worktree`; `outside` is for what no
sandbox can give (a service, a container engine, a desktop, a program of
another system) and is asked. A refusal names the smaller rung in
its `next:` line.

### The modes

A mode says how much is asked. The status line names it always, with what it
asks.

| Call | `confirm` | `auto` (default) | `flow` | `open` |
|---|---|---|---|---|
| Reading; a contained command that does not write | held | held | held | held |
| An edit or a writing command, in the tree or a work folder | asks | held | held | held |
| A commit on a local branch | asks | once per branch | held | held |
| A folder to read, no sign-in | once | once | once | held |
| The network | asks | asks, or by words | once for the session | held |
| A new work folder or worktree | once | once | once | held |
| A folder that may hold a sign-in | every time | every time | every time | held |
| A push of a branch the session made | asks | asks | once per branch | held |
| A push to a default or protected branch; a forced push | every time | every time | every time | held |
| Publishing: a post, a report | asks | asks | asks | held |
| `outside` | every time, or once for a command you answered for | every time, or once for a command you answered for | every time, or once for a command you answered for | held |
| Status line | `confirm · asks before every change` | `auto · asks beyond the work tree` | `flow · asks to leave the sandbox` | `OPEN · no sandbox · nothing is asked` |

The operator's answer by words stands as before: "yes, and do not ask again"
for the words of one plain command covers that command outside the sandbox
for the session.

The mode stands first on the facts line of the status box, as its name and
the words that say what it asks. When the line is narrow the words give way
before the share of the plan that is left, which stays at 80 columns; the
name and `network on` stay; the words of `OPEN` never shorten; one cell
stays free at the right edge. The full order is in
[the design language](../design/language.md#widths), and this amends the
[harness design](2026-12-18-harness-final-design.md), "Widths".

A standing in a file still decides first: `off` is off in every mode, and an
`ask` that the operator's or the project's file declares is asked in
`confirm`, `auto` and `flow`. A mode supplies the word only where no file
says one.

**The network in `flow`.** No mode holds the network alone. `flow` offers one
answer for the session, and the box says what it gives a contained command:
it can send out the work tree, the work folders and the folders shown, and it
can reach services on this machine and on its network. The status line then
reads `flow · network on · asks to leave the sandbox`. `network = "held"` in
the operator's own file does the same, as it does today. When the proxy of
[#982](https://github.com/writfold-dev/writfold/issues/982) is in, the answer
names hosts instead, and the plain one is no longer offered where the proxy
runs.

**What the sandbox hides, and what it does not.** Hidden from a contained
command: the home folder, every sign-in place, credential files inside a
tool root (they read as empty), `/run`, `/mnt`, `/media`, listening sockets,
other processes. Not hidden: the work tree and work folders with every file
in them, a secret left in one included; folders shown; the Git
configuration, which may hold a remote's address; the variables `[run] env`
passes. With the network granted, a page the agent reads or a package's
install script can therefore send the source out, and can talk to whatever
listens on this machine or its network: a database, a development server, a
cloud metadata address. It cannot read a token, because none is inside.
Named hosts close this to the names the operator chose, provided the proxy
refuses loopback, link-local and private addresses and the sandbox has no
resolver. Each name is still a place data can go.

**A push.** A branch the session made, to the remote it names, never forced:
one answer covers that branch for the session in `flow`; each push is
journaled with the commit sent. A default or protected branch is asked every
time, in every mode but `open`. The tool never forces. Publishing text is asked every
time with the text in the box.

### Open

`writfold-agent --open` starts a session with no sandbox and no questions.

- Only the operator turns it on: with `--open`; with `/mode open`, which shows
  a box that says what open means, starting on No; or with their own file.
  **Yes for this session** turns it on and makes it a stop of `Shift+Tab` for
  the rest of that session, as `--open` does. **Yes, and keep it** also writes
  `[mode] open_in_cycle = true` into their file. No model, tool, child,
  project file, message from another session or sitting without a person does.
- A file's `start = "open"` starts in `auto` and says why. A resume never
  keeps it and says `was open; now auto`.
- Refused at start when a ceiling is lower, without a terminal, and for a
  sitting a program drives.
- One notice when it is turned on; with the flag there is no box, because the
  flag is the answer: commands run as the operator, with their files, network
  and sign-ins; no way back: changes to files stay; rewind takes back the
  conversation only; what a rule denies and what a file turns off is still
  refused.
- The status line is in the warning colour, never dimmed, and reads the same
  without colour and in ASCII. The prompt's frame carries the colour.
- Still in force: a rule's deny, `off`, `[outside] never`, guard routes at
  the publish site, the journal, the inventory of the tree and work folders.
- Nothing is asked, publishing and a push included. A command that runs as
  the operator can push by itself, so a question at the push tool would
  promise what the mode does not keep. An operator who wants those asked
  uses `flow`, or names them in `[outside] never`.

It exists because the other choice is worse. Work that cannot be contained
is `outside` today, asked every time and answered yes every time, and a box
that is always answered yes is read by nobody.

### Switching

- `Shift+Tab` goes `confirm`, `auto`, `flow` and round. `open` is a fourth
  stop only after the operator allowed it, in this session or in their own
  file; without it, the row a switch to `flow` leaves says `/mode open` exists.
- `/mode` shows the modes and, for each reach, what is asked now and who
  says so: the mode, the operator's file, the project's file. `/mode NAME`
  switches. `--mode NAME` at start.
- The operator's own file: `[mode] start = "flow"`, and a ceiling for
  sessions below a folder, `[[mode.under]] path = "~/clients" most = "auto"`.
- A project's file: `[mode] most = "auto"` or `"confirm"`, a ceiling. It can
  never name a start mode; a file that does refuses the session start.
- A switch is journaled and leaves one transcript row. A running call
  finishes as it was admitted. A waiting request still waits: a switch
  answers nothing. The next call is judged in the new mode.
- A child is judged in the session's mode, within its own grants
  ([#1202](https://github.com/writfold-dev/writfold/issues/1202)), so it is
  never asked less than its parent.
- A resume keeps `confirm`, `auto` and `flow`, and the session answers that
  a resume keeps today. It never keeps `open`.
- A sitting with no operator
  ([#1074](https://github.com/writfold-dev/writfold/issues/1074)) is never
  looser than `auto`, and stays read-only unless `--write`. A question there
  is a refusal, as today.

### A question that waits

A permission request no longer stops the turn.

- A call that must ask is **set aside**: it returns at once with `waits for
  the operator: request N`, and the agent goes on with work that does not
  need it. The request stands as a tab over the prompt and as a count on the
  status line. It takes the prompt only when no work is left, or when the
  operator presses Tab on an empty prompt.
- An answer starts the call exactly as the box showed it (the digest is the
  call's), and its result reaches the agent at its next step, as a task's
  result does ([#951](https://github.com/writfold-dev/writfold/issues/951)).
  A No reaches it the same way, with the operator's words.
- **An unanswered question is never a yes.** A time limit, a stop, a switch
  of mode, the end of the session and a resume each leave it unanswered or
  close it as a refusal; none runs the call.
- **Work that depends on it does not go on.** The call has had no effect, so
  nothing can read its result. The same call sent again joins the request
  and gets no second one. A turn that ends while a request waits ends
  `waiting`, never settled, and says what waits; a delivery check or an owed
  step that needs the call is not met.
- A question of the `ask` tool stops only the agent that asked it.
- On Review, **Yes to all N** is offered for two or more requests of one
  kind that has a session answer: folders to read, a work folder, hosts.
  Never for `outside`, publishing, a push or a sign-in folder.

What the engine needs: a call state `set aside` beside asking and running;
the operator queue keyed by request with the call's digest, which it has;
the result of a call delivered after its turn step, which background tasks
bring; and a turn's end that knows requests wait.

### What ran unasked

- Every call that changed something or reached the network and ran without
  the operator's answer for that exact call is in the record: who, when,
  what, the result, and who held it (the mode, a session answer, the
  operator's file).
- The record is a view of the journal, computed by one pure function, so it
  cannot leave out what the journal holds. It is complete for changes,
  commits and network calls. Reads, searches and commands that could not
  write are counted, not listed.
- A turn that ran something unasked ends with one row: `8 ran unasked · 4
  changes · 3 network · 1 commit`. `/mode` has the list as its second tab.
- The list has no undo yet: rewind takes back the conversation, not files.
  Undoing a change from the list is a design of its own. In `open`, a
  command's changes outside the tree and work folders are not seen, and the
  record says that on every such row.

## Proof obligations

In `crates/writfold-core`, `native::approval` and `native::run`, with
`proofs/Calculus/Approval.lean` and `Run.lean`. Proved before the code that
uses them.

Work folders ([#1292](https://github.com/writfold-dev/writfold/issues/1292)):
`covers_work` beside `covers_folders`.

- `work_cover_subset`, `work_never_secret`, `work_never_holds` (home, root,
  a holder of the tree, a tool root), `work_only_by_operator`,
  `work_reserved` (Git directories in a work folder), `work_clears_its_rung`,
  `child_work_narrows`.
- `folders_cover_read_only` stays: a folders approval never covers a write.
- Mutants: a sibling covered by a prefix of characters; a sign-in folder
  granted; a holder of the tree granted; a work grant clearing the network;
  a project making a grant; a child without write covered.

Modes ([#1296](https://github.com/writfold-dev/writfold/issues/1296)):
`Mode` is `Confirm | Auto | Flow | Open`, and `standing` takes the declared
word as an option.

- Changed: `mode_never_loosens` becomes `mode_monotone` (what passes in one
  mode passes in the next looser one). `outside_always_asks` holds for every
  mode but `open`.
- New: `flow_holds_only_contained` (a change and a commit, nothing else); `network_needs_operator`;
  `off_stays_off`; `ask_stays_ask`; `ceiling_holds` and
  `project_mode_only_narrows`; `switch_never_opens`; `resume_never_open`;
  `switch_answers_nothing` (also in `spec/HarnessAsk.tla`, with a `Switch`
  action); `child_mode_at_most_parent`; `absent_at_most_auto`;
  `protected_push_always_asks` (for every mode but `open`).

A question that waits ([#1299](https://github.com/writfold-dev/writfold/issues/1299)),
in `native::approval` and `spec/HarnessAsk.tla`: `aside_never_runs` (a call
set aside has no effect before an answer that names its digest),
`unanswered_never_yes` (no way a request closes without an answer runs the
call), `same_call_one_request`, `waiting_turn_not_settled`.

The record ([#1300](https://github.com/writfold-dev/writfold/issues/1300)):
`record_complete` (every admitted call of class change, commit or network
without a once-answer has a row) and `undo_commit_adds` (undoing a commit
moves no ref backwards).
- Kept as they are: `auto_is_standing`, `confirm_asks_commit`,
  `project_never_widens`, `project_cannot_hold`, `rule_deny_stays`,
  `no_operator_never_asks`, `approval_never_lifts_deny`, `pass_needs_answer`,
  the covers by words, folders and hosts, `outside_never_covered` (an
  approval never covers it; only the mode `open` holds it),
  `child_cover_narrows`, and the owed-step laws.
- Mutants: flow holds `outside`; flow holds the network; a key reaches open;
  a resume keeps open; a project raises a ceiling; a mode runs an `off`; a
  switch answers a request; a child looser than its parent.

Tested and unproved: the binds of a work folder, the host's Git commands,
that no hook runs, the proxy.

## Design

- `crates/writfold-core/src/native/approval.rs`, `native/run.rs`: the cover,
  the modes, the ceiling.
- `crates/writfold-harness/src/standings.rs`, `engine/approvals`,
  `engine/rewind.rs`: work grants, the mode per call, `held by:` in the
  journal, a switch event.
- `apps/writfold-agent/src/tools/run/`: binds of work folders; `tools/`
  gains `worktree` beside `commit`.
- `crates/writfold-harness-view`: the status line, `/mode`, `/work`, the
  boxes. Frames in `docs/design`.

## Compatibility and reversibility

A session that adds no work folder and stays in `auto` behaves as today,
except that the status line names `auto`. `--mode`, `--work` and `--open`
are new flags; `[mode]` is a new table, refused in a project file when it
says `start`. Nothing is stored outside the journal and the operator's own
file.

## Alternatives

- **A mode that silences contained work, and nothing else.** It removes none
  of the `outside` requests counted, which were the largest class.
- **Make the session's Git directory writable.** Rejected again, for the
  reasons under "Git by the host".
- **Only `open`, as pi has.** It answers the wish and gives up the one thing
  Writfold has that pi does not. It is offered, by a flag, beside a mode that
  is nearly as quiet and contained.
- **A model that answers for the operator**, as Claude Code's auto mode and
  Codex's reviewer do. Rejected: a decision here is a proved function of the
  call and the standings, and stays one.
- **`flow` holds the network by itself.** Rejected: with the work tree
  readable it is a way out for the source. One answer in plain words, then
  named hosts.
- **`open` still asks before publishing.** Rejected: its commands run as the
  operator and can publish by themselves, and the status line would say
  less than the truth.
- **Name the third mode `sandbox`.** Rejected: `auto` and `confirm` are
  sandboxed too.
- **A project may suggest a start mode.** Rejected: a repository must not be
  able to make its reader quieter.

## Evidence and tests

The counts above are the baseline. Slice 1 is accepted when the session that
produced the five `outside` requests, replayed as a scripted task, asks once
for a work folder and never for `outside`; and when a session started in a
linked worktree commits with no `outside`. Each issue lists its tests.

## Rollout

1. **The sandbox holds the work.** Laws
   ([#1292](https://github.com/writfold-dev/writfold/issues/1292)), work
   folders ([#1293](https://github.com/writfold-dev/writfold/issues/1293)),
   the commit tool
   ([#853](https://github.com/writfold-dev/writfold/issues/853), moved
   forward), the worktree tool
   ([#1294](https://github.com/writfold-dev/writfold/issues/1294)), the
   smaller rung
   ([#1295](https://github.com/writfold-dev/writfold/issues/1295)). Proposed
   as a release of its own right after v0.6.0-dev.91: dev.92 is large, and
   this is met every day. Of the 18 requests it removes the 5 `outside` and
   leaves 1 in their place.
2. **The modes.** Laws
   ([#1296](https://github.com/writfold-dev/writfold/issues/1296)), `flow`
   and the switching
   ([#1297](https://github.com/writfold-dev/writfold/issues/1297)), `open`
   ([#1298](https://github.com/writfold-dev/writfold/issues/1298)). Of the 5
   forge reads it leaves 1 question.
3. **A question that waits, and the record.** Set aside and answered
   together ([#1299](https://github.com/writfold-dev/writfold/issues/1299)),
   after background tasks; what ran unasked, with undo
   ([#1300](https://github.com/writfold-dev/writfold/issues/1300)).
4. **Finer.** Named hosts
   ([#982](https://github.com/writfold-dev/writfold/issues/982)), push
   ([#858](https://github.com/writfold-dev/writfold/issues/858)), declared
   commands ([#983](https://github.com/writfold-dev/writfold/issues/983)).
5. A forge tool stays on
   [#937](https://github.com/writfold-dev/writfold/issues/937); answers for
   a driven sitting stay on
   [#1078](https://github.com/writfold-dev/writfold/issues/1078).

## Unresolved questions

None blocks. Defaults taken, for the owner to change:

1. The default mode stays `auto`. `[mode] start = "flow"` in the operator's
   own file makes `flow` the start.
2. `open` exists, by flag only, and asks nothing.
3. Slice 1 is a release of its own after v0.6.0-dev.91, with #853 moved
   into it.

## Decision log

- 2026-12-24: drafted from a count of the questions in field use and a
  reading of four other tools. The first draft put the modes after the hosts
  proxy and named the third mode `sandbox`; review moved the modes to slice
  2 with the network held by one plain answer, and renamed it `flow`. The
  mocks ([docs/design/modes.md](../design/modes.md)) then settled three
  points: `flow` asks once for a folder to read, `open` asks nothing and has
  no box at start, and a question that waits and the record of what ran
  unasked became a slice of their own.
  Accepted under the owner's accept-by-default rule; the owner reviews,
  amends or rejects afterwards.
- 2026-12-24: at the owner's request `open` can be turned on in a running
  session, through a box that starts on No. Corrected at the same time: rewind
  takes back the conversation, not files.

## Sources

1. pi, README: <https://github.com/earendil-works/pi/blob/main/README.md>
2. pi, security: <https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/security.md>
3. pi, extensions: <https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/extensions.md>
4. oh my pi, approval mode: <https://github.com/can1357/oh-my-pi/blob/main/docs/approval-mode.md>
5. Claude Code, permission modes: <https://code.claude.com/docs/en/permission-modes>
6. Claude Code, permissions: <https://code.claude.com/docs/en/permissions>
7. Claude Code, sandboxing: <https://code.claude.com/docs/en/sandboxing>
8. Codex, approvals and security: <https://learn.chatgpt.com/docs/agent-approvals-security>
9. Codex, auto review: <https://learn.chatgpt.com/docs/sandboxing/auto-review>
10. opencode, permissions: <https://opencode.ai/docs/permissions>
11. opencode, security note: <https://github.com/anomalyco/opencode/blob/dev/SECURITY.md>
