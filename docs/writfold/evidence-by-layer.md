# Evidence by layer

Which kind of evidence each layer of the harness has, which kind fits it,
and what is missing. One table, so that "is this proved?" has one place to
look. It adds no work of its own: every missing piece is an issue that
exists, mostly a step of the component boundaries epic
([#1384](https://github.com/writfold-dev/writfold/issues/1384)), whose
order it does not change.

Counted on `origin/main` at `f325a510d`, 25 December 2026; the three rows
of bounded checks were counted again with #1390, which also made 25 runs
that a script generated into configuration files, and again when the
lexer's harness, the three of the pastes' ranges, one more mutant of
`KbHookRead`, two small configurations of `HarnessSite` and one of
`RunGraph` came in, and with nine mutant configurations and a probe of `HarnessGate` (#1537, #1539, #1542), and with `HarnessGoal` and its 34 configurations (#1601). The commands
are at the end; count again before quoting a number.

## What exists

| Evidence | Count | About | Runs |
|---|---|---|---|
| Lean claims over extracted Rust | 673, all proved, with 1,253 mutants | `writfold-core` only; 206 of them the harness's decisions (`native`) | in a release whose core, `proofs/` or mutants changed, about five hours; reused otherwise |
| TLA+ models | 27, with 284 configurations (184 mutants, 55 probes); 283 are runs, and one has never ended and is declared so | 14 protocols of the KB and its runs, 13 of the harness | `scripts/bounded run`, recorded in `bounded.json`; the quality gate refuses a model, a configuration or a citation without a current record ([#1390](https://github.com/writfold-dev/writfold/issues/1390)). In no release |
| Kani | 7 harness sites, 11 runs: `intake` one push; `damage` six pairs of frames of one row; one step of the lexer on a text of up to 6 bytes; three laws of the ranges under a prompt's pastes, every integer | `writfold-harness`, `writfold-harness-view`, `writfold-syntax`, `writfold-agent` | `scripts/bounded run --tool kani`, recorded with the models; a harness or a site that is not declared is refused |
| loom | 1 test, 4 scenarios | the queue between the input thread and the loop | `scripts/bounded run --tool loom`, recorded with the models |
| Module order inside a crate | 13 crates checked; 97 listed edges against the order, which may only fall | every crate | every quality gate ([#1389](https://github.com/writfold-dev/writfold/issues/1389), done) |
| Wiring tests (a proved kernel is called with the right facts) | `laws/wiring.toml`: 28 planted-miswire sites across `guard` and `gate` (28 witnessed, 357 unwitnessed external kernels listed in `docs/guide/assurance.md`; ratchet may only fall) | `writfold-kb` (`guard`, `gate`) | static check in quality gate (`laws/wiring.py`); planted miswires in unit-gate time (`laws/wiring.py --run`, #1396) |
| Tests | 805 in the agent, 337 in the harness, 263 in the view, 1,742 in `writfold-kb`, 482 in the core; 39 terminal scripts, 24 of them in a pseudo-terminal | | the unit gate |

**A record says that a model was checked, not that the code is the
model.** `bounded.json` shows that each configuration said what it
must for the model and the configuration as they are in the tree. It does
not show that the code takes its steps in the model's order:
`KbHookRead.tla` found no error while the code made a hook's view before
the read transaction the model had it in
([#1479](https://github.com/writfold-dev/writfold/issues/1479)). Nor does the tie of
[#1473](https://github.com/writfold-dev/writfold/issues/1473): ten models
name the functions they stand for, and a named function that changes
fails the gate until someone has read it against the model and recorded
why the model still stands for it. That asks for a look at a change; the
function of #1479 had not changed. A test
that compares the order of named steps finds only an order somebody
already suspected ([#1498](https://github.com/writfold-dev/writfold/issues/1498),
a pilot); giving every statement on the hook's connection to a step of
the model is not built
([#1505](https://github.com/writfold-dev/writfold/issues/1505)).

**A run that passes says something only of what it reached.** Since
[#1530](https://github.com/writfold-dev/writfold/issues/1530) each
configuration that must pass is recorded with the actions it never took,
the parts of its model it never evaluated, and the implications in its
invariants whose premise it never saw hold; each needs a reason in
`bounded.toml`, and `scripts/bounded reach Model` prints them. Three
things this does not find, in plain words:

- **An invariant whose premise never happens.** "If a result is late, it
  is kept" holds in every state when no result is ever late. Where a
  premise held in some states and not in others, the record shows that by
  itself. The tool prints nothing that tells a premise that always held
  from one that never did, so those are listed for a person to say
  which, with the run that shows the premise or the words `no probe yet`.
  Only a run in which the premise is seen to hold settles it, as
  `HarnessSite.late.cfg` and its probe do for the late result.
- **A combination that no run had.** Every part of `RunGraph.tla` is
  evaluated by some run that passes: `RunGraph.same.cfg` drifts and
  crashes, `RunGraph.cfg` merges two clones. No run that ended did both,
  and no count of parts shows that. `RunGraph.narrow.cfg` exists because
  somebody read the two configurations side by side.
- **With which values.** A part that was evaluated once is counted as
  reached, whatever the state was.

**Drawing has no proof.** The layout kernel is an accepted RFC
([#1397](https://github.com/writfold-dev/writfold/issues/1397)) whose
crate does not exist; none of its steps is started. What drawing has today
is the Kani check of the damage diff on frames of one row, a test of the
wrap up to four characters (Kani does not finish it,
[#471](https://github.com/writfold-dev/writfold/issues/471)), and eight
tests that no row is too wide, each for its own screen.

## The table

| Layer | What goes wrong | Has today | The kind that fits | Missing, and where | Cheapest next step | Not worth proving |
|---|---|---|---|---|---|---|
| **Drawing** (`writfold-harness-view`, 16,000 lines) | a row one cell too wide, and the screen slips from then on; columns that jump; a control character reaches the terminal; a cut that hides that something is missing | tests; Kani on the damage diff at one row; 339 design frames, some held equal by golden tests | **Lean**, in a proof project of its own, for the few functions that place cells. **A checker of finished frames in the tests** for the rest | all of it: [#1398](https://github.com/writfold-dev/writfold/issues/1398), [#1399](https://github.com/writfold-dev/writfold/issues/1399), [#1400](https://github.com/writfold-dev/writfold/issues/1400) | #1399, the checker. It is tests and no proof, it runs over every screen and width, and what it finds decides how far the proofs go | the painter, tones, markdown, wording, the checker itself. Seven of eighteen past drawing faults were about cells; the others were state, words and keys, which no kernel sees |
| **Editor and input** (`editor`, `edge`, `terminal` in the agent) | a paste dropped without a word and a paste changed (both found on 25 December); the cursor inside something that is one thing; a pasted `@name` that reads a file; a paste that ends itself and sends the prompt | a seeded test over drafts and keys; loom on the queue; terminal tests of the keys | **Kani** for the arithmetic of ranges (no loops, every value). **Seeded tests** against a plain model for the text. **Types** for "presenting cannot write the text" | the ranges' laws and the text kept as it came: the pastes tracker (#1460, steps #1463 and #1461). A paste the reader never bounds: #1472 | #1463: four functions over whole numbers with their Kani harnesses, wired to nothing | Lean for the editor: its faults are in strings and in what the terminal sends, where Lean does not reach. The fold rule (two comparisons). The terminal library's parser. Grapheme rules |
| **The verbs** (`kb` commands; the harness's tools) | a verb builds a proved kernel's inputs from the wrong rows, and every theorem stays true; a tool does more than it declared; a decoder panics on bytes | the kernels the verbs call are proved; differential tests of the readers (29 vocabularies, 300 generated, 1,200 TOML documents, the instance replay); `HarnessEdit` | **A wiring test** for each kernel called across a boundary. **Kani** on hand-written decoders. A **check at run time** that what a call did lies in what it held | wiring: [#1396](https://github.com/writfold-dev/writfold/issues/1396). Decoders: [#104](https://github.com/writfold-dev/writfold/issues/104). Declared against done: [#1430](https://github.com/writfold-dev/writfold/issues/1430) | #1396 for the guard's and the gate's kernels. The first wiring test is worth more than the next claim: 673 claims have no witness that their callers use them rightly | each verb's file and Git plumbing in Lean; Kani on `serde` |
| **The decisions** (`writfold-core`, 23,600 lines) | two places decide one thing and differ; a decision made outside the core; a record older than the code | 673 claims with mutants; the gate refuses a stale record; the authority table as a golden file | **Lean**, as it is | the decisions still outside it: [#1345](https://github.com/writfold-dev/writfold/issues/1345) (one authority), [#1284](https://github.com/writfold-dev/writfold/issues/1284) (the guard at its deadline) | nothing new: they ride the one release that has a proof run (v0.6.0-dev.91.8) | more theorems about kernels that are proved already; moving plumbing into the core to call it proved |
| **The world**: files, Git, SQLite | a crash between two writes; two processes; a reader that sees half an index | `KbWrite`, `KbRefresh`, `KbRepair`, `KbWriteGated`, `KbCopy`, `KbHookRead`; kill tests; `index verify` on generated KBs | **TLA+** with crash points; kill tests at the modelled steps as the tie to the code | the models are not run or recorded: #1390. The laws bound to their models: [#1393](https://github.com/writfold-dev/writfold/issues/1393). A record that goes old when the code beside a model changes: #1473 | **#1390.** It is the largest gap in this table: evidence that is written, cited in the documents, and not known to pass today | SQLite, Git and the file system: trusted and named |
| **The world**: processes, the terminal, provider streams | a child that outlives its stop; a terminal left in raw mode; a stream cut in the middle | fault tests; the panic and hangup tests in a pseudo-terminal; proved retry and stop decisions in `native`; `HarnessJournal`, `HarnessGate` | **fault and kill tests**; TLA+ only where there is a protocol with a crash (the journal) | recorded runs: #1390 | #1390 | a model of the terminal; a proof of a stream parser. The test that fits a parser is cutting its input at every byte |
| **The world**: several agents at once | mail lost or delivered twice; an answer that reaches the wrong question; a stop that leaves a child | `HarnessFleet`, `HarnessMail`, `HarnessMailRoute`, `HarnessAsk`, `HarnessBatch`, `HarnessSteer`, `HarnessSite`; loom on the queue | **TLA+** for the protocol; **loom** where threads share memory, which is the queue and the deadline worker and nowhere else | recorded runs: #1390. loom for the deadline worker: with [#1394](https://github.com/writfold-dev/writfold/issues/1394) | #1390 | loom beyond those two: the other shared state is five short statics |
| **Boundaries between components** | an edge against the order; a law relied on that nobody established; a decoder that panics; a kernel wired wrongly | the module order check; exact crate edges | the **structural check** (exists); **Kani** on decoders; **TLA+** bound to the boundary; **wiring tests** | #104, #1393, #1394, [#1395](https://github.com/writfold-dev/writfold/issues/1395), #1396 | keep the epic's order | a trait put in only so that something can be proved about it |

## What to do first

1. **#1390, run what exists.** Done: every model, harness and loom test
   is declared with what it must say, run by one command and recorded, and
   the quality gate refuses a change of one without its run. It touched no
   product code, and every other row's bounded evidence lands in its
   lanes. The first full run found one mutant that had passed since
   18 December (`HarnessSite.mutant-RedispatchLate`: with the cancel
   obeyed no result is late, so it was the base model) and one
   configuration no run of which has ever ended (`RunGraph.wide.cfg`,
   which did not finish). Two passing configurations could not reach
   what they were about, and have a small one beside them now; looking
   for that in every run is #1530. What ties a model to its code is
   #1473, #1498 and #1505.
2. **#1399, the frame checker.** The cheapest evidence drawing can have,
   and the measurement that says whether the proofs of #1400 pay.
3. **#1396, the first wiring tests.** Without them a claim says something
   about a function and nothing about the program.

Then #1400. The rest follows the epic.

## Where a proof would buy little

- **Lean for the editor or for a paste.** Its real faults were a limit
  nobody said and a cleaning nobody wanted. Both are in strings and in
  what a terminal sends. A test at the wire finds them; Lean does not see
  them.
- **More Lean in the core before any wiring test.** The core is the best
  covered part of the program. The next hour is worth more at its callers.
- **TLA+ for anything without a crash or a second actor.** A model of one
  thread doing one thing is a slow test.
- **Kani on code with strings or `serde`.** It does not finish (#471).
- **A proved frame checker.** A hundred lines of adding; its mistakes are
  found by removing a check and seeing a test fail.

## What Tauten would have to offer

So that a project gets these lanes with little setup. Today Writfold has
`scripts/bounded` with its own declaration (`bounded.toml`) and record
(`bounded.json`), about 900 lines of Python and their tests that
a lane of Tauten would replace (#1390).

| Need | Tauten today | Planned there | Still missing |
|---|---|---|---|
| Find the models, harnesses and loom tests in the tree | no | a warning for those not declared (tauten#195) | writing the declaration from what was found |
| Pinned tools | Kani fetched by the project's own script | the tools in one image (tauten#157, #173) | — |
| A record bound to its sources | for proofs | `tauten-bounded.json` with inputs (tauten#159) | for a model, the code it is about |
| Reuse when nothing changed | for proofs | carried results at ship level (tauten#159, with Writfold's wish) | — |
| A budget | for proofs (tauten#196) | a timeout for each check | an estimate and a total for the bounded lane |
| A second proof project in one workspace | no: `proofs/` is the only one | — | needed for `proofs/cells` |
| This page, generated | no | one table over both records (tauten#166) | by layer, with the layers that have nothing |

Filed as tauten-dev/tauten#198.

## Counting again

```sh
python3 -c "import json;print(len(json.load(open('proofs/claims.json'))['claims']))"
ls spec/*.tla | wc -l; ls spec/*.cfg | wc -l; ls spec/*mutant*.cfg | wc -l; ls spec/*probe*.cfg | wc -l
scripts/bounded check | tail -1; scripts/bounded plan --all --again | tail -1
grep -rn "kani::proof" --include=*.rs crates apps | wc -l
grep -rln "cfg(loom)" --include=*.rs crates apps
python3 -c "import tomllib;print(sum(len(c.get('against',[])) for c in tomllib.load(open('boundaries.toml','rb'))['crate'].values()))"
ls laws/wiring.toml
```
