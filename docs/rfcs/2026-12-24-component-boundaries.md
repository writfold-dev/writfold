---
rfc: "2026-12-24-component-boundaries"
title: "Component boundaries: seven components in one direction, with named evidence at each boundary"
status: accepted
implementation: in-progress
authors:
  - fable
created: 2026-12-24
updated: 2026-12-26
issue: https://github.com/writfold-dev/writfold/issues/1384
milestone: "Component boundaries"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Component boundaries: seven components in one direction, with named evidence at each boundary

## Summary

`crates/writfold-kb` is 104,800 lines without its tests, and 37 of its 45
modules, 103,000 of those lines, are one dependency cycle. Nothing in it
can be changed, checked or reasoned about apart from the rest. The proofs
do not reach it: all 636 claims are about `writfold-core`, the 23 TLA+
models, the Kani harnesses and the loom test run in no gate, and nothing checks
that a proved decision is called with the right inputs. (As drafted on
24 December. Since step 2 the quality gate checks the record of every
model, and on 26 December there are 26 of them.)

This RFC decides three things.

1. **Seven components with dependencies in one direction**: `core`,
   `records`, `index`, `kb`, `run`, `guard`, `surface`. Twelve percent of
   today's references (384 of 3,154) point against that order; the rest
   already agree with it.
2. **A boundary is a small typed interface with stated laws, and each law
   names its evidence**: Lean where the law is a decision, TLA+ where it is
   a protocol with crashes, Kani for hand-written decoders, a differential
   test only where nothing stronger fits, and for every proved law a test
   that fails when the caller is miswired.
3. **The order**: a check in `xtask quality` with a list of allowed edges
   that can only shrink comes first and moves no code. Then the thin edges
   are cut inside the crate, then crates are split from the bottom, each
   pull request either mechanical or semantic, never both, each with a
   number that must improve.

It starts when the speed work is acceptable (numbers below) and before
v0.6.0-dev.92. No verb, flag, output line or file format changes.

```text
TODAY: writfold-kb, 104,800 lines            TARGET: one direction (an arrow reads "uses")

 +---------------------------------------+    surface   verbs' grammar, dispatch, check, init   ~6,000
 | one cycle: 37 modules, 103,000 lines  |       |
 |                                       |    guard     guard rules, hooks                     ~15,000
 |  gate <-> plan <-> deliver <-> guard  |       |
 |    ^        ^         ^          ^    |    run       gate | plan, deliver, runs, agents     ~36,000
 |    v        v         v          v    |       |       (gate below the rest: second cut)
 |  defs <-> vocab <-> write <-> stale   |    kb        find, why, brief, stale, vocab, record ~33,000
 |    ^        ^         ^          ^    |       |
 |    v        v         v          v    |    index     workspace, pin, SQLite index, atomic     ~9,000
 |  verbs <-> session <-> request ...    |       |      write, lock
 |    ^                                  |    records   one file's bytes to typed facts, pure    ~5,000
 |    v                                  |       |
 |  index, parse, error, workspace       |    core      every decision, proved (exists)         23,600
 +---------------------------------------+
 outside it: layout, model, time, tmpdir,     Every component may use any below it, none above.
 shell (leaves); at, check, recover (tops)    411 module edges today; 64 point upward in this order.
```

## Motivation

Measured on `origin/main` at `66465a7f1` with
[`modgraph.py`](2026-12-24-component-boundaries/modgraph.py): a node is a
top-level module, an edge is a path in code outside tests that names
another module (`crate::x`, or `super::x` from the top level). Test files,
`#[cfg(test)]` modules and items are cut.

| Crate | Lines | Modules | In a cycle | Edges against the best order found |
|---|---:|---:|---|---|
| `writfold-kb` | 104,800 | 45 | 37 modules, 103,000 lines (98%) | 77 of 411 (19%) |
| `apps/writfold-agent` | 39,900 | 50 | 11 modules, 18,500 lines; three more cycles of 2 and 3 | 10 of 180 (6%) |
| `writfold-core` | 23,600 | 73 | 3 modules, 1,600 lines | — |
| `writfold-harness-view` | 16,000 | 34 | 17 modules, 12,600 lines | 14 of 125 |
| `writfold-harness` | 11,900 | 24 | 9 modules, 8,600 lines | 5 of 67 |

