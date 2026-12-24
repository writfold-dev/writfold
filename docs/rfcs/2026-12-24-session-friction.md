---
rfc: "2026-12-24-session-friction"
title: "After the modes: answers that are not given by mistake, a command that folds, and what is still asked"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-24
updated: 2026-12-24
issue: "https://github.com/writfold-dev/writfold/issues/1307"
milestone: "v0.6.0-dev.91.3"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: After the modes

## Summary

The [approval modes RFC](2026-12-24-approval-modes.md) removes most
questions. This RFC is about what a day of work still costs once it is
built, read from the same field use and counted to the end of the session
that RFC stopped in the middle of. It decides five things:

1. **The box and a long command.** A key means the same on every box, and a
   key that cannot act says why. Today the keys that approve a short command
   refuse a long one.
2. **A call's head.** The transcript shows the first line of a command and a
   count of the rest; the pager shows it whole.
3. **A command that was not contained** is never called a violator for what
   was observed around it.
4. **Git by the host, second part**: a worktree beside a repository that is
   only shown, and a fast-forward.
5. **Folders that are kept** for later sessions, in the operator's own file.

Points 4 and 5 amend the approval modes RFC ("Git by the host", "Work
folders"). They are written here, and not as edits to that file, because that
file is being amended for the modes at the same time. Nothing here changes a
mode.

## Motivation

### What was counted

Field experience with v0.6.0-dev.90.x: the session journals of three days.
Three sessions held work: 93 tool calls, 24 permission requests and one
question. The longest was started in one repository, and its work lay in a
new worktree of a second repository beside it.

How it was counted: each `calls`, `operator_answer`, `returned` and `usage`
line of a journal, by a script; a command's class by its arguments (`read`,
`write`, `outside`, `network`) and its words; rows by laying each command out
at 100 and 160 columns with the transcript's own wrapping rule. A wait is
known only as the seconds between two requests to the model, the model's own
time included ([#920](https://github.com/writfold-dev/writfold/issues/920)).

The 14 requests of the longest session, to its end:

| Class | Asked | Answered |
|---|---|---|
| Folders to read | 3 | yes; the session box ticked on the second and third |
| `outside`: a Git write in the second repository (a worktree 1, a fast-forward 3, a commit 1) | 5 | 3 yes, 2 no by mistake |
| `outside`: looking for an installed tool, reading files elsewhere | 3 | yes; one ran into the 120 s limit |
| A folder to write (a script that edits files in the worktree) | 2 | yes |
| `outside`: a headless browser against a server on the loopback address | 1 | yes |

Without the 54 minutes one request waited for an operator who was away, that
is a question every 67 seconds. Five of the operator's seven messages were
about the questions and not about the task.

### What the modes and work folders leave

Tested against that session, call by call:

| Class | Today | Modes alone, in `flow` | With work folders, `flow` | With this RFC, `flow` | `open` |
|---|---|---|---|---|---|
| Folders to read | 3 | 3 | 3 | 3 the first time, 0 in a later session | 0 |
| Worktree | 1 | 1 | 1 box, if the repository is made a work folder first (1 more); else `outside` | 1 box | 0 |
| Fast-forward | 3 | 3 | 1 to 3, `outside` | 0 (once per branch in `auto`) | 0 |
| Commit | 1 | 1 | 0 (once per branch in `auto`) | 0 | 0 |
| Looking for a tool | 3 | 3 | 1 to 3 folder questions, if the model follows the new description | the same | 0 |
| A folder to write | 2 | 2 | 0 | 0 | 0 |
| A browser check | 1 | 1 | 1 | 1, until it is measured ([#1317](https://github.com/writfold-dev/writfold/issues/1317)) | 0 |
| **All** | **14** | **14** | **7 to 12** | **6 to 8, then 2 to 5** | **0** |

`flow` alone removes none of the 14: the session made no change inside its
tree and no network call. Work folders remove the two write requests and the
commit for certain. Of the nine `outside` requests they remove two, turn
three into folder questions and leave four. The combined command of that
session, a fast-forward, a script that edits six files and the checks after
it in one line, is the case: one Git verb takes the whole line `outside`,
uncontained and unobserved.

### What else cost time

| Seen | Count | Cost |
|---|---|---|
| A long command in the box refused by the keys that approve a short one | 2 of 2 long commands | two scripts written again (about 2,300 output tokens each), three messages about the box, about 70 presses of `↓` for the next three |
| A command's whole text in the transcript | 12 of 24 calls took more than 3 rows; two took 97 rows each at 100 columns | about 330 rows of commands, against at most 4 rows of output a call |
| A head dim in the middle of its first row | 7 of 15 wrapped heads at 160 columns | reads as a fault ([#1308](https://github.com/writfold-dev/writfold/issues/1308), a bug with no decision in it) |
| Reading and editing files beside the tree with `run` | 12 of 19 commands read files; 4 edited by a script; `edit` 0 of 93 calls | long commands, results with no line numbers, a question each |
| Bash syntax and `~`, in a shell that is `sh` with `/tmp` as home | 3 of 19 commands | each ran again ([#1312](https://github.com/writfold-dev/writfold/issues/1312)) |
| A command outside the sandbox blamed for another program's commit | 1 of 9 | an error result; the agent stopped and drafted a report |

Not seen: a failed `edit` (none was tried), a cut of the context (the
largest request held about 41,000 tokens), output cut at the wrong place.

## Behaviour

### The box and a long command

Today ([#1309](https://github.com/writfold-dev/writfold/issues/1309)): a
command of more than six rows scrolls in a window of six. `↑` and `↓` scroll
it and do not move between the choices; the focus starts on No; Enter on Yes
does nothing until the last row was shown. So `↑` then Enter approves a
short command and refuses a long one.

The rule that no key answers what was not read stays. Decided:

1. `↑` `↓` (`j` `k`) move between the choices on every box. `PgDn`, `PgUp`,
   Space and the wheel page the command.
2. The window takes the rows the screen has left after the status box, the
   tabs, the facts, the choices and the foot, and never fewer than six. A
   command that fits is read when it is drawn.
3. While rows are unread the Yes row says so, in the warning tone:
   `Yes   after the last row · PgDn shows 24 more of 97`.
4. `y`, `1` and Enter on Yes show the next window while rows are unread. The
   press that brings the last row answers nothing, and the box takes an
   answer again 300 ms after that frame, as a tab that opens does.
5. The last row shown in the whole request (`Ctrl+O`) counts as shown.
6. Enter on No, `n` and Esc refuse, as today.

```text
 main wants to run outside the sandbox

 │  $ cd site && python3 - <<'PY'
 │    from pathlib import Path
 │    …                                      (as many rows as the screen has)
   rows 1-24 of 97

 1  Yes     after the last row · PgDn shows 24 more of 97
 2  No      do not run it
 3  Other   do not run it, and say what to do instead

 PgDn more · n no · o other · Ctrl+O whole
```

### A call's head

Today ([#1310](https://github.com/writfold-dev/writfold/issues/1310)): a
call that ran shows its whole command as one paragraph with `\n` for each
line break; a refused one shows it with its line breaks, never cut.

Decided:

- The head shows the subject's first line, on two rows at most; a longer
  first line ends in `…`.
- When the subject has more lines, one dim row under the head says how many,
  and is never part of a copy: `… 39 more lines · Ctrl+O`.
- The same for a call that runs, one that returned, one that was refused and
  a child's call. A refusal's four parts stay whole.
- The pager shows the command whole, with its line breaks as rows and `┆` on
  a row that goes on from the one above, as the box does.
- What a terminal would act on is shown as text in every row drawn from a
  model's or a program's bytes
  ([#1315](https://github.com/writfold-dev/writfold/issues/1315)).
- The box is unchanged.

```text
● Run(cd site && python3 - <<'PY')
  … 39 more lines · Ctrl+O
  ⎿ built
    exit 0 · changed 6 files · #31
```

This amends the [design language](../design/language.md): "A refusal is
never folded" is said of its parts.

### A command that was not contained

Today ([#1311](https://github.com/writfold-dev/writfold/issues/1311)): for a
command outside the sandbox every observed change counts as its own, and one
in `.git`, `.writfold/` or the KB makes the result `violation: it changed
what it had no right to`, an error. A search that wrote nothing got it
because another program committed while it ran. An approved `git commit`
outside the sandbox gets it by the same rule.

Decided: nothing observed tells an uncontained command's writes from another
program's, so it is never judged from them. The result lists what changed as
`changed while it ran, by it or by another program … (it was not
contained)`, the receipt says `changes not attributed`, and the status is
not an error on that account. A contained command is judged as today
([#954](https://github.com/writfold-dev/writfold/issues/954)).

In the mode `open` every command is uncontained, and a build during which
another worktree commits would otherwise end as a violation each time. This
should be in before `open` is used in a repository with several worktrees.

### Git by the host, second part

([#1313](https://github.com/writfold-dev/writfold/issues/1313)). Amends
"Git by the host".

- `worktree` also takes a repository that the session shows read-only. The
  box is the same. Yes makes the worktree and makes only the new folder a
  work folder; the repository stays read-only to commands.
- `forward`: the host moves a branch that is checked out in the tree or a
  work folder forward to a commit that is here. Only a fast-forward. Refused
  without a box when the commit is not here, when the branch's tip is not an
  ancestor of it, or when a changed file stands in the way. Hooks off. Asked
  as a commit is: `confirm` asks, `auto` once per branch, `flow` holds it.
  Fetch stays out.
- A contained command that fails because Git's directory is read-only ends
  with one `next:` line: the tool for its verb, or that no tool of Writfold
  does it and `outside` is the rung. `git merge --ff-only`, `git pull
  --ff-only` and a rebase onto an ancestor typed into `run` are refused
  before any box with the line that names `forward`.

### Folders that are kept

([#1314](https://github.com/writfold-dev/writfold/issues/1314)). Amends
"Work folders".

- The folders box and the work-folder box gain one checkbox under "Wider
  than this call": **Keep for sessions started in this folder**. It is sent
  only with Yes and with the session answer.
- It is written to the operator's own file as `[[kept]]`: `tree`, `read`,
  `work`, full paths with links followed.
- A session started in that tree has them in force and says so in its
  opening rows; `/work` marks them `kept`; `/work drop N` asks whether to
  forget one for later sessions; `--no-kept` starts without them.
- Never kept: a folder that may hold a sign-in, the home folder, a holder of
  the tree, a tool root; nothing of `outside`, the network or publishing.
- A project's file cannot keep one. A sitting with no operator does not read
  them. A kept folder that no longer leads where it did is dropped and named.

## Proof obligations

- **`native::run`** (a command that was not contained):
  `uncontained_never_violates`, `uncontained_never_owns`,
  `contained_unchanged`. Mutants: an uncontained change in `.git` judged a
  violation; an uncontained change counted as the command's own.
- **`native::approval`** (`forward`): `forward_is_commit_class` (it is
  judged in each mode as a commit on the same branch is);
  `worktree_grants_only_new`. Mutant: a worktree's yes covering the
  repository.
- **`native::approval`** (kept folders): `kept_is_session_grant`,
  `kept_only_in_its_tree`, `kept_never_secret`, `kept_only_by_operator`.
  Mutants: a kept folder in force in another tree; a kept sign-in folder; a
  project file that keeps one.
- **Tested and unproved:** the box's reducer (a property test: no sequence
  of keys gives a yes before the last row was drawn and the box is armed
  again), the layout of a head, the host's Git commands and that no hook
  runs, the write of the operator's file.
- **Referent:** `forward` names a branch by the worktree it is checked out
  in and a commit by its id, resolved by the host; a kept folder is its
  canonical path.

The box and the head have no decision logic: what an answer may pass is
unchanged.

## Design

- `crates/writfold-harness-view/src/decide`: `keys.rs`, `draft.rs`
  (`seen_end`, the window from the room's height), `permission.rs` (the Yes
  row), `foot.rs`.
- `crates/writfold-harness-view/src/layout.rs` (`head`, a fold row),
  `scene.rs` and `scene/calls.rs` (the subject kept with its line breaks;
  escaping at layout), `refusal.rs`.
- `crates/writfold-core/src/native/run.rs` (`could`, `attribute`), then
  `apps/writfold-agent/src/tools/run/blame.rs` and `said.rs`.
- `apps/writfold-agent/src/tools/`: `forward` beside `commit` and
  `worktree`; `apps/writfold-agent/src/roots` for the kept folders.
- Frames in `docs/design/src` for the box, the head and the two checkboxes.

## Compatibility and reversibility

A journal written before the head folds replays with folded heads; the bytes
of a subject are unchanged. `[[kept]]` is a new table of the operator's own
file and is refused in a project's file. A session that ticks nothing
behaves as before. Reverting the box's keys or the fold changes no file.

## Alternatives

- **Leave the box and rely on `flow` and `open`.** In `flow` a long command
  outside the sandbox still asks, and that is where it was refused.
- **Let Yes act on a command that was not read to its end.** Rejected: it is
  the one promise of the box.
- **Show a title the model writes, as other tools do.** A `run` call has a
  `why` only when it asks for more than the sandbox, and a sentence by the
  model is not what runs. The first line is.
- **Make a worktree's repository a work folder.** Two questions, and a grant
  to write a checkout the task must not change.
- **A host tool for every Git verb.** Rejected: each one is a way to rewrite
  history with hooks off. A fast-forward moves a branch only to where it
  would go by itself.
- **Keep folders in the project's file.** Rejected: a repository must not be
  able to widen what its reader's commands see.
- **Keep `violation` for an uncontained command as a warning.** A warning
  that is false whenever another program works beside the session is read by
  nobody, and the agent acts on it.

## Evidence and tests

The counts above are the baseline. Accepted when the longest session,
replayed as a scripted task with the modes, work folders and this RFC built,
asks at most 8 times in `flow` and at most 5 times when replayed again in
the same tree; when no key sequence refuses a long command that the operator
meant to allow (`↑`, Enter and `y`, Enter both page); and when no call takes
more than three rows of head. Each issue lists its tests.

## Rollout

1. **v0.6.0-dev.91**: the tone of a wrapped head
   ([#1308](https://github.com/writfold-dev/writfold/issues/1308)); a bug,
   needs nothing here.
2. **v0.6.0-dev.91.3**, in this order: the box
   ([#1309](https://github.com/writfold-dev/writfold/issues/1309)); a
   command that was not contained
   ([#1311](https://github.com/writfold-dev/writfold/issues/1311)), laws
   first; the head
   ([#1310](https://github.com/writfold-dev/writfold/issues/1310)) with the
   control characters
   ([#1315](https://github.com/writfold-dev/writfold/issues/1315)); the
   shell is said
   ([#1312](https://github.com/writfold-dev/writfold/issues/1312)); Git by
   the host, second part
   ([#1313](https://github.com/writfold-dev/writfold/issues/1313)); folders
   that are kept
   ([#1314](https://github.com/writfold-dev/writfold/issues/1314)); the
   browser check is measured
   ([#1317](https://github.com/writfold-dev/writfold/issues/1317)).
3. **v0.6.0-dev.92**: `read` and `search` reach a shown folder
   ([#1316](https://github.com/writfold-dev/writfold/issues/1316)).

## Unresolved questions

For the owner; a default is taken for each.

1. `forward` is held in `flow` and asked once per branch in `auto`. The
   stricter choice asks once per branch in `flow` too.
2. A kept folder is tied to the tree it was answered in. The wider choice, a
   folder kept for every session, is not offered.
3. `run` keeps `sh`, and the description says so. Running a line with Bash
   where it is installed is left to a measurement in
   [#1312](https://github.com/writfold-dev/writfold/issues/1312).
4. Looking for an installed tool stays a folder question; the first start
   ([#1062](https://github.com/writfold-dev/writfold/issues/1062)) is where
   the programs and their folders are named once.

## Decision log

- 2026-12-24: drafted from a reading of three days of field use, after the
  approval modes RFC was accepted and counted to the end of the session it
  stopped in. A draft until the same day, then
  accepted with the defaults of "Unresolved questions".
