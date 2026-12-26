---
rfc: "2026-12-22-sessions-in-daily-use"
title: "Sessions in daily use: the list, /resume, /new, /tree, and a cut that keeps a summary"
status: accepted
implementation: partial
authors: [Fable]
created: 2026-12-22
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/457"
milestone: "v0.6.0-dev.101"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Sessions in daily use

The [session authority RFC](2026-12-16-session-authority.md) set the rules for
history: resume inherits no permission, a fork never rewinds the checkout, a
cut drops no obligation. It was written before the journal existed and asks
for much (search across projects, runnable forks with a workspace snapshot).
This RFC is its first slice: what one person needs each day, built on the
journal that is there. It changes none of that RFC's laws.

Commands and the list they use: [daily commands](2026-12-22-daily-commands.md).
Frames: [`docs/design/commands.md`](../design/commands.md).

## Summary

- **The list is the journal directory.** `/resume` lists the sessions of this
  work tree from their journals. There is no index.
- **`/resume` and `writfold --resume`** open an earlier session; **`/new`**
  ends this one and starts another without leaving. A journal has one writer:
  a lock, held for the session's life.
- **`/tree`** shows the session's prompts as the tree a rewind makes of them,
  and continues from before any prompt, on a branch that was left too. The
  work tree is never rewound. A move is a cut for witnesses.
- **`/compact`** cuts on request. A cut keeps the newest items that fit a
  share of the window, not eight, and leaves a summary the model wrote,
  marked as derived. A summary is never evidence.

