---
rfc: "2026-12-24-clean-slate"
title: "Clean slate: what would be built the same way again, what would not, and the path from here"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-24
updated: 2026-12-24
issue: https://github.com/writfold-dev/writfold/issues/1360
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Clean slate: what would be built the same way again, what would not, and the path from here

## Summary

Writfold grew in an order: a knowledge base, then runs, plans and gates,
then a harness. The owner asked what would be done differently from
nothing. This RFC answers by comparison: a design written down before the
present design documents were read, then set against what is there, with a
count or a measurement for each point and one of four verdicts: keep,
change now, change when next touched, not worth it.

Most of it would be built the same way again. Three things would not:

1. **A reader would never write.** The index would be a cache any reader
   can correct for itself, and work trees would share it.
   ([readers do not write](2026-12-24-readers-do-not-write.md),
   [#1357](https://github.com/writfold-dev/writfold/issues/1357),
   [mentions that name nothing](2026-12-24-mentions-that-name-nothing.md).)
2. **The code and the commands would be split by job, not by date.** The
   crate called `kb` is 105,000 lines, of which about 30,000 are a
   knowledge base; the rest is the governing of execution (runs, plans,
   gates, guards, deliveries, hooks). What happened in a session is written
   to four places.
3. **One authority would decide every call**, with everything that widens
   it as a grant (issuer, scope, lifetime). That design is under way in
   its own RFC and is only named here.

No rewrite is proposed. Each step leaves a working product.

## Method

The clean-slate design was written on 24 December 2026 after reading the
task, the release notes of v0.6.0-dev.90.1 to 91.1, sections 4 to 6 of the
v1 design and one RFC, and before `design.md`, the harness RFCs, the
assurance guide or any code. The comparison was made after the code and
the history had been measured. Where the present design could not be read
far enough to judge, the verdict says so.

## The essential job, and the fewest concepts

An agent's work is held to a record that can be checked. Three promises
carry it:

1. Every answer names the state it was read from, and is right for that
   state or says it does not know.
2. Every decision about a call is made from the present state, or is "not
   decided" and takes a stated action.
3. Every claim is bound to the bytes it was made about, and goes stale
   when they change.

Five concepts are enough to say all of it:

| Concept | What it is |
|---|---|
| State | a tree at a pin: a commit and the digests of the paths that differ from it |
| Fact | a typed row derived from one file's bytes by a pure function; cross-file facts are a pure function of those |
| Event | one appended line that says what happened; never rewritten |
| Rule | a pure function from facts, events and a proposed effect to allow, deny, ask or not decided |
| Effect | what a call may do and did: read, write, run, network, commit; declared before, witnessed after |

Everything a user sees (a brief, a gate's standing, a receipt, an undo) is
a view of states and events and is never a source.

## The comparison

Counts are of `main` on 24 December 2026. "Commits" are the 1,408
non-merge commits since 1 December.

| Point | Clean slate | Today, with the count | Verdict |
|---|---|---|---|
| Truth and derivation | Git text is the truth; everything else is derived and can be rebuilt; every answer carries a pin | the same | **keep** |
| Where decisions live | a small pure crate, proved; nothing else pays for proofs | `writfold-core`, 23,000 lines, extracted and proved (470 Lean files, 107,000 lines, 3,277 theorems and lemmas). 120 commits touched it, 108 of them with `proofs/`. Of 61 commits to the index, none touched core and one touched proofs | **keep**: the cost is paid where the decisions are |
| What a proof run costs | in proportion to the change | a release that changes core runs claims for about five hours; one that does not reuses the record in minutes | **change when next touched**: a mutant bound to the import cone of what changed ([release speed 2](2026-12-04-release-speed-2.md)) is the right form; what a run still costs after it was not measured here |
| Store engine | an embedded engine with full text | bundled SQLite with FTS5; a lookup by id takes 3 to 13 microseconds | **keep** (the literature and the numbers are in the tracker) |
| Processes | short processes, no service | three static binaries; a start costs 0.6 ms; Core links no network | **keep** |
| Who writes the index | a reader never writes; it corrects the cache for itself | every reader refreshes under one write lock; a guard hook takes 244 ms where its own facts need 62 ms; 104 of 960 guard decisions not decided under load | **change now** |
| The index and work trees | derived once, shared | one index per work tree, built from nothing: 21 s (79 s in the field) | **change now** (#1357: 1.2 s) |
| What the index stores | what an answer reads | every token that could be an id is a row: 90 to 99.99% of them name nothing, and they are 37 to 42% of the file | **change now** |
| Publication | by a pointer, never by renaming over a file in use | the same, since v0.6.0-dev.90.3 | **keep** |
| Crates | by assurance and by job: kernel, store, effects, surface | by date: `writfold-kb` holds the knowledge base (index, parse, stale, vocab, write: about 30,000 lines) and the governing of execution (gate, guard, plan, deliver, hook, agents, handoff: about 55,000), and 266 files of integration tests. After an edit in it a check of the crate takes 10 s, and of the workspace with its tests 18 s, at four jobs | **change when next touched**, in the order below |
| Commands | named by job | about 39 verbs under `writfold kb`, of which `gate`, `guard`, `plan`, `deliver`, `hook`, `agent`, `handoff`, `checkpoint` are not about a knowledge base | **not worth it** alone; with the crate split, as aliases first |
| What happened | one journal per session, in one format; run records, receipts, usage and undo are views of it | four places: the harness's journal (`journal/`), the session ledger of what a host reported (`sessions/`), the guard's log (`guard-log.jsonl`), each with its own schema of lines, and the run's records in Git | **change when next touched** (not costed: the harness's journal was not read far enough) |
| Who decides a call | one function; grants widen, rules narrow | guard rules, gates, approvals, modes, posture, standings, each with its own file and precedence | **change now**, in its own RFC (one authority) |
| A kind | a function of the path | `layout::classify`, a pure function of the path | **keep**: it is what makes a reader's view cheap |
| Record formats | one format and declared kinds | front matter in Markdown, JSON for assets, relationships and runs; 69 schema names, 25 sorts, 39 words | **not worth it**: nobody is slowed by it, and the owner's KB would need converting |
| What changed in the tree | the runner's own layer says it | a walk before and after, already cached for read-only commands: 74 ms a command at 4,200 files, 336 ms at 34,700 | **keep**; a layer only together with undo of files ([#1320](https://github.com/writfold-dev/writfold/issues/1320)) |
| Read, edit, search | at the floor | read 3 to 4 ms a call; search 31 to 40 ms at 4,200 files and 180 to 290 ms at 34,700 (ripgrep with all cores: 60 ms) | **keep** |
| Documents | a design page, RFCs for what is costly to reverse, history in Git | 169 RFCs (58,000 lines) beside 214,000 lines of Rust; 594 of 1,408 commits touched the guides; the as-built pages are frozen since 18 December | **keep** as it is since the freeze |
| What a user learns | the five concepts and a handful of verbs | 39 verbs, 34 guide pages (16,000 lines), 69 schema names | **not established**: which verbs are used was not measured |

## What would be kept, and why

- **Git text as the truth, a derived index, a pin on every answer.** It is
  the first promise. Every faster design found in the literature that
  breaks it (a watcher's event stream, a layer over a tree that others
  write, a cache keyed by time) can answer from a wrong state.
- **The proved kernel in a crate of its own.** The history shows the
  boundary holds: changes to the index, the harness and the hooks do not
  pay for proofs, and changes to decisions do.
- **SQLite.** At this size no graph database, triple store, Datalog engine
  or other embedded engine was found to gain anything, and each one costs a
  process model Writfold does not have (one writing process, a server, a
  JVM) or the full-text index.
- **No daemon.** A process start is 0.6 ms. What a hook waits for is the
  refresh and one `git status`, not the start.
- **Three binaries.** That Core cannot reach a network is a property of
  what it links.

## The three things done differently

### 1. A reader never writes

The store's rule today is "bring the index up to date, then answer". The
clean-slate rule is "answer from the index as stored and the changed files
as they are; store when you can". The two give the same rows, by the law a
refresh already rests on. The second needs no lock to be right, so load on
one agent stops being a wait, or a refusal, for another. Together with
taking over a sibling's index and with not storing the mentions that name
nothing, this is the performance part of this research.

### 2. Split by job

`writfold-kb` would be three crates with dependencies in one direction:

- **store**: layout, model, parse, index, workspace (about 7,000 lines);
- **kb**: the reads and writes of knowledge (find, why, brief, context,
  impact, stale, vocab, record, propose);
- **govern**: runs, plans, gates, guards, deliveries, hooks, agents.

and what a session did would be one journal format with the harness and
the hooks as its two writers, with the guard's log, the ledger and a run's
receipts as views of it.

### 3. One authority

One function decides every call from the proposed effect, the facts at a
pin and the grants in force. Rules only narrow or ask for evidence; grants
only widen, and each has an issuer, a scope and a lifetime. An approval is
a grant issued by an answer, a mode is a named set of grants, and an open
mode is one grant of the widest scope from the operator. Designed in its
own RFC.

## The path

Each step leaves a working product.

1. **Now:** #1357 (a work tree takes over a sibling's index), #1285 (a
   guard hook's view). Both are small and independent.
2. **Next:** the mention candidates move into one compact table (its
   RFC); one authority (its RFC).
3. **When `writfold-kb` is next opened for a larger change:** move the
   store out first. Its modules (`index`, `parse`, `layout`, `model`,
   `workspace` and the small `error`, `look`, `at`) use nothing else of
   the crate but one item of `vocab`; `session`, `stale` and `vocab` do
   use `gate` and `verbs`, and stay. Then the governing of execution. The
   verbs get their new names as aliases at that point, and the old ones
   go one release later.
4. **When the journal is next opened:** one event format for the harness
   and the hooks. Not costed here.

**What the path needs of a host.** Nothing: no root, no file system
feature, no service. One step uses a feature where it is there: #1357
copies an index by a call the kernel serves as a clone on btrfs and XFS,
with the same answer on ext4, where the copy costs 0.6 s and the disk
space of the file (739 MB on the large KB).

**When to stop.** Step 3 is worth doing only for the build and for the
reader of the code: if the check after an edit in `writfold-kb` is not
shorter with the store moved out, stop after the store.

## What it would cost

- Steps 1 and 2: days of a builder each; the index format changes once
  (one rebuild per work tree, which #1357 makes one per repository).
- Step 3: mechanical and wide. No decision logic moves, so no proof run;
  the tauten layers and `rings.rs` change; every open pull request that
  touches `writfold-kb` has to be rebased, which is the real cost while
  four builders are at work.
- Step 4: unknown.
- The owner's KB: no conversion for any of it. The index is rebuilt; the
  records do not change.

## What could not be established

- Whether the harness's three crates (`writfold-agent` 39,000 lines,
  `writfold-harness` 12,000, `writfold-harness-view` 15,000) are the right
  cut. 82% of the commits to each of the two libraries also touch the
  application, which says a feature crosses all three, and does not say the
  cut is wrong: the view model is tested without a terminal.
- Which of the 39 verbs agents use, and which nobody does.
- What one journal would cost: the harness's journal was read at its
  header only.
- Whether the five hours of a claims run can be had for less with the same
  assurance. Proving the laws and testing the Rust against them, in place
  of extracting each kernel, would be cheaper and would be a weaker claim;
  it is not proposed.

## Proof obligations

None: no decision logic changes in this RFC. The RFCs it names carry
their own.

## Decision log

- 2026-12-24: drafted from the architecture research.