Two counts of `writfold-kb` are against two orders, and neither is the
other's correction. The 77 of this table are against the best order of
its 45 modules that was found, each module a place of its own. The 64 of
the picture above are against the order of the components drawn there,
in which an edge between two modules of one component points nowhere.
The check of step 1 counts in the second way, and its list also holds
the references to the crate's own items, which `modgraph.py` leaves out:
on main on 26 December `boundaries.toml` lists 62 edges of `writfold-kb`
against the order, in 382 references.

In `writfold-kb` there are 3,154 references across modules and 73 pairs of
modules that use each other. The lowest modules are in the cycle through a
handful of lines: `parse` by one call (`vocab::vref::parse`), `error` by
five, `workspace` through `seat` by one constant (`runs::SIDECAR`). Much of
the rest is a helper that lives in the wrong module: `gate::def_check::schema`
is used by `vocab`, `stale`, `store`, `declared`, `catalog` and `history`;
`gate::discover` by four modules below it; `verbs::record_row` by five;
`request::Request` (the working directory and the clock) sits in one type
with `Verb`, which names every module, so 18 modules import the top.

What it costs today:

- A check after an edit anywhere in the crate takes 10 s, and 18 s with the
  tests (#1360). Nothing can be built or tested apart.
- The crate is tauten tier `edge` because it mixes IO with decisions, so
  arithmetic, indexing and wildcard arms are warnings there (#104).
- A decision that is proved in `writfold-core` is named in about 1,000 places in
  `writfold-kb`. No check says that a call passes the facts the theorem is
  about (tauten#133 found this class three times).
- The models are not run. `docs/guide/assurance.md`: "TLC runs in no gate";
  `scripts/bounded`: "no gate runs it".

| Evidence | Count | About | Runs |
|---|---|---|---|
| Lean claims over extracted Rust | 636, with their mutants | `writfold-core` only | in a release whose core, `proofs/` or mutants changed (about five hours); reused otherwise |
| TLA+ models | 23, with 191 configurations (116 mutants, 39 probes); 26 on 26 December | 11 Core protocols, 12 of the harness | by hand; in no gate, in no release |
| Kani harnesses | 3 functions, run as 7 (intake 1, damage 6 pairs) | `writfold-harness`, `writfold-harness-view` | by hand, `scripts/bounded` |
| loom | 1 test, 4 scenarios | the agent's queue | by hand, `scripts/bounded` |
| Crate edges | exact list | every crate | every quality gate (`xtask`, TAU-T004) |
| Module edges inside a crate | none | — | never |

`apps/writfold-agent` does not have the same illness. Its modules are
mostly in order (10 edges against it; 31 of 50 modules in no cycle). What
it has is 40,000 lines in an application: `tools` (6,100), `provider`,
`auth` and `login` (6,700) and `journal` (2,100) are libraries that can be
tested only through a binary crate. It gets the same check from the first
day and no cut now: v0.6.0-dev.92 builds in `provider/`. The two harness
libraries have large cycles for their size and get the check too.

## The components

Lines are without tests; a target is what the component should hold when
its cuts are done. A component above about 25,000 lines has to say why it
is one.

| Component | Job | Made of today | May know | Target |
|---|---|---|---|---:|
| `core` (`writfold-core`) | every decision, pure, extracted and proved | as it is | nothing | 23,600 |
| `records` (new crate, tier `core`) | one file's bytes to typed facts; a path to its kind; the reader of hand-written TOML with spans | `parse`, `layout`, `model`, `cursor`, the readers of `defs`, the parsing half of `time` | `core`, `writfold-sources`; no IO, no SQLite, no Git, no clock | 5,000 |
| `index` (new crate) | where the KB is, which state the tree is in (the pin), the derived index (open, refresh, rebuild, verify, query), the atomic write and the lock | `index`, `workspace`, `look`, `seat`, `error`, `session` without its two caches, `published`, `recover`, `write/atomic`, `tmpdir` | `records`, `writfold-runtime`, SQLite | 9,000 |
| `kb` (`writfold-kb`, what stays) | knowledge: find, why, brief, context, impact, timeline; staleness; vocabulary; record writes; proposals; attached stores; catalogs | `verbs` (reads), `stale`, `vocab`, `write` (records), `proposal`, `matching`, `revision`, `history`, `catalog`, `declared`, `store`, `delta`, `observe`, `at`, `emit` | `index`, `records`, `core` | 33,000 |
| `run` (new crate) | governed work: gates and receipts, the run graph, deliveries, runs, handoff, agent definitions | `gate`, `plan`, `deliver`, `runs`, `handoff`, `agents`, the run verbs, `write/close*` | `kb` and below | 36,000, cut once more |
| `guard` (new crate) | answers a host's hook from facts at a pin; never writes a tracked file | `guard`, `hook`, `shell` | the facts of `run` and `index` through one view; `core` | 15,000 |
| `surface` (`writfold-app`) | the verbs' grammar, `Verb`, dispatch, `check`, `init`, `report` | `writfold-app`, `request`, `lib.rs`, `check`, `init`, `report` | everything | 6,000 |

Judged against the earlier cuts:

- **Store, kb, govern (#1369) is right in direction and too coarse.**
  Its `govern` would be 55,000 lines. `guard` and `hook` come out first:
  15,700 lines, and only 8 references in `run` and 55 in `kb` point at
  them (the lints in `defs` and three verbs). It is the hook's path, the
  one that must answer in a millisecond, so it is also the part that gains
  most from a small set of things it may know.
- **`gate` goes below `plan` and `deliver` as a second cut**: 98
  references agree with that, 32 do not. **`plan` and `deliver` stay
  together**: 58 references between them, in both directions, and they are one protocol
  (`RunGraph.tla`, `Invocation.tla`).
- **`parse/`: both were half right.** #104 moves it to a pure crate of
  tier `core`; #1369 puts it in the store beside SQLite. It is pure (no
  file of it touches IO) and the index is its first user, not its owner:
  `guard`'s view and `kb` read a file's facts without an index. So it is
  `records`, below `index`, and the store never sees a tier it cannot meet.
- **`defs`, `verbs`, `write` and `request` are not components.** Each is a
  collection by form (definitions, queries, writes) and is divided by job:
  the reader of a definition goes to `records`, its lint to the component
  that owns the kind; a verb goes to the component it asks; `Request`
  keeps the place and the clock, and `Verb` moves to `surface`.
- **No verb is renamed** (#104, 24 December).

## A boundary

A boundary is the public interface of a component as the one above it uses
it: a few types and functions, and the laws the provider guarantees and
the user relies on. `boundaries.toml` at the root lists, for each allowed
edge, its laws, and for each law its evidence by name. The check of step 1
refuses a law whose evidence does not exist (a theorem that no claim
names, a model file, a harness or a test that is not there).

The owner's order is followed: Lean first, TLA+ second, bounded checking
third, tests last and with a reason.

| Boundary | Interface | Laws | Evidence, and why this kind | What it does not show |
|---|---|---|---|---|
| `records` to all above | `classify(path)`, `parse(kind, bytes)`, `read_def(bytes)` | total on any bytes; a function of the bytes alone; a file yields facts or is counted unreadable with a reason; unknown fields are kept | **Kani** on the hand-written decoders (citations, line ranges, front matter, spans) for panics and arithmetic up to a stated length; tier `core`, so a new unchecked `+` or index is an error; the existing instance replay against `Calculus.Instance`. Not Lean: the decoders use strings, iterators and `serde`, which Aeneas does not translate | inputs longer than the bound; `serde_json` itself; that a kind's facts mean what its guide says beyond the replay's generated KBs |
| `index` to `kb`, `run`, `guard` | a session at a pin; `query`; `refresh`; `atomic(ops, expected)` | the rows at a pin are those derived from the files at that pin (refresh equals rebuild); a reader never sees a half-published index; a write is whole or absent and never replaces bytes it did not read; a busy or damaged index is said | **TLA+**: `KbWrite`, `KbRefresh`, `KbRepair`, `KbWriteGated` (crashes and several processes are what can go wrong here). **Differential**: `index verify` on generated KBs, since the equality is over SQLite and nothing stronger reaches it. The choice of files to read again is a decision and moves to `core` with a theorem if the inventory finds it outside | the models are hand-written, not derived from the Rust: the kill tests at the modelled steps are the only tie; SQLite, Git and the file system are trusted |
| `kb` to `run`, `guard`, `surface` | answers with pin, coverage and remainder; a citation's verdict; the vocabulary at a pin; record writes | an answer names its pin; `coverage=complete` only when nothing was left out; stale, fresh and unknown as `core` decides | **Lean**, already in `core` (walk, find, stale, vocab, the shared interpretation of #357); new here: a **wiring test** for each | that every verb builds the kernel's inputs from the right rows: only as far as the wiring tests plant it |
| `run` to `guard`, `surface` | `Facts` at a pin: the current run and step, a gate's standing, a receipt bound to its subject, a delivery's state | a receipt counts only for the bytes it was made about; met, ready, skipped and complete as `core` decides; two sessions and a crash leave one graph | **Lean** for the decisions (in `core`); **TLA+** for the protocol: `RunGraph`, `RunGraphRevision`, `Loop`, `RunKey`, `Invocation`, `ExitBinding`; wiring tests | the fold from event files to steps is unproved (assurance guide) and stays tested |
| `guard` to a host's hook | `judge(event, facts, posture, deadline)` | time alone never weakens a rule; an event that is not decided never passes under a closed posture (#1284); the answer from the view equals the answer after a refresh (#1285) | **Lean** for the first two, in `core` with #1284. **TLA+**: `KbRefresh` extended by a reader that does not write; `SessionLedger` for the appends. **Differential** for the view, fact by fact (the equality tests of #1361) | what the host does with a hook that dies (#1344); a command line is read, not run |
| the harness (`agent`, `harness`, `harness-view`) | as built | the turn, the queue, the frame | Lean (turn kernel), TLA+ (13 models), Kani and loom, all existing; they join the lanes below | unchanged |

The same question for every layer of the harness (drawing, the editor,
the verbs, the decisions, the world, the boundaries), with counts and the
issue for each missing piece, is in
[`docs/writfold/evidence-by-layer.md`](../writfold/evidence-by-layer.md).

Three rules hold for every row.

- **A proved law needs a wiring test.** A theorem is about a function; a
  user runs its caller. For each kernel called across a boundary, one test
  swaps or drops an input at the call site (a planted miswire) and must
  fail. The inventory is `laws/wiring.toml`; a kernel with no entry is
  listed as unwitnessed, not hidden.
- **Moving code is not proof** (#104, 3 December). A decision found in
  `kb`, `run` or `guard` goes to `core` with its theorems first, in a
  release that has a proof run anyway.
- **Bounded is never "proved"** (tauten bounded-evidence RFC): a model or a
  Kani run prints its bound, and a run with no failing negative is no pass.

`unsafe` is forbidden in the workspace, so Kani has no unsafe code to
check. Core has few threads: the deadline worker of the guard and of the
hook (`guard/after.rs`, `hook/site.rs`: a thread and a channel with a
timeout), a scoped fan-out in `stale`, and five locked or atomic statics.
The deadline worker gets a loom test with step 7 (an answer that arrives
after the deadline is never used); the others are short and stay tested.
Verus stays dropped (#482).

## Enforced from the first day

Step 1 moves nothing. `writfold-xtask quality` (which already parses every
file with `syn` and checks the exact crate edges) reads `boundaries.toml`:

```toml
[crate.writfold-kb]
order = ["records", "index", "kb", "run", "guard", "surface"]
[crate.writfold-kb.component]
records = ["layout", "model", "parse", "cursor", "time", "shell"]
# ...
[[crate.writfold-kb.against]]   # an edge against the order, with its count today
from = "parse"
to = "vocab"
sites = 1
```

- An edge against the order that is not listed fails. A listed edge whose
  count grew fails. A listed edge that is gone or smaller fails until the
  list is lowered, so the list only shrinks.
- The report prints the size of the largest cycle, the edges and the
  references against the order, for every crate. Those are the numbers
  each later step must lower.
- The check is calibrated like the others: a planted upward `use` must be
  named. It must reproduce this RFC's counts, or explain each difference
  (`modgraph.py` is the first measurement, not the check).
- A branch that is open when the check lands and adds an upward edge is
  told so at its next gate and moves the helper down: that is the purpose.
  The list is taken once, on the commit where the check lands.

## Proof obligations

None in this RFC: no decision logic changes. Two steps carry their own and
state them in their issues: the guard's decision at its deadline (#1284,
theorems first) and any decision the inventory of the `index` boundary
finds outside `core`.

## The order of cuts

Three phases. The owner's order of 24 December: speed first, then this,
then v0.6.0-dev.92 and later.

**Phase 1, speed, is acceptable when** all of these hold on the KB of
9,876 files of #1360, with released binaries:

| Measure | Today | Acceptable | By |
|---|---|---|---|
| guard hook, one rule, after an append to a 650 KB file | 396 to 545 ms | 100 ms | #1285 |
| the same under four writers and four hook loops: p90, longest | 1,593 ms, 2.7 s | 400 ms, 0.5 s | #1285 |
| decisions not decided in that mix, where no changed file bears on the rule | 104 of 960 | 0 | #1285 |
| a hook that works past its registered time | possible | none, by test | #1272 |
| a new work tree's first command | 21 s | 1.5 s | #1357 |
| `kb find` | 150 to 206 ms | 80 ms | #1242 |
| index file | 767 MB | 580 MB | #1364 |
| a release refuses a counted regression | no | yes | #1373 |

The thresholds are the issues' own measured prototypes with a margin; the
grooming may correct a number, not drop a row. That was planned as
v0.6.0-dev.90.6, #1344 of 90.7, 90.8, and #1373 of 90.9; the numbers
90.6 to 90.9 were never cut, and the work shipped as v0.6.0-dev.91.3
(#1285, #1357, #1344) and v0.6.0-dev.91.4 (#1364, #1242, #1373). The
format of the index changes before the index is moved, so the move is of
the format that stays.

Behind the cut, because they would be written twice: **#1361** and
**#1362** (each fact read through the hook's view is the interface between
`guard` and `run`; written now it reaches into `gate`, `plan` and
`deliver` by their internals, and again when those have an interface).
#1361 becomes step 7. **#1213** is not written twice; it only may not be
open while `index/` moves.

**Phase 2**, each step one pull request or a few, behaviour unchanged:

| Step | What | Kind | May start | Must improve |
|---|---|---|---|---|
| 1, #1389 | the check and `boundaries.toml`, for every crate | new check | at once | exists; counts printed |
| 2, #1390 | TLC, Kani and loom as lanes of `scripts/bounded` with a record | tooling | at once | every model (23 as drafted, 26 on 26 December), 7 Kani runs and the loom test run and recorded |
| 3, #1391 | thin edges that touch no file of `index/`, `guard/`, `gate/` | mechanical | at once | `parse` leaves the cycle (37 to 36); edges against the best order 77 to 68 or fewer |
| 4, #1392 | thin edges in `index`, `session`, `workspace`, `error`; `Request` without `Verb` | mechanical | after v0.6.0-dev.91.3 (#1288, #1285, #1357 merged) | no module of `records` or `index` is in a cycle with a module above them; largest cycle 30 or fewer |
| 5, #104 | `records` as a crate of tier `core`, with Kani (this is #104) | mechanical, then findings | after 3 | 0 edges against; tauten errors on a planted `v[0]` |
| 6, #1393 | `index` as a crate; its laws and models bound in `boundaries.toml` | mechanical | after 4 and v0.6.0-dev.91.4, when no pull request on `index/` is open | check time after an edit above it, measured |
| 7, #1394 | `guard` reads facts through one typed view (takes #1361; #1284's theorems) | semantic | after 6 | references from `guard` into `gate`, `plan`, `deliver`: 59 to 0 outside the view |
| 8, #1395 | `guard` as a crate | mechanical | after 7 | the hook's binary path links no `plan` writer |
| 9, #1395 | `kb` and `run` in one direction: `defs`, `verbs`, `write` divided by job | mechanical, several | after 6; beside 7 | references from `kb` to `run`: 232 to 0 |
| 10, #1395 | `run` as a crate; then `gate` below `plan` and `deliver` | mechanical | after 9 | cycle of at most `plan` and `deliver` |
| 11, #1396 | wiring tests: `laws/wiring.toml`, first the guard's and the gate's kernels | tests | after 1; grows with 7 and 9 | kernels called across a boundary without a witness: counted, then falling |

**Stop rule.** After step 6, measure `cargo check` after an edit in `kb`
(10 s today). If it is not shorter, no further crate is made: steps 7, 9
and 11 go on inside the crate, where the check of step 1 holds the
boundaries just as well, and steps 8 and 10 are closed with the number.
Any mechanical step that does not lower its number is reverted.

**Phase 3**: v0.6.0-dev.92 and later. What builds on parts that move:
#1214 and #1215 (a gate's subject: `gate/`, after step 9), #1284 (is step
7's proof), #944 (an index for a KB outside Git: after step 6), #959 and
#986 (small, any time, not during a move of their module). The providers
(#1121, #1122; v0.6.0-dev.93.1 today), the installer (v0.6.0-dev.93.2)
and the authority work are in the harness and wait for nothing here.

## What Tauten gives, and what is done before

Before Tauten 0.12: `scripts/bounded` gets a `tlc` lane (every model, its
mutants and probes, with the pinned jar) and writes one record per check,
keyed by the digests of its inputs. That is step 2 and needs nothing new.
When `cargo tauten bounded` ships (tauten#159 to #161, #164), the record
and the negatives move to it and the script goes.

Tauten does not have, and Writfold needs (proposed, and all four filed
with Tauten on 24 December 2026; a fifth filing followed):

1. Declared module boundaries inside a crate with a list that only
   shrinks (the check of step 1, general): today TAU-T004 stops at the
   crate. Filed as tauten#193.
2. A boundary's laws in the record: a consumer names the laws it relies
   on, and the check refuses one the provider did not establish
   (tauten#109, which waits for a second consumer; this is one). Filed
   as a comment on tauten#109.
3. Wiring witnesses as a lane: a planted miswire per claimed kernel, with
   the kernel untouched (tauten#133 made general). Filed as tauten#194.
4. `bounded --level ship` reuse by input digest across unrelated commits,
   so a release that did not touch a model starts no tool. Filed as a
   comment on tauten#159.

Beside the four, tauten#198 (25 December) names five things a project
that already has models and harnesses still sets up by hand after
tauten#159 to #166.

## What a release pays

| Check | Runs | Cost | Reuse |
|---|---|---|---|
| boundary check | every quality gate | seconds: `xtask` parses the files already | none needed |
| wiring tests | the unit gate | ordinary tests | none needed |
| TLC, Kani, loom | when a model, a configuration or a checked crate's source changed; never in the cut itself | to be measured in step 2 | the record, by input digest; `scripts/release preflight` only reads it |
| Lean claims | when `core`, `proofs/` or the mutants changed, as today | about five hours | as today (#363, #365 unchanged) |

No step of phase 2 starts a proof run of its own. The two that move a
decision into `core` ride a release that has one.

## What not to do

- No rewrite, and no pull request that moves and changes.
- No trait or injected interface whose only purpose is to turn an edge
  round. Move the code to the side it belongs to.
- No crate per module, and no crate before its edges against the order are
  0: a crate made early freezes a wrong line.
- No code moved into `core` to be called proved; no second record model.
- No cut of `apps/writfold-agent` before v0.6.0-dev.92's providers are in.
- No new verb names. No Verus.

## What would show this is wrong

- The list of step 1 has to be raised for honest work more than once or
  twice: the line is in the wrong place, and the components are redrawn.
- After step 6 the check is not shorter (the stop rule).
- A counted budget of #1373 gets worse after a step: reverted.
- A planted miswire passes: the evidence for that boundary is weaker than
  this table says, and the row is corrected before more is built on it.
- The faults found in use over a month are not at these boundaries.

## Alternatives

- **Later, after the speed releases** (v0.6.0-dev.91.4 as shipped; #104, 24 December): leaves the cycle
  to grow by about 1,400 commits a month. Step 1 costs no rebase.
- **Store, kb, govern as three crates in one step** (#1369): 232 and 55
  references from `kb` upward would have to be cut in the same pull
  request as the move.
- **Only crates, no check**: a crate boundary cannot be had before the
  cycle is cut, and the check holds a boundary before a crate exists.

## Compatibility and reversibility

Nothing a setup can notice. A mechanical step is reverted by its commit. A
crate split is the costly one to reverse, which is why none is made before
its edges are 0 and why the stop rule sits after the second.

## Unresolved questions

Owner questions. None was answered otherwise, so each is taken at its
recommendation and nothing here waits (`blocked_on` is empty):

1. The crate names `writfold-records`, `writfold-index`, `writfold-run`,
   `writfold-guard`. ("Store" is already the attached stores.) Recommended.
2. Is 33,000 lines for `kb` and 23,000 for `plan` with `deliver`
   acceptable as components? Recommended: yes until the stop rule's
   measurement, then judged again.
3. May `scripts/bounded` (TLC, Kani) become a required record for a
   release before Tauten 0.12 ships? Recommended: yes, as a record that
   preflight reads, never a run inside the cut. Decided with #1390, one
   step earlier than recommended: the record is required where a change
   is merged, by the quality gate, and the preflight does not read it. A
   stale record cannot reach main, so no release runs a bounded check or
   waits for one.
4. File the four Tauten proposals above? Recommended: 1 and 3 now.
   Done, and 2 and 4 as comments on the issues that exist: tauten#193
   (1), a comment on tauten#109 (2), tauten#194 (3), a comment on
   tauten#159 (4).

## Decision log

- 2026-12-24: drafted; the steps filed as #1389 to #1396 and #104
  (rewritten) in the milestone "Component boundaries". The owner set the order on the same day: speed
  until acceptable, then this, then v0.6.0-dev.92.
- 2026-12-25: [`docs/writfold/evidence-by-layer.md`](../writfold/evidence-by-layer.md)
  added: one table of evidence by layer. It adds no step and changes no
  order; one gap it found is #1473 (a model's record names its code).
- 2026-12-25: step 2 (#1390) built. `bounded.toml` declares every model
  with its configurations, every Kani harness and the loom test, each with
  what it must say; `scripts/bounded run` runs what is stale and writes
  `bounded.json`; `scripts/bounded check` starts no tool and is in
  the quality gate. The 25 runs that `spec/check_native_read.py` generated
  are configuration files. The counts in the table above are those of the
  day it was drafted; [`docs/writfold/evidence-by-layer.md`](../writfold/evidence-by-layer.md)
  has today's. What ties a model to its code is #1473 (a look at each
  changed function) and #1498 (one path of steps held on both sides).
- 2026-12-26: the text made to agree with what is. The releases 90.6 to
  90.9 were never cut; the rows name the releases the work shipped in
  (v0.6.0-dev.91.3 and 91.4). The four
  Tauten proposals are filed (tauten#193, a comment on tauten#109,
  tauten#194, a comment on tauten#159), and tauten#198 beside them. The
  two counts of edges of `writfold-kb` (77 and 64) are said to be against
  two orders, with the count on main (62 edges, 382 references). The
  models are 26. The owner's questions stand at their recommendations, so
  `blocked_on` is empty. The moves of phase 2 are in the milestones
  v0.6.0-dev.91.7.1 and v0.6.0-dev.91.7.2; the tracker #1384 has the
  table.