Not here: what the model remembers of a resumed session (in progress under
[#470](https://github.com/writfold-dev/writfold/issues/470)), search across
projects, and a fork into a new session with a tree of its own. Those stay
with [#457](https://github.com/writfold-dev/writfold/issues/457).

## Motivation

As built on 22 December 2026:

- A session is resumed only by starting with `--session ID`. The id is on the
  status box of the session that had it and nowhere else.
- `Esc Esc` lists the prompts of the current path, and Enter drops the later
  ones. The journal is append-only, so the dropped prompts are still on file;
  nothing shows them or returns to them. After a rewind the model is not told
  that files it remembers have changed.
- The cut keeps the newest 8 items and the operator's prompts, with no
  summary, and starts only by itself at 120,000 tokens. Eight items is two or
  three calls. After a cut in the middle of a task the model has its
  instructions and little idea of what it was doing.
- Two terminals started on one session id would both append to one journal.

## Proof obligations

Before any wiring, in `crates/writfold-core`, extracted and proved in Lean.

**Kernels.**

| Function | Says |
|---|---|
| `native::session::opening(parsed, tail, held) -> Open / Torn / Held / Damaged(line)` | whether a journal may be opened: from how it parsed (whole, a torn last line, a damaged line) and whether another process holds it |
| `native::session::tree(lines) -> (parents, path)` | each prompt's parent and the path in use, from the journal's prompts and moves in the order written |
| `packet::cut(sizes, room) -> usize` (built, proved before this RFC) | how many of the newest items a cut keeps, from each item's size, newest first, and the room for them: `select_within_budget`, `cut_maximal` |

`native::compact::plan` and `due` are unchanged.

**Theorems.**

| Theorem | Statement |
|---|---|
| `damaged_never_opens` | a journal with a damaged line that is not its last is refused |
| `held_never_opens` | a journal another process holds is refused |
| `torn_opens_and_says_so` | a torn last line opens without that line, and the answer says so |
| `parent_earlier` | a prompt's parent was written before it; the first prompt has none |
| `one_parent`, `path_unique` | every prompt has one parent, so there is one path from the first prompt to it |
| `move_appends` | a move adds a line and changes no earlier one; the parents of prompts already written stay as they were |
| `active_is_last_move` | the path in use is the path to the prompt the last move named, then the prompts written since |
| `move_is_cut` (`Calculus.Session`) | after a move, nothing released before it is a witness for the agent |
| `keep_fits`, `keep_maximal`, `keep_le_len` | the kept sizes sum to at most the room; one more item would not fit; never more items than there are |
| no theorem for the summary | a witness is computed from ledger lines alone, so a summary row is not an input and a theorem about it would say nothing; tested instead |

Reused as proved, with a test that the new paths keep them:
`ResumeHoldsNothing` and `NeverReasked` (`spec/HarnessAsk.tla`), and the
theorems of the cut (`cut_pairs`, `plan_open`, `plan_tiny`, `plan_cut_fits`:
a result is never parted from its call, and a cut is refused while a call is
open or when the rows owed do not fit), which hold for every `keep`. That a
read before a cut is no witness after it is how Core already counts ledger
lines (`saw_since = "cut"`, and the lines "since the last cut" in
`Calculus.Load` and `Calculus.Checkpoint`); `move_is_cut` puts a move under
that same rule.

**Mutants.** Open a damaged journal; open a held one; treat a torn tail as
whole. Take the latest prompt as every parent; rewrite a parent on a move;
keep a witness across a move. Keep one item too many; keep by count; let a
summary row count as a read.

**Protocol.** `spec/HarnessJournal.tla` gains a second opener with the lock
(at most one process appends, with a crash while holding; mutant: no lock) and
the move, with a crash between the journal line and the ledger's cut line.

**Tested and unproved.** Reading the journal directory, the lock itself
(`flock`), rebuilding a conversation from a path, the summary request, every
row and block (golden frames).

**Referent.** A session row is a journal file; its date is that file's last
write. A tree row is a prompt line of this journal. `dropped N items` counts
conversation items of the cut the adapter made.

**Site.** `/resume` and `/new` ask `session-end` and `session-start`, as
leaving and starting do. `/compact` asks `pre-compact` and `post-compact`, and
its summary request asks `model-request`. A move writes the ledger's cut line
before the next request; if that write fails the move is refused.

## Behaviour

### The list

The rows are this work tree's files in `<git-dir>/writfold/journal/` (the
KB's Git directory; a journal's first line names its work tree), read when the list
opens: the session id, when the journal was last written, the prompts sent,
the first prompt, and how it ended (`settled`, `unsettled`, `interrupted`,
`N uncertain calls`).

- The date is a date and time. It is never "2 h ago": nothing on screen reads
  a clock.
- A first prompt that `recall::secret_like` flags shows as `(hidden: looks
  like a secret)`.
- Off rows: `open in another terminal`, `the journal is damaged at line N`.
- The newest 50 are listed and the rest counted. Typing filters by id and
  first prompt.
- Sessions of other work trees, the repository's own included, are not listed
  in this slice, and `/resume ID` on one names the tree it is of.
- Empty: `no earlier session in this work tree`.

Journals are not deleted by the harness. Retention is a later question; until
then the list is bounded and the files are small.

### Resume

`/resume` on a row, `/resume ID`, `writfold --resume` (the most recently
written session that can be opened) and `writfold --resume ID` all do what
`--session ID` does today: the journal is replayed through the engine, which
runs nothing, and the transcript is shown again.

- **One writer.** A session holds an advisory lock on its journal for its
  whole life. A second opener is refused with the line the list shows. A
  killed process leaves no lock.
- **From inside a session**, `/resume` first ends the current one as leaving
  does (the `session-end` site, the checkpoint draft). It is refused while a
  turn runs.
- **What it carries**: the conversation, the mode, the model chosen. **What
  it does not**: any session approval, any open request, any credit for a
  call left uncertain. These are the laws already proved.
- **What moved.** The start block says what changed while the session was
  closed: `HEAD` and the branch then and now, and whether the policy pin
  moved. The session runs under the policy as it is now. The model gets one
  host line saying the work tree may have changed and that earlier results
  are to be read again. An edit is safe regardless: it needs a recorded read
  of the file's present bytes.

### /new

`/new` (and `/clear`) ends this session as leaving does and starts a new one
on the same KB and run, in the same process: a new id, an empty conversation,
the `session-start` site asked again, no approval in force. Confirm mode is
kept, because a mode may add questions and starting over must not remove
them. The scrollback stays; it is the terminal's. The old session is in
`/resume`.

It is not called `/clear` because nothing is cleared: the old session, its
journal and its ledger are whole.

### /tree

The journal holds every prompt in the order written, and a rewind is a line
in it. So the prompts are a tree: a prompt's parent is the prompt before it on
the path that was in use when it was written.

```text
  prompts of this session · enter continues from before one · the work tree is not rewound
  1 Restore the 5 ms default in src/config.rs
  2 ├ Does an explicit override still win?            left 21 Dec 14:02 · 2 prompts
  3 │ └ Add a test for the override
❯ 4 └ Why did the loader change it?
  5   └ Show me the commit that changed it            here
```

- `/tree` and `Esc Esc` open the same list. With no branch it is the list
  `Esc Esc` shows today.
- **Enter continues from before a prompt**: the conversation becomes the path
  to that prompt's parent, rebuilt from the journal, and the prompt's text
  goes into the editor. This works for a prompt on a branch that was left,
  which today's rewind cannot reach.
- **The work tree is not rewound.** The header says so. The model's next
  request carries one host line naming the files changed by calls after the
  point it now stands at, taken from the journal's outcomes, and saying to
  read them again.
- **A move is a cut for witnesses.** It writes the ledger's cut line, and the
  required rows (the start packet, each skill, the instructions) are put
  back, as after a context cut. A read made on a branch that was left is no
  credit on another.
- **Approvals stay.** It is the same session and the same operator;
  `/approvals` lists them and can revoke them. Open requests are closed as on
  resume.
- Refused while a turn runs. A journal that cannot be read whole offers only
  the path in use.
- The gutters `├ │ └` are faint chrome and join the glyph table and the ASCII
  map of the [final-design RFC](2026-12-18-harness-final-design.md) with the
  issue that builds them. No tone is added. Narrow: four levels are drawn,
  then `…`; the right cell goes first; the prompt is cut.

A fork into a *new* session, with a tree of its own and nothing inherited, is
the `fork` kernel of the session authority RFC. It is not in this slice.

### A cut that keeps more

- **`/compact`** asks for a cut now, between turns, through the same two
  sites. It is an operator event in the journal. A refusal is printed with
  its reason and nothing is cut. `/compact WORDS` adds the operator's words
  to the summary request.
- **Keep by size.** The cut keeps the newest whole items that fit 20,000
  tokens, or a quarter of the model's window when that is smaller, and then
  `plan` decides as today. (Changed while building it: a quarter of a
  1,050,000 token window is more than a session usually holds, so `/compact`
  would have had nothing to drop.) The count is the proved `packet::cut` over
  the sizes, newest first; no second kernel is needed. The operator's prompts
  of the dropped part stay verbatim.
- **A summary.** Before the cut the host makes one request to the same model,
  with no tools and a fixed instruction, for a summary of the part to be
  dropped, asked for in at most 700 words and held to 10,000 characters by the
  host. (A ChatGPT plan's route takes no `max_output_tokens`.) It is one request of the budget
  and goes through the `model-request` site. It is placed after the cut
  marker as `[summary written by the model before the cut: derived, not
  evidence]`.
- **A summary is never evidence.** It is no ledger line and meets no
  requirement, and nothing read before the cut is credit after it, whatever
  the summary says. The guide's sentence "no summary is written, and a
  summary would not be evidence" becomes "a summary is written, and it is
  not evidence".
- **A failed summary does not stop a cut.** If the request fails or is
  interrupted, the cut is made with the marker alone and the block says `no
  summary: REASON`. A context that is due for a cut must not wait on a
  request that cannot be made.
- **When a cut starts.** `[compact] at` in the operator's harness file, a share
  of the window (`"70%"`) or a token count, with `WRITFOLD_COMPACT_AT` over
  it. By default 70% of the window and at most 250,000 tokens, which is below
  the 272,000 where OpenAI's long-context price starts; 120,000 tokens for a
  model whose window is not known.
- **On screen.** A host block: what was dropped and kept, in items and
  tokens; the summary's size; the rows put back; a receipt. Once the
  threshold is passed the second status line says `a cut is due at the end
  of this turn`.

### What an existing setup can notice

`--resume` and four commands. A second start on a live session id is refused.
A cut keeps more and adds a summary row; `WRITFOLD_COMPACT_AT` still wins. A
rewind now writes a cut line to the session ledger, so a rule with
`saw_since = "cut"` asks for its reads again after one.

## Design

**The lock** is an advisory lock on the journal file, taken at open and
released by the kernel when the process ends. It is not a lock file, so a
crash leaves nothing to clean.

**A move** is one journal line naming the prompt continued from. Replay
applies it as the engine applies a rewind today, then the adapter's
conversation is rebuilt along the path. Order: the journal line, synced; the
ledger's cut line; the rebuilt conversation; the required rows. A crash after
the first leaves a journal whose replay performs the same move.

**The summary** is requested before `pre-compact` is asked, so a refusal by
the site wastes one request and cuts nothing. The request and its answer are
journaled like any other.

## Compatibility and reversibility

Journals gain three line kinds (a move, a request for a cut, a summary). No
earlier development journal is owed anything. Removing the summary leaves
today's cut; removing the lock leaves today's start.

## Alternatives

- **An index of sessions** (SQLite, as opencode keeps). Rejected: the
  directory is the index, and a second store could disagree with it.
- **Sessions across projects in one list.** Deferred: a session is bound to
  its work tree, sandbox and policy pin at start, so picking one elsewhere
  could only print the command to run there.
- **Rewind the files too** (Claude Code's code restore, opencode's `/undo`).
  Rejected by the session authority RFC: effects outside the tree cannot be
  undone, and pretending is worse than saying so.
- **Drop approvals on a move.** Rejected: the operator gave them to the
  session, and `/approvals revoke` is there.
- **No summary** (today). Rejected for daily use: the cut that keeps the
  proofs simple leaves the model without the thread of its task.
- **A summary as a required row or a KB record.** Rejected: it is the model's
  own words about its own work. A checkpoint is how work is recorded, and
  `kb checkpoint --from-draft` decides that.
- **Cut inside a turn when the window fills.** A long turn can fill the
  window between two of its own requests, and then the provider refuses it.
  The kernel would allow a cut at a request boundary with no call open; the
  session authority RFC says a turn boundary. Left as the question below.

## Evidence and tests

`tests/live_pty.py` over a loopback provider: two sessions and `/resume`;
`/new`; two processes on one id; a rewind, then `/tree` to the branch that was
left; `/compact` with a served summary and with a failing one. Request-byte
tests for the rebuilt path and for the cut. Golden frames of the three lists
and the block. The proofs gate with the three kernels; TLC on the amended
journal model.

## Rollout

1. v0.6.0-dev.84: the list, `/resume`, `--resume`, `/new` and the lock
   ([#849](https://github.com/writfold-dev/writfold/issues/849)), beside the
   model's memory of a resumed session
   ([#470](https://github.com/writfold-dev/writfold/issues/470)).
2. v0.6.0-dev.85: `/compact`, the keep by size and the summary
   ([#854](https://github.com/writfold-dev/writfold/issues/854)).
3. v0.6.0-dev.85: `/tree`
   ([#855](https://github.com/writfold-dev/writfold/issues/855)), which needs
   a conversation rebuilt from the journal (step 1).
4. Unscheduled, with
   [#457](https://github.com/writfold-dev/writfold/issues/457): sessions of
   other worktrees, search, retention, a fork into a new session.

## Unresolved questions

None blocks steps 1 to 3. For the owner, each with the default taken:

1. **A cut inside a long turn.** Default: not yet; cuts stay between turns,
   and a turn that fills the window fails with the provider's words. If that
   happens in use, the next step is a cut at a request boundary with no call
   open, which amends the session authority RFC.
2. **A rewind keeps session approvals.** Default: yes.
3. **20,000 tokens are kept.** Default: yes; it is a number in the
   operator's file if use shows another is better.
4. **Journals are kept for ever.** Default: for now. A prune command with an
   age comes with retention.

## Amendment: a cut inside a turn, over groups of calls (26 December 2026)

For [#1588](https://github.com/writfold-dev/writfold/issues/1588) and
[#1597](https://github.com/writfold-dev/writfold/issues/1597). Laws first:
drafts of the planned kernel and model are beside this file
([Cut.lean](2026-12-22-sessions-in-daily-use/Cut.lean),
[HarnessCutInTurn.tla](2026-12-22-sessions-in-daily-use/HarnessCutInTurn.tla))
and were checked; nothing is built.

**The need.** A cut comes only at a turn's end. One turn of 50 requests took
a context from 147,000 to 273,000 tokens through a limit of 250,000 that
exists to stay under 272,000. And the proved `cut_pairs` speaks only of a
conversation in which each result directly follows its call, while a
response with several calls has all its results after all of them. From
v0.6.0-dev.91.6 ([#1596](https://github.com/writfold-dev/writfold/issues/1596))
the host goes back to a whole place by a loop of its own (`whole` in
`apps/writfold-agent/src/provider/history.rs`), which no law covers. Step 1
proves what that loop does and moves it into the kernel.

### What changes

- **Where a cut may be.** At the latest place, at or before the one
  wanted, where no call lacks its result. That is one rule for a response
  of one call and of several, and the host's loop goes. The plan reads
  from the items both that no call is open and that no result stands
  without its call, and refuses otherwise: it trusts the host for neither.
- **When.** At a turn's end, as today; and inside a turn before each of its
  requests (after a response's calls all have their results, and after a
  stop that was refused), by two marks. From the **first mark** (the limit
  of today) a cut is tried when eight of the session's requests were sent
  since a try that this gap allowed. From the **second mark** no gap holds
  a try back: a cut is tried before every request, and only its summary
  keeps the gap. A cut is tried once for a request, which waits and is
  sent after, cut or not.
- **What the plan is shown.** The results of the last response, what the
  operator typed and what was attached enter the conversation when a
  request is built. A cut inside a turn is planned after that release and
  not before it: before it the conversation ends in calls without their
  results, and the plan would answer `Open` every time. After it the
  conversation ends in items that no request has carried yet, so the cut
  is asked to keep at least as many items as were appended since the last
  request left, and the room's count where that is more. Nothing the model
  was never sent goes into a summary (`cut_keeps_unsent`, `UnsentKept`).
- **A try begins with the weighing**, as a cut does today: what a cut
  would drop and keep, with no site asked and nothing changed. A try that
  only the second mark made (the gap has not passed) goes on to
  `pre-compact` only when the weighing says that the cut would take the
  stated size under that mark, with the rows that the last try was owed
  counted in when that try ended because they did not fit. Otherwise
  nothing is asked of `pre-compact`, the ledger is not cut, the request is
  sent, and the row says so once. Without this, a turn at the second mark
  whose cut makes no room would cut the ledger before every request: no
  credit would outlive a request, and a `saw:` requirement with the
  default scope met in one request would be unmet in the next
  (`CreditSpared`). A try that the gap allowed goes to `pre-compact` as a
  cut at a turn's end does today.
- **The size is stated, and part of it is an estimate.** The provider
  reports a context's size with a response, so its number lacks what was
  appended since: the results of that response's calls (up to eight, each
  up to 256 KiB) and what the operator typed. The size a request is judged
  by is the provider's last number and an estimate of what was appended
  since, characters by four as the room is counted. The row and `/status`
  name it so (`about 251,000 tokens: 212,400 reported, the rest
  estimated`). The promise is about that stated size and about nothing
  finer.
- **The second mark** is the lowest of these that lies above the first:
  the size from which the provider charges more (272,000 tokens), and nine
  tenths of the model's window. With none above (an operator's
  `[compact] at` beyond both), it is the first mark, and every try is the
  second's. For a model whose window is not known there is no second mark:
  the first is a fixed count there, itself a guess, and a second guess
  above it would promise nothing. The first mark with its gap then stands
  alone, and the row of a cut that was not made says so.
- **The cut is the same cut.** The same two sites, the same summary, the
  same rows put back, the same room kept (the newest whole items within
  20,000 tokens, and never fewer than the items no request has carried
  yet, so the last response's calls with all their results), the
  operator's prompts word for word.
- **Credit is the same too.** A cut is a cut wherever it comes: `pre-compact`
  writes the ledger's cut line, so nothing read before it meets a `saw:`
  requirement with the default scope after it, and, for as long as an edit
  needs a read ([#1584](https://github.com/writfold-dev/writfold/issues/1584)
  ends that), no read before it is an edit's licence. What a rule, a gate
  or a stop keeps over a cut at a turn's end, it keeps over this one,
  because nothing differs.
- **The summary is a request of the turn.** It spends the turn's allowance
  (and so a goal's, [#1599](https://github.com/writfold-dev/writfold/pull/1599))
  and is never its last request: with one left the cut is made without a
  summary, and with none left the turn makes no request, so it is not cut.
  Two summaries inside turns are eight requests apart at either mark, so
  a turn that stays at the second mark is cut before each request and
  summarised every eighth. At a turn's end no turn is open and the summary
  is charged to none, as today. Under an open goal that would be a request of the goal that
  nothing counts, so there it draws on the goal's allowance by the same
  rule: it is asked only while the goal keeps a request after it, else
  the cut is made without one
  ([#1602](https://github.com/writfold-dev/writfold/issues/1602) builds the
  allowance).
- **A summary belongs to its cut.** The request for a summary carries the
  cut's identity, as a consult carries its own, and its answer is taken
  only by that cut. The answer of a cut that was given up arrives later
  and changes nothing: not the next cut's summary, not its charge.
- **Only the main agent**, as today. A child's turn is its whole life and
  its report is its summary.

### The questions of the issue

| Question | Answer |
|---|---|
| The turn | `native::turn` is not changed and gains no phase. The moment exists already: `Calculus.Batch` proves `request_needs_all_answered`, and a request that waits for the harness is not new (a picked file's read holds one today). The engine holds the request while a cut is in progress, and the model checks that (`RequestWaits`, `NeverCutOpen`) |
| The sites | `pre-compact` and `post-compact` mean what they mean. Refused or late in a turn: nothing is cut, the turn goes on, and one row says `not cut: REASON; the next try is in 8 requests or at the turn's end` (at the second mark: `before the next request`, and the row is not repeated while the reason is the same) |
| Credit, and an `edit` after the cut | As after any cut. Under the edit's law as it stands the first edit of a file is refused and names the read, as after a cut at a turn's end. Under the restated law of [#1584](https://github.com/writfold-dev/writfold/issues/1584) an edit needs no read first and a cut changes no view of a file: the cut takes nothing an edit needs, and a file another writer changed is still refused |
| The stop | Unchanged. A scoped stop rule reads the ledger since the session began ([stop scope](2026-12-19-stop-scope.md): "a context cut does not end" it), and a cut asks no stop. A stop that is refused sends the turn on with the refusal's words: that is a request like any other, and a cut may come before it |
| The summary | One of the turn's requests, charged, through `model-request`, never the last |
| Children | Not cut |
| How often | Under the second mark a try at most every eight of the session's requests (`cut_spaced`, `Spaced`); the count is the session's and not the turn's, it starts at eight (and again after a resume), and it starts over at a try the gap allowed, not at one that only the second mark made. At the second mark before every request, with a summary at most every eighth (`hard_always_tries`, `summaries_spaced`). After a cut that was made the context is small, so both matter after one that was not |
| An open goal | The goal is the session's state and not in the context; its note is one of the rows that `post-compact` names and the cut puts back, so the model has the goal after every cut. A cut opens, changes and ends no goal, asks no stop, and its summary is charged to the one allowance, which a message typed into the turn does not start again. A cut between the `until` run that passed and the stop that follows changes neither: the goal's check reads the session's record of the last call and not the context, a summary is no call, and the stop still reaches the goal |
| What the operator types into the turn | It waits, as today. Before a cut is planned it is released into the conversation with the results, as a prompt, and the cut keeps it twice over: as an item no request has carried, and as a prompt (`UnsentKept`, `TypedKept`). It goes with the request after the cut |
| An interrupt | Ends the turn (`interrupt_ends`), closes its open calls, and gives up a cut in progress: the conversation is as it was. If `pre-compact` had passed, the ledger is cut and the context is not, which is the safe side (probe `GivenUp`). The turn's end then tries the cut as today (probe `TriedAtEnd`), and a summary that was asked for and arrives late belongs to no cut (`SummaryIsOwn`) |
| Resume | Nothing new is journaled. The cut is the one line it is today; a crash before it leaves the conversation whole, after it cut, and a turn does not survive a crash either way |

### What the model is told

The marker the cut leaves says where it came:

```text
[context cut inside a turn] 212 earlier items were dropped. The operator's
prompts follow unchanged. The turn goes on: continue from what follows.
Anything else you need from before the cut, read again.
```

then the summary, the rows put back, and the kept items. The transcript has
the block it has today, with `inside a turn`.

### Proof obligations

**Kernel**, `crates/writfold-core/src/native/compact.rs`, proved in
`proofs/Calculus/Compact.lean`:

```text
cut_at(items, keep) -> usize          the latest whole place at or before the wanted one
plan(items, keep, owed, budget) -> Cut(n) | Open | Tiny | Parted
                                      no `open` flag: the items say it, and say whether they are grouped
before(reported, added, limit, hard, since, gap, left) -> Go | Cut { summary: bool }
```

`before` in words: with no request left, go; at or over `hard` (and
`hard` not zero), cut, with a summary when `gap ≤ since` and two requests
are left; at or over `limit` with `gap ≤ since`, cut, with a summary when
two are left; else go. The size is `reported + added` throughout.

| Statement | Change |
|---|---|
| `cut_at` | Restated. It brought along the one item before a result; it now goes back to the latest whole place |
| `cut_pairs` | Restated under a weaker premise. `Paired` (each result directly after its call) becomes `Grouped` (no result without a call that still lacks one) |
| `cut_whole`, `cut_latest` | New: the cut is at a whole place, and at the latest one that keeps the newest `keep`. This pair is the law that the host's loop of v0.6.0-dev.91.6 would have to satisfy; the draft writes that loop out beside the kernel's cut as it was (`hostKeep`, `oldCutAt`) and ground cases say that the two agree where a response makes two calls and three |
| `cut_parts_none` | New: what is kept of grouped items is grouped |
| `plan`, `plan_open`, `plan_tiny`, `plan_cut_fits` | Restated: whether a call is open is read from the items and no longer told by the host |
| `plan_parted`, `plan_parts_none` | New, and the statement that matters: `plan` refuses items that are not grouped, so `plan … = Cut(n)` gives a kept part in which no result comes without its call, **with no premise**. Whatever a host hands over, a planned cut is whole |
| `cut_bounded`, `cut_keeps`, `due_iff`, `never_due_unlimited` | Stand |
| `cut_keeps_unsent` | New: asked to keep at least the items appended since the last request left, the cut is before all of them |
| `cut_needs_due`, `appended_counts`, `cut_spaced`, `hard_always_tries`, `summaries_spaced`, `over_limit_only_spaced`, `spent_never_cuts`, `summary_leaves_one`, `last_request_cuts_bare`, `never_cut_unlimited` | New, of `before`: a cut is tried only at a mark; what was appended since the provider's report counts; under the second mark tries are `gap` apart; at it no request leaves untried while the turn has one; two summaries are `gap` apart at either mark; a context at the first mark goes uncut only for the gap (and is then under the second) or for an empty allowance; the summary never takes the last request; with neither mark nothing is cut |

`Calculus.Turn` and `Calculus.Batch` stand as they are. The restated
kernel rides the proof run of v0.6.0-dev.91.8: the host's loop is removed
in the same change and its three-call test stays at the adapter, now over
the kernel; `before` is proved there in this signature and called by
nothing until the wiring of the cut inside a turn follows.

Mutants of the draft, twenty-one, each killed at a named law and a ground
case: the kernel as it was; a latest place that is not whole, or that gives
up; one item fewer kept; a depth that forgets results; an orphan result
taken for grouped; a plan that takes items that are not grouped, cuts with
a call open, ignores what is owed, or counts it one late; no gap, a gap one
late, no test of due; the provider's number alone at the first mark, and at
the second; no second mark; a zero taken for a mark; a summary at the
second mark every time; a summary that takes the last request, at either
mark; a cut for a turn with no request left.

**Model** (planned), `spec/HarnessCutInTurn.tla`: a turn of requests and calls, a
stop that is refused, a size of which the provider reported only a part,
a cut tried inside the turn and at its end, its four steps, a refusal at
each, typed messages, an interrupt at any step with a summary that
arrives after it, and a crash at any step.

| Invariant | Says |
|---|---|
| `NeverCutOpen` | The conversation is cut only with no call open and no request in flight |
| `RequestWaits` | While a cut is in progress the turn's request is not sent |
| `CreditInContext` | Credit never outlives the context: the ledger is cut before the conversation, whatever is given up or lost between |
| `TypedKept` | What the operator typed is in the conversation or waits |
| `Spaced` | Under the second mark two tries inside turns are at least `gap` requests apart |
| `SummariesSpaced` | Two summaries inside turns are at least `gap` requests apart, at either mark |
| `CutIsFollowed` | A cut in progress leaves the request it was made for |
| `TriedWhenDue` | No request leaves when a cut was due by the whole size and allowed, and was not tried |
| `HardTried` | No request leaves at the second mark without a cut tried for it |
| `SummaryIsOwn` | A cut takes no summary but its own |
| `CreditSpared` | Of the tries that only the second mark made, at most one cuts the ledger and makes no cut, until a cut is made or the gap has passed |
| `UnsentKept` | A cut drops nothing that no request has carried yet |
| `CutEnds`, `AskEnds` (liveness) | A cut in progress ends, and a turn that waits to send its request moves on, also at the second mark with every cut refused |

Mutants, each violating the invariant it names: `CutWhileOpen`,
`SendDuringCut`, `ConvFirst`, `KeepCredit`, `DropTyped`, `NoGap`,
`SummaryLast`, `SkipCut`, `ReportedOnly`, `NoHard`, `HardSummary`,
`NoIdentity`, `HardBlind`, `DropUnsent`. Probes: `MidTurnCut`, `OverAfterTry` (a request over the
first mark after a try that made no cut: reachable, and the reason the
promise speaks of a try and not of a size), `GivenUp`, `TriedAtEnd`.

**Tested and unproved:** the engine's hold and its row; the estimate of
what was appended; the release before the plan and the count of items not
yet sent, with a result larger than the room followed by a typed message
(the planted miswire keeps the room's count alone and drops the result);
the weighing before a try that only the second mark made; the marker's words and the transcript's block as golden
frames; the identity of a summary (a late answer of a given-up cut, in a
scripted session, changes neither the next cut nor a charge); the goal's
note among the rows put back, and a goal reached by a stop that follows a
cut made after the passing `until` run; a wiring test with a planted
miswire for `before`, for the restated `plan`, and for the closing of
open calls: `History::weigh` closes none (an interrupt closes its turn's
calls when it ends the turn), so that `plan` is shown the items as they
are, and a planted close in `weigh` fails a test in which a call is open.

### Evidence

Run on the drafts, 26 December 2026, in the project's proof and tools
images, with `sh docs/rfcs/2026-12-22-sessions-in-daily-use/check.sh`:
Lean 4.35, core only, `Cut.lean`: 28 theorems, 46 ground cases, 21 of 21
mutants killed. TLC 2.19: the design, no error over 918,241 distinct
states; the two liveness properties on a smaller instance, no error over
159,744; fourteen mutants each violate the invariant they name; four
probes reach their states. Nothing of the product was built or run.

### Steps

| # | Step | Issue | Size |
|---|---|---|---|
| 1 | What the host of v0.6.0-dev.91.6 does by its loop, proved and moved into the kernel: the restated `cut_at` and `plan` with their laws and mutants, the loop removed, its test kept; `before` proved in its full signature and called by nothing | [#1597](https://github.com/writfold-dev/writfold/issues/1597) | small; in the proof run of v0.6.0-dev.91.8 |
| 2 | The model; the engine's hold before a request, the release before the plan, the stated size, the two marks, the weighing, the row, the marker, the allowance, the summary's identity | [#1588](https://github.com/writfold-dev/writfold/issues/1588) | medium |

### Left open

- Under the second mark, after a cut that was tried and not made, requests
  leave over the first mark for up to eight requests. That is the gap, and
  the row says it.
- The stated size is an estimate in part. A request can exceed a mark by
  what the estimate is short; the provider's next number corrects it.
- A cut that makes no room is not made. That is so when prompts and rows
  alone are over the mark, as at a turn's end today, and when one
  response's results alone are (the cut keeps what no request has carried).
  Under the second mark it is tried again every eight requests, each try
  through `pre-compact`, as at a turn's end today. At the second mark it
  is weighed before every request and nothing more: requests then leave
  over that mark, with their credit, until the weighing finds room or the
  gap has passed. Nothing here makes room where there is none; the row
  says which case it is.
- A model whose window is not known has no second mark.
- A child's context is not cut.
- The gap and the second mark are constants. If field experience shows one
  wrong it becomes a word of `[compact]`.

## Decision log

- 2026-12-22: drafted as the first slice of the session authority RFC, after
  the owner asked for `/tree` and a way back into a session. Accepted under
  the owner's accept-by-default rule and blanket approval; the owner reviews,
  amends or rejects afterwards.
- 2026-12-22, building #849: the journals of every work tree that uses one KB
  are in the KB's Git directory, not in each tree's own, so a journal now
  starts with a host line that says whose it is: the work tree, the run,
  `HEAD`, the branch and the digest of the policy. The same line is what "what
  moved" compares. A journal without it (written before this) is not listed;
  `--session ID` still opens it.
- 2026-12-22, building #849: the kernel is `opening`, because `open` is a word
  of Lean's. A line counts when its newline is written, and a cut last line is
  removed from the file before anything is appended: it was left in place
  before, so the next line ran on from it and the resume after that one was
  refused as damaged. The mutant `KeepTorn` of `spec/HarnessJournal.tla` is
  that fault.
- 2026-12-26: amended for a cut inside a turn and a cut over groups of
  calls (#1588, #1597): one restatement of the cut's kernel serves both;
  the turn's kernel is not changed; credit ends at this cut as at any.
  Accepted under the maintainers' standing approval; the draft laws and
  model were checked as the amendment says.
- 2026-12-26, on review: under an open goal the summary of a cut at a
  turn's end draws on the goal's allowance, so no request of a goal goes
  uncharged.
- 2026-12-26, on a second review, accepted with these changes: `plan`
  refuses items that are not grouped, so a planned cut is whole with no
  premise; the size a request is judged by is the provider's last number
  and an estimate of what was appended since, and the promise is worded
  on that; a second mark, from which no gap holds a try back and only the
  summary is spaced, is in `before`'s signature now; a summary carries its
  cut's identity; a refused stop, the goal's note among the rows put back
  and the count of requests as the session's are said. Step 1 is no longer
  described as a restatement that changes nothing: it proves and moves
  into the kernel the loop that the host of v0.6.0-dev.91.6 runs. And for
  step 2: a cut inside a turn is planned after the release and keeps
  every item that no request has carried; a try that only the second mark
  made is weighed first and asks `pre-compact` only when the cut would
  take the size under that mark, so the ledger is not cut before every
  request for a cut that cannot be made.
