---
rfc: "2026-12-26-harness-calculus"
title: "The harness calculus: four acts, one driver, and every tool a definition"
status: draft
implementation: not-started
authors: [Fable]
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/1734"
milestone: null
supersedes: []
superseded_by: []
blocked_on:
  - "owner: accepted together with the other studies of 26 December 2026, then placed in milestones"
---

# RFC: The harness calculus

## Summary

Harnesses are compared by their lists of tools: this one has `apply_patch`,
that one has worktrees. Programming languages were compared so until there
was a measure that did not depend on the list. This RFC gives the harness
such a measure and a core that is proved against it.

1. **The measure is not Turing completeness.** A shell has it, and a
   harness adds no computing to a shell. What a harness adds is control of
   effects. So the measure is over effects: a harness is *sound* when
   nothing happens that its one judge did not pass in the state where it
   happened, and *complete for a world* when every tool over that world can
   be defined from its operations without losing reach or knowledge.
2. **A core calculus.** A term is a finite tree of requests for
   operations. One driver runs it. The laws are proved once, in Lean, for
   every term over every signature of operations that meets two stated
   conditions. A draft that checks is beside this file:
   [Term.lean](2026-12-26-harness-calculus/Term.lean), 38 theorems, 13
   planted mistakes, each refused.
3. **Four acts, seven operations.** `look`, `change`, `start`, `emit`. The
   operations are `look`, `change`, `exec`, `judge`, `spawn`, `ask` and
   `emit`, and three verbs on what was started (`wait`, `stop`, `tell`).
   Each has an observable that no composition of the others gives. The
   reason for few operations is not fewer names: each needs one unproved
   piece of IO, so the basis is the trusted surface.
4. **Every tool is a definition.** What a model sees, every `kb` verb and
   every later convenience elaborates into operations. A tool needs a
   definition and no law, and a gate refuses a tool without one. That is
   the exact sense in which the core need not be opened again.
5. **One driver that is the proved one.** Tools stop doing IO. They ask
   for operations; the driver, which is `turn::step` extended, judges and
   performs them. A proved kernel that nobody calls
   ([#1692](https://github.com/writfold-dev/writfold/issues/1692)) cannot
   occur, because nothing else can act.

It is a draft. It changes no behaviour by itself. Three RFCs beside it
carry the parts that change what a person or a model sees:
[one `change` over three stores](2026-12-26-one-change-three-stores.md),
[the surface a model sees](2026-12-26-the-surface-a-model-sees.md) and
[terms before a guest](2026-12-26-terms-before-a-guest.md) (scripts: not now, and what would
change that).

## Motivation

### Counting verbs

The harness offers a model 16 tools. Core's command line has 40 first
words, of which the `kb` tool runs 18. Field use keeps asking for one more:
a fast-forward because `.git` is read-only in a command
([#1313](https://github.com/writfold-dev/writfold/issues/1313)), a way to
write the memory
([#1713](https://github.com/writfold-dev/writfold/issues/1713)), a task in
the background
([#989](https://github.com/writfold-dev/writfold/issues/989)). Each is
designed, proved and wired by itself. Nothing says when the list is
enough, or that the next tool obeys the laws of the last.

The other answer, "give the model a shell", fails the other way. A shell
computes anything, and what a command will touch cannot be decided from
its text. Field use shows both halves at once: in one long session 103 of
the main agent's 127 commands only read files, and 13 commands wrote files
against 23 successful edits
([#1584](https://github.com/writfold-dev/writfold/issues/1584)). The model
already writes its compositions, as shell and Python. What is lost there
is not turns. It is knowledge: which bytes were read, which file changed
from what to what.

### A proposal, tested

A proposal read for this RFC names seven primitives (observe, patch, exec,
vcs, kb, publish, control), five theorems and a scripting guest. Each
claim was checked against `origin/main` of 26 December 2026.

| Claim | Verdict | What the code and the record say |
|---|---|---|
| 16 tools and 35 `kb` verbs, 17 of them blocked | partly | 16 tools is right. Core has 40 first words; the `kb` tool runs 18 (`apps/writfold-agent/src/tools/kb.rs:28`) |
| `edit` was used 0 of 93 times because it is incomplete and punishing | false as a cause | The [session-friction RFC](2026-12-24-session-friction.md) says the work lay beside the tree, where `edit` and `read` refused; no edit was tried. The cost of the read before an edit is real, was measured in another session, and is designed away in [#1584](https://github.com/writfold-dev/writfold/issues/1584) |
| What a shell command touches cannot be decided, so a shell is unsound | partly | True of a free run. A contained run is bounded by its box whatever its text says; that is a premise here, not a refutation |
| Five theorems, proved once at the handler | partly | Three exist under other names (below). Compare-and-swap for every change does not exist as one law. "Local changes are reversible" is false: nothing undoes an edit or a command |
| Seven orthogonal primitives | false | `patch`, `vcs` and the `kb` writes are one act on three stores; "control" joins three operations with three different laws; the judge of a gate is hidden inside `kb` |
| A patch over several files is atomic | false | No file system commits several files at once. What can be promised is stated under "What a store owes" and modelled |
| A `before` of three lines is its own witness | partly | The criterion is that it occurs once, not its length. Already [#1584](https://github.com/writfold-dev/writfold/issues/1584) |
| A host tool for each Git verb, cherry-pick included | partly | Rejected on 24 December: each is a way to rewrite history with hooks off. A ref that moves forward is a change; rewriting is not offered |
| Observing is pure | false | A page fetched sends its URL out. It is an effect beyond the tree and is judged as one |
| A guest adds no trust assumption | false | It adds the guest's confinement, its determinism for a replay, and a worker process |
| With the guest the kernel is a typed lambda calculus with effect handlers | false | There is one fixed handler, the client is untyped, and operations are first-order. The simplest thing that is true is stated below |
| Every later verb is ten lines of user space | partly | Inside the stated world, yes: that is the conservativity theorem. A new kind of world is not (see "Ten futures") |

### What others built

Read from their published documentation on 26 December 2026.

- Claude Code's tools reference lists 60 names. Its experimental Code Mode
  runs JavaScript that makes tool calls; each call is checked as a call of
  its own in the modes that ask, the code itself runs outside the sandbox,
  a no at a prompt in the middle leaves the finished calls in place, and a
  session made with it resumes only with it.
- opencode lists 19 tools, among them `patch` (several files, for some
  models only), `execute` (JavaScript that combines tools) and three for
  worktrees.
- Codex's tools are a shell, `apply_patch`, a plan, an image view and a web
  search, by community references to its source; an official list was not
  found.
- pi gives four by default: `read`, `write`, `edit`, `bash`, and says what
  it leaves out.

Four lists, between 4 and 60 names, and no way to say which is more than
another. The table under "Every published tool, in four acts" is that way.

## The notion

### The world

An agent's work touches a world of **cells**, each holding a value, and of
**workers** that answer.

| Sort | Cells | Who may write them |
|---|---|---|
| Trees | a file at a path in the work tree, a work folder, a child's tree; absent is a value | the host, and a contained process inside its box |
| Refs | a branch tip, a worktree's head, the objects behind them | the host only: `.git` is reserved |
| Records | a KB record, a plan's position, a checkpoint, a receipt, a ledger line, an agent's inbox | the host only, through Core |
| Outside | a remote ref, a pull request, a page, a service | nobody here: bytes are sent, and what stands there afterwards is not ours to compare |
| Workers | a process, a child agent, the person | they answer; they are not written |

### Terms and the driver

A **term** is done, or asks for one operation and goes on with its answer:

```text
t ::= ret a | call o (fun a => t)
```

A term is finite. The model's loop is a sequence of terms and stays
outside: each response is one. A batch of calls, a tool's definition, a
child's whole run and a script are terms too.

The **driver** runs a term in a scope `g` (a child's narrower authority,
a bound a person approved). For each request it asks the one judge, in the
world as it is then. A passed operation is performed and the world
answers; a refused one changes nothing and is answered with the refusal.
Every line is journaled.

```text
g o   may w o   can o w a   k a runs from apply o a w        not (g o and may w o)   k (no o) runs from w
-------------------------------------------------------      ------------------------------------------------
        call o k runs from w, journal: (o, a, ran)                  call o k runs from w, journal: (o, no, refused)
```

The judge reads the world: answers given, rules, what was seen are state.
What the world answers is not determined (a process, a page and a person
answer as they please); everything else is.

### Sound

Soundness is a property of the journal, and holds of every term, typed or
not: **every operation that ran was passed by the scope and by the judge
in the world it ran in** (`sound`). The driver is a reference monitor, and
a monitor can enforce exactly the safety properties of its trace [8]. That
tells in advance what this calculus can promise and what it cannot: where
a value flows after a model has read it is not a property of one trace
[9], and no harness enforces it.

With what each performer owes (below), soundness of the journal becomes
soundness of the world: **no cell changes that the permit does not hold**
(`nothing_beyond`).

### Complete

"One `change` reaches every permitted world" is proved (`change_complete`)
and is nearly the definition of `change`. The content of completeness is
elsewhere.

A tool is **definable** over a signature when some term over it has the
tool's effect on the world and learns what the tool learns: the tool's
answer is a function of the term's journal. A signature is **complete for
a world** when every tool over that world is definable. This is
expressibility in Felleisen's sense [10] and simulation in Tripunitara and
Li's [11], with knowledge added.

It can be refuted. `cannot_tell`: take any relation between worlds that
every operation keeps and under which the judge and the world answer
alike. A term run in two related worlds is answered alike, line for line.
So **a tool whose answer differs between two related worlds is definable
by no term, however long**: the signature lacks an observation.

Three instances, the last of which this design nearly missed:

| A tool that knows | Worlds no term tells apart without | So the signature has |
|---|---|---|
| that nothing else matches (`search` with `coverage=complete`) | reading single cells: two trees that differ in a file never asked for | `look` at a set of cells, with its remainder |
| which call changed a file | a process's word: a file changed by the command or by another program | `change`, which names its cells before it writes |
| that nobody wrote the file since the agent saw it | digests alone: a file written by another agent with the same bytes, or changed and changed back | a **view**: the digest and the write generation. The preimage of a change is a view, not a hash ([#1584](https://github.com/writfold-dev/writfold/issues/1584) has this; "compare-and-swap on SHA-256" does not) |

**The thesis.** That the world above is all an agent's work touches is not
a theorem. It is a thesis, as Church's is, and its evidence is the table of
every published tool below. A tool that cannot be defined names a sort of
cell or a worker that is missing, never a missing verb.

### What a process breaks

A process is a relation between worlds, not a function. Three theorems
say what follows, and the sandbox is their premise, not a footnote:

- `exec_sound`: **if** the process changes no cell outside its box
  (`Boxed`, the sandbox: tested, not proved) and the box lies within the
  permit, no cell outside the permit changes.
- `exec_is_some_change`: under the same premise, whatever it did, one
  `change` would have done. A process brings computing and no authority.
- `opaque_is_no_change`: where one start can end in two worlds, **no call
  decided beforehand equals the process**. Which change it will be is
  known only when it has ended. So a process has no preimage to compare,
  and its word about a file is no witness
  (`run_never_credits`, `proofs/Calculus/Run.lean:450`).

A free run has no box. The theorems do not speak of it, and the calculus
says so: it is the operator's own shell
(`uncontained_never_violates`, `Run.lean:319`).

## Proof obligations

### The core, in `proofs/Calculus/Term.lean`

The draft is [Term.lean](2026-12-26-harness-calculus/Term.lean): plain
Lean, core only, checked with Lean 4.35. `sh check.sh lean` runs it and
[mutants.py](2026-12-26-harness-calculus/mutants.py).

| Law | Statement | Planted mistake that must break it |
|---|---|---|
| `progress` | Where the world always answers, every term runs to its end from every world. A refusal is an answer | |
| `sound` | Every operation that ran was passed by the scope and the judge in the world it ran in, and its answer is one the world gave | the driver does not ask the judge; the scope is ignored |
| `refused_says_no` | A refused operation is answered `no` and was not passed | |
| `scope_narrows` | Under a scope within a scope, only what both pass runs | |
| `runs_bind`, `bind_runs` | **No laundering.** A composition's run is a run of the first part, then of the second on its result, each judged alone; and nothing else is in its journal | |
| `within_sound` | A term judged within a bound asks for nothing outside it, run or refused | the bound forgets the continuation |
| `within_never_refused` | While scope and judge pass the whole bound, nothing in the term is refused or asked about again | |
| `plan_exact`, `plan_within` | A term whose calls depend on no answer has an exact list, and its journal is that list | |
| `costs_sound` | A run never asks for more than the term was judged to cost | the cost of a call is not taken off |
| `resume_runs` | After any prefix of a journal, what is left is a term whose run is the rest: no operation twice, none skipped | a replay performs a refused call; a refused call changes the world |
| `answers_determine` | Two runs answered alike end alike. Only the world's answers are free | |
| `frame_runs`, `nothing_beyond` | A cell no operation declared as written is as it was; with a judge that passes only what is held, no unheld cell changes | a performer owes no frame |
| `commute`, `can_commute`, `swap_ran` | Two operations of which neither writes what the other reads or writes give the same world and the same answers in either order | independence checked on one side only |
| `change_cas`, `change_exact`, `change_frame`, `change_sound`, `change_determined` | A change found every preimage; every named cell holds its new value; no other cell moved; no unheld cell moved; the result is fixed before it is made | no preimage; not held; a cell named twice; the old value written |
| `change_complete` | Every world that differs in finitely many held cells is one change away | |
| `prefix_admitted` | Every prefix of an admitted change is an admitted change | |
| `exec_sound`, `exec_is_some_change`, `opaque_is_no_change` | See "What a process breaks" | the box is no premise |
| `cannot_tell` | See "Complete" | |
| `expand_within`, `surface_sound` | **Elaboration keeps the judgement**, and a surface adds no law | |

### Proved already, under another name

Not restated. The core's laws are about any term; these are about the
kernels that the judge, the stores and the workers are built from.

| What the calculus needs | Proved as | Where |
|---|---|---|
| One judge, a no dominates, who said so | `no_dominates`, `held_names_its_grant` | `proofs/Calculus/Authority.lean:547`, `:883` |
| Delegation only narrows | `attenuate_narrows`, `attenuate_trans`, `only_operator_widens`, `project_only_narrows` | `Authority.lean:696`, `:703`, `:799`, `:727` |
| An answer covers what was asked | `answer_is_exact` | `Authority.lean:1043` |
| The judge's word does not depend on the order of statements | `word_ignores_order` | `Authority.lean:1927` |
| A call runs only after a pass; a result is released only after its record; every call is answered | `dispatch_needs_pass`, `release_needs_record`, `every_call_answered` | `proofs/Calculus/Turn.lean:144`, `:369`, `:162` |
| A batch: all or nothing admitted, bounded, released in call order | `batch_refused_whole`, `batch_bounded`, `release_in_call_order` | `proofs/Calculus/Batch.lean:306`, `:462`, `:510` |
| A splice removes only the bytes it names | `chain_unique_exact`, `complement_unchanged_all`, `all_or_nothing` | `proofs/Calculus/Splice.lean:197`, `:307`, `:179` |
| A create never overwrites | `create_needs_absent` | `Splice.lean:341` |
| A commit holds only named paths, on a new or the same branch, and publishes nothing | `commit_within_tree`, `new_branch_only`, `commit_never_publishes` | `proofs/Calculus/Commit.lean:184`, `:192`, `:316` |
| An adoption needs the base to stand, once | `adopt_needs_base`, `adopt_once` | `proofs/Calculus/Fleet.lean:83`, `:89` |
| A gap stays a gap; unknown never counts as seen | `gap_stays_gap`, `unknown_never_saw`, `chained_whole_iff` | `proofs/Calculus/Cover.lean:39`, `:84`; `Extent.lean:143` |
| A command is contained unless asked; what it changed is judged | `contained_when_not_asked`, `contained_is_judged` | `proofs/Calculus/Run.lean:131`, `:336` |
| Fuel is conserved and given back once | `reserve_conserved`, `refund_once`, `shares_fit` | `proofs/Calculus/Budget.lean:88`, `:100`, `:193` |
| A class of evidence is never promoted, nor its issuer | `class_never_promoted`, `issuer_never_promoted` | `proofs/Calculus/Evidence.lean:43`, `:427` |
| One answer per question, to the one named | `one_answer`, `answer_takes_only_the_named` | `proofs/Calculus/Asked.lean:214`, `:65` |

Three of these become corollaries once `change` is a kernel: the splice's
frame, the commit's branch rule and the adoption's base are each "the
preimage stands and no other cell moves", for a file, a ref and a tree.

### Models, where things interleave

Beside this file, checked with TLC by `sh check.sh tlc`, up to the bounds
of each configuration and no further:

| Model | Says | Planted mistakes, each violating the invariant named |
|---|---|---|
| [ChangeCrash.tla](2026-12-26-harness-calculus/ChangeCrash.tla) | A change of three cells with another program writing and the host stopping twice: the journal holds it before the first write; a cell is only ever old or new; what is written is a prefix; the result names what stands. A store with an atomic commit is whole at every moment; a file tree is not (the probe `Torn`) | `NoIntent` (`LoggedFirst`), `NoRecheck` (`NeverOver`), `InPlace` (`NoThird`), `NoMend` (`ToldTrue`) |
| [JudgeStamp.tla](2026-12-26-harness-calculus/JudgeStamp.tla) | What the judge reads moves between the pass and the start: the performer starts only at the stamp the pass was given at, else the call is judged again. A no after the start ends nothing (the probe `Revoked`) | `NoCompare`, `SilentMove` (`StartedAsJudged`) |

The first model corrected the design: after a stop the host knows of a
cell only what stands there, so a torn result names the cells found new,
not the cells it believes it wrote.

### Kernels, and what stays tested

| Kernel | In | Becomes |
|---|---|---|
| The driver's step | `crates/writfold-core/src/native/turn.rs`, extended | a nested request of a tool enters as a call does; `sound`, `resume_runs` hold of it by a link theorem |
| `change::admit` | `crates/writfold-core/src/native/change.rs`, new | held, view or preimage, no cell twice; the prefix; three instances |
| The stamp | `crates/writfold-core/src/native/authority.rs` | a pass names the identity of the statements it was decided on |
| What may run together | `crates/writfold-core/src/native/batch.rs` | `Apart` over declared cells |

Tested and not proved: each performer's frame (it writes only what it
declared: the sandbox for a process, a table test and a property test for
the others), the reading of a call into operations, the journal's bytes,
Git's own behaviour. Referent, universe and site are those of the
[one authority RFC](2026-12-24-one-authority.md): the operation's declared
cells are its universe, and a cell the host cannot classify is judged at
its strictest place.

## The basis

### Four acts

| Act | Operation | Cells or worker | Its law | Without it |
|---|---|---|---|---|
| look | `look` | any address: a file, a set of files, a revision, a record, a child's journal, a page | the answer carries its digest and its remainder; a gap stays a gap; a derived value is no witness | nothing is known: `cannot_tell` with "the trees agree on every cell asked for" |
| change | `change` | cells the host owns: files, refs, records | compare, swap, frame, exact; the decision before the first write | a process can write files in its box, but names no cell beforehand (`opaque_is_no_change`), and reaches no reserved cell at all |
| start | `exec` | a process in a box | sound under the box; adds no reach; witnesses nothing | no program of the project runs: no compiler, no test |
| start | `judge` | a declared check over pinned bytes | the host writes the receipt; its issuer is never the model | a model can run the check and say it passed, and that is a model's word (`issuer_never_promoted`) |
| start | `spawn` | a child agent | its statements are the parent's with narrowing appended; fuel is shared and given back once | a process is not a principal: its calls are not judged |
| start | `ask` | the person | one answer, to the question named; nobody present never asks | nothing else reaches the person, who is the only one that widens |
| emit | `emit` | outside | bytes that were fixed before the person was asked; once; never taken back | a command with the network can send, but what it sent is not known |

`wait`, `stop` and `tell` are verbs on what `start` returned. They appear
with work in the background
([#989](https://github.com/writfold-dev/writfold/issues/989)), and are one
lifecycle for a task, a child and a question: started once, ended once,
told once.

Why `emit` is not a `change`: the other side offers no preimage to
compare and nothing to restore. That is the one line between what can be
undone and what cannot, and it is drawn by the store, not by the tool.

Why seven and not the proposal's seven: `patch`, `vcs` and the `kb` writes
are `change` over three stores, one law proved once. `control` was three
operations with three laws. `judge` was hidden in `kb`. Counting the names
is the game this RFC ends; what counts is that each row above has a
separating observable, and that each operation costs one performer in the
trusted base.

### What a store owes

`change` is one law. Its performers differ, and the law says what each
owes, so that nobody reads "transaction" into files.

| Store | Its performer owes | After a stop |
|---|---|---|
| Refs | **the whole**: every ref of the change moves or none (Git's ref transaction) | the journal's line and the ref say which |
| Records | **the whole**, under Core's write lock (`spec/KbWrite.tla`) | as Core's writer does today |
| Trees | **a prefix**: the decision first (every preimage stands), the change journaled before the first write, each file replaced by rename where its preimage still stands, in the order named | the host goes over the cells again: a cell found new is done, one found old is written, one found neither ends it; the result names the cells that stand new |

`prefix_admitted` is why a prefix is acceptable: it is itself a change
that the same permit admits and that a smaller call would have made. A
change of one file is whole on every store, costs what an edit costs
today, and writes no line beforehand.

### What was asked: is anything missing?

| Asked about | Answer |
|---|---|
| Time and waiting | `wait` on what was started, with an end. A timer is a process that sleeps; nothing new. That something *eventually* happens is not a safety property and stays in TLA+ |
| Cancel | `stop`. A no that arrives after a start ends nothing by itself (`JudgeStamp`, the probe) |
| Memory across a cut of the context | Cells of the records store (a checkpoint, a plan's position) and `look`. A cut changes no view ([#1584](https://github.com/writfold-dev/writfold/issues/1584)) |
| Asking a person | `ask` |
| Pictures | A value that `look` returns, not an operation ([pictures as content](2026-12-26-pictures-as-content.md)) |
| Secrets | **Not solved, and said so.** A secret is a cell whose value must not reach the model. The host can use one without showing it (a provider key, a route's server). A process that holds one can print it, and no trace property forbids that; only a box without the secret does |
| Undo | A change that kept its preimage is undone by a change (compare-and-swap again, so an undo over somebody else's later write is refused). A process's writes are undone only if its box was a tree of its own. An emit is never undone |

## Every published tool, in four acts

The test of the thesis. A row that cannot be filled is a gap, and the gap
is named as a sort of cell or a worker.

### Writfold today

| Tool | Is |
|---|---|
| `read` | `look` at a file, or at `agent:N` |
| `search` | `look` at a set of files, with its remainder |
| `web` | `look` at a page: an effect beyond the tree |
| `skill` | `look` at a declared skill, with a ledger line |
| `edit` (`before`/`after`, `edits`, `create`) | `change` of one file: a splice, or a create over absence |
| `commit` | `change` of a ref: the tip moves to a commit of the named paths |
| `worktree` | `change` of refs (a new branch) and of a tree (a new folder) |
| `adopt` | `change` of the parent's files, each preimage the base, each value the child's |
| `run` | `exec` |
| `kb` (13 reading verbs) | `look` at records |
| `kb stale`, `kb check` | `look`, and an `exec` per checker where one is held |
| `kb gate run`, `deliver` | `judge` |
| `kb plan`, `kb checkpoint` | `change` of records |
| `publish` | `emit` |
| `report` | `change` of a record on this machine; sending it is the person's `emit` |
| `spawn` | `spawn` |
| `mail` | `tell` |
| `ask` | `ask` |

Gaps this shows in today's surface, each closed by a definition and no
law: a file cannot be deleted, moved or written whole except through a
command; a file at a revision is read only through a command; a ref
cannot move forward; the memory cannot be written
([#1713](https://github.com/writfold-dev/writfold/issues/1713)); nothing
is undone.

Core's other first words: `record`, `cite`, `observe`, `propose`, `status
--set`, `init`, `handoff`, `agent prepare` are `change` of records;
`proposals accept`, `gate waive`, `gate attest`, `plan skip` are the
person's `change`, and a model's counts for nothing
([#1714](https://github.com/writfold-dev/writfold/issues/1714)); `repos`,
`policy`, `vocab`, `lint`, `export`, `checker`, `catalog`, `reports`,
`flow` are `look`; `index` rebuilds what `look` reads and changes no cell
of the world; `hook` and `guard` are the judge itself and are never a tool.

### Others

As far as published on 26 December 2026. "Definable" means: by a term over
the seven operations, with what Writfold's stores and addresses are once
the three RFCs beside this one are built.

| Tool | Harness | Is | Definable |
|---|---|---|---|
| Read, read | all four | `look` at a file | yes |
| Glob, Grep, glob, grep, find, ls | Claude Code, opencode, pi | `look` at a set of files | yes |
| Edit, edit | Claude Code, opencode, pi | `change`: a splice | yes |
| Write, write | Claude Code, opencode, pi | `change`: a whole file over a view or over absence | yes, with "put" |
| `apply_patch`, `patch` | Codex, opencode | `change` of several files: add, update, move, delete | yes, as a prefix on a file tree: neither of them is a transaction either |
| NotebookEdit | Claude Code | `change`: a splice of a JSON file | yes |
| Bash, shell, bash | all four | `exec`, in whatever box the harness has | yes |
| Bash in the background, Monitor, `write_stdin` | Claude Code, Codex | `exec` with `wait`, `stop`, `tell` | with tasks; **`tell` to a process is a gap** today |
| TaskStop | Claude Code | `stop` | with tasks |
| Agent, subagent, Workflow | Claude Code, opencode | `spawn`, and a term of spawns | yes |
| SendMessage, ListAgents | Claude Code | `tell`; `look` at the agents | yes within one session; **a second session is a gap**: another principal's world |
| AskUserQuestion, question | Claude Code, opencode | `ask` | yes |
| EnterPlanMode, ExitPlanMode | Claude Code | a scope: the term runs under a bound that holds no change, then `ask` | yes, as a scope |
| TodoWrite, TaskCreate and its kin, `update_plan` | Claude Code, Codex | `change` of records of the session | yes |
| EnterWorktree, ExitWorktree, `worktree_*` | Claude Code, opencode | `change` of refs and a tree; removing one is a gap in the surface | yes |
| WebFetch, webfetch | Claude Code, opencode | `look` at a page | yes |
| WebSearch, websearch, `web_search` | Claude Code, opencode, Codex | `look` at a search service | **gap: a worker outside that answers a query**. Definable only where the operator names such a service |
| MCP tools, resources and events | Claude Code, opencode, Codex | a call to an outside service with the model's own arguments, and its answer | **gap: an outside worker**. Writfold calls an MCP server only to publish a candidate's bytes |
| LSP | Claude Code | `tell` and `wait` on a long-lived process | **gap**: needs `tell` |
| Skill, skill | Claude Code, opencode | `look` at a skill | yes |
| `view_image`, `generate_image` | Codex, opencode | `look` returning a picture; a process that makes one | yes, with pictures as content |
| browser, computer use | opencode, Claude Code | a device that is looked at and acted on | **gap: a device**. No box, no preimage; reachable only by a free run |
| CronCreate, ScheduleWakeup, RemoteTrigger | Claude Code | a timer that starts a term later, here or in a cloud | here: `wait` and a wake ([#989](https://github.com/writfold-dev/writfold/issues/989)). **A cloud is a gap: another machine** |
| PushNotification, SendUserFile, Artifact, CodeHost | Claude Code | `emit` | yes, through a route the operator named |
| REPL, `execute` | Claude Code, opencode | a term written as a program | a term; see [terms before a guest](2026-12-26-terms-before-a-guest.md) |

Read as a whole: nothing in four tool lists needs an eighth operation. The
gaps are four sorts of world: **an outside worker that answers** (search,
MCP), **a process that is spoken to** (LSP, a terminal), **a device**
(browser, desktop), and **another machine or session**. Each is a new
performer and a new row in a signature, not a change of the laws, with one
exception stated under "Ten futures": a device has no box and no preimage,
so neither `exec_sound` nor compare-and-swap speaks of it.

## Design

### Tools ask, the driver acts

Today a tool declares its effects, is handed what was held, and does its
own IO (`crates/writfold-harness/src/tool.rs`, `Tool::run`). Its claims
are checked as it makes them. That is a monitor around code that could do
otherwise.

Decided here:

- A tool is a state machine that yields requests for operations and is
  fed their answers. It holds no file handle, starts no process and opens
  no socket. `xtask quality` refuses a tool module that names `std::fs`,
  `std::process` or `std::net`, by the table of owners of the
  [one owner per concept RFC](2026-12-26-one-owner-per-concept.md).
- Seven **performers** do the IO, one per operation, in one module each.
  They are the trusted base, with the sandbox and Git.
- The driver is the only caller of a performer. A request that a tool
  yields enters `turn::step` as a call does: judged, performed, recorded,
  released. This is the law the parked script RFC called
  `script_call_is_call`, stated for every caller.
- Because `sound` holds of every term, a tool's definition need not be
  proved, or even trusted, for safety. Only what a person is shown before
  a term runs depends on it, and that is checked as it runs: a request
  outside what the tool declared is a fault and is refused, as
  `Claims` does today.

So a proved kernel that nobody calls cannot occur for the calculus: the
driver is the kernel, and there is no other way to act. Where a tool is
moved, the old path is deleted in the same change.

### What survives extraction

The calculus is not extracted; kernels are. Aeneas takes first-order Rust:
no closure stored in a value, no trait object, so a term as a data
structure (a constructor that holds a function) does not pass, and a free
monad in Rust would not either.

The shape that passes is the one `turn::step` has: a step machine from
what happened to what the engine must do, over plain data. The term never
exists in the kernel. It exists as the stream of requests a tool yields
and the answers it is fed; the continuation is the tool's own state,
outside the kernel. The link theorem says: every sequence of outputs of
the step machine, for any stream of requests, is the journal of a run of
some term in the sense of `Runs`. The laws then hold of the machine by
that one theorem. It is the most expensive step of this RFC, and it rides
a proof run.

What remains trusted, by name: the seven performers; the sandbox; Git;
the engine's obedience to the step's output, held by a type (a performer
takes a token that only the step's dispatch makes, as `Permit` is made
today); the translation and Lean's kernel.

### The judge and the state it read

The judge reads the world, and the world moves between a pass and a
start: an answer is taken back, a policy file changes, another agent's
statement arrives. A running call's acts are held against the permit it
was given (`crates/writfold-harness/src/tool/claim.rs`); nothing compares
that permit with the statements as they stand when an act starts.

- Everything the judge reads has one identity, the **stamp**: it changes
  when a statement is added or ends, when a file that statements were
  read from changes, when a requirement's standing is decided on another
  snapshot. Core's site decision returns the identity of what it read.
- A pass carries its stamp. A performer starts only while that stamp is
  the present one. Otherwise the call goes back to the judge: judged
  again, not refused.
- Promised is soundness at the start. A no after the start ends nothing;
  `stop` does.

`JudgeStamp.tla` is this, with the two ways to get it wrong.

### What may run together

`commute` needs what each call reads and writes to be known before either
answers. That is what a call declares.

| Together with | `look` | `change` | `exec`, tree read-only | `exec` that may write | `judge` | `spawn` | `ask`, `emit` |
|---|---|---|---|---|---|---|---|
| `look` | yes | if it reads none of the change's cells | yes | no | yes | yes | in order |
| `change` | | if no cell is shared | if the command needs none of the cells: not known, so no | no | no | own tree: yes | in order |
| `exec`, tree read-only | | | yes | no | yes | yes | in order |
| `exec` that may write | | | | no | no | own tree: yes | in order |

A command that may write declares its whole box, so it runs alone against
anything in that tree. That is the price of opacity, and a reason to give
a command a tree of its own. What is never reordered: `ask` and `emit`,
which a person sees.

`swap_ran` is proved for two calls. For a batch it must be extended by
induction over adjacent swaps; that is open.

### Core or harness

There are two calculi and one interface, not one calculus with two
signatures.

- **Core's calculus is of judgments**: what is known and what a site
  answers (`Tri`, `Decision`, the accounted universe, evidence and its
  classes, referents). It is closed and it is Core's.
- **The harness's calculus is of effects**: this RFC. It is parametric in
  the judge and in what an answer carries. Core's word enters as a
  statement by a rule (`Authority.rule`, `Authority.lean:136`), which can
  withhold and never hold (`project_only_narrows`). A `look`'s answer
  carries Core's coverage unchanged.

| Part | Lives in | Because |
|---|---|---|
| The laws (`Calculus/Term.lean`), the driver's step, `change::admit`, the stamp | `writfold-core`, `proofs/` | kernels and laws are Core's; the harness depends on Core |
| The performers of records and of `judge` | `writfold-kb` | they are Core's own writer and gate run |
| The performers of trees, refs, processes, agents, the person, outside | the harness | they are the harness's IO |
| Tools, the surface per provider | the harness | definitions |

**What another harness gets.** Core under Claude Code's hooks is the
judge for somebody else's driver. It gets: a decision for each event *as
reported*, the ledger, the gates and their receipts. It does not get
`sound` of what the tools did, `nothing_beyond`, compare-and-swap or the
frame: its tools are opaque to Core, as a process is. It would wrongly
believe otherwise if Core's pages said "sound" without a subject. So the
assurance page says of each law of this RFC whether it holds of *Core's
decision* or of *a driver that links the kernel and owes the frame*, and
`guard selftest` prints which of the two this host is.

### Ten futures

A core is worth its name if the future does not reopen it. GHC's core did
not stay System F, and DOT's soundness took years of attempts. So ten
futures were held against this one. **E**: expressible as it is. **C**: a
new row in a signature (a performer, an address, a value), no change of
the laws. **T**: a true change.

| Future | Verdict | Why |
|---|---|---|
| A second person (a reviewer who may approve) | C in the judge, none in the core | The core is parametric in `may`. `Authority.lean` names who may widen; its laws about "the operator" are restated for a set of persons |
| A remote machine | C | Cells with another address, a performer that owes the same frame |
| A clock | E | An observation the world answers. That something happens *in time* is liveness and is not the core's |
| Answers by chance (a sampled model, a flaky test) | E for every law here | Every law holds for all answers. A law about expectation would be a true change |
| Money | C | `Costs` over numbers that add; a price is a `cost` |
| A store with other consistency (a database, a tracker) | C | `change` where the store compares, `emit` where it does not |
| A process that is spoken to | C | `tell`; the laws of what was started |
| Agents that speak to each other as peers | E for safety, T for protocol | Each message is judged. That a conversation ends or never deadlocks is what session types give [12]; not taken, and modelled per protocol in TLA+ as today |
| Undo, speculation, "all of it or none" | E | A scope with a tree of its own, then one `change` against the base |
| Where a value may flow (a page's text into a push; a secret into a result) | **T, and not promised** | Not a property of one trace [9]. A model that has read a value can write it anywhere. The calculus offers only a judge that reads history ("after a page was read, an emit asks") |
| A device with no preimage (a desktop) | **T for two laws** | No box and no compare. `sound` and the journal hold; `exec_sound` and compare-and-swap do not apply |

Eight of eleven are rows. The two that are true changes are the two that
no monitor can enforce, and the calculus says so instead of growing.

### Closest work, and why the simplest suffices

- **Algebraic effects and handlers** [1][2]: a signature of operations,
  terms as trees over it. Taken: the signature and the free model. Not
  taken: handlers as terms. There is one handler, and a client cannot
  install another.
- **Interaction trees** [3]: such trees as a way to verify interpreters.
  Taken: the shape. Ours are finite, so no coinduction and no
  bisimulation are needed; the loop is outside.
- **Effect systems and graded monads** [4][5]: a judgement that bounds a
  term's effects by a grade from an ordered monoid. Taken for sets
  (`Within`) and numbers (`Costs`), each proved by itself; the general
  monoid is open and not needed yet.
- **Capabilities** [6][7]: authority passed on only narrowed; a kernel
  proved to enforce integrity. Taken long ago in `Authority.lean`; seL4's
  integrity theorem is the nearest relative of `nothing_beyond`, and its
  cost lay where ours does, in the refinement to the code that runs.
- **Enforceable policies** [8][9]: what a monitor can promise. Taken as
  the border of the calculus.
- **Selective and applicative functors** [13]: what a computation will do
  can be listed exactly when later effects do not depend on earlier
  results, and only bounded otherwise. Taken as `Plan` and `Within`.
- **Batching independent requests** [14]: taken as `commute`.
- **Rely and guarantee** [15]: other writers act between our steps.
  Taken: laws are stated of the journal, not of the state alone, and
  every change compares.
- **Session types** [12]: not taken.

The client is a model. It is untyped, it cannot be made to write typed
terms, and it need not: the driver is a monitor, and typing is used only
to show a plan. So the simplest sufficient thing is a first-order
signature, its free terms and one fold. Anything richer would be proved
about programs no model writes.

## Performance

No proposal here may make a call slower than today. Counted work, not
time: process starts, tree walks, file reads and writes of a target,
syncs, Git starts, bytes into the model.

| Path | Today | Budget | Where it gets cheaper |
|---|---|---|---|
| Judge one call | `effects()` once, `decide`, the site | the same, plus one comparison of two numbers at the start | |
| A request that a tool yields | does not exist; a tool's inner step is unjudged | one `decide` over a list already built; no site consult for an operation the call's own judgment covered | |
| `change` of one file | read, digest, temporary file, sync, digest again, rename | the same six; no journal line beforehand | |
| `change` of n files | n calls: n requests to the model, or one command | one call: n times the above and one journal line | n - 1 requests |
| Delete, move, write whole | a command: a sandbox start, two tree walks, a shell | one `change` | a process start and two walks each |
| A file at a revision | a command with `git show` | one Git start by the host | a sandbox start, a shell, two walks |
| A ref moved forward | a free run, a box, a wait for the person | one ref transaction | the box, in the modes that hold it |
| `exec` | a sandbox start, two tree walks | the same; an overlay as its box is to be measured ([#1740](https://github.com/writfold-dev/writfold/issues/1740)) | possibly one walk |
| Into the model | a command's output; then `git status` or `cat` to see what it did | the result names what changed, with digests | follow-up calls |

Each row becomes a counted-work test with the change that touches it.

## Compatibility and reversibility

No backward compatibility is owed. Every step ships alone and leaves the
harness working: a tool is moved behind the driver one at a time, and its
old path is deleted in the same change. `Term.lean` is plain Lean and
changes no kernel. Reverting a moved tool restores its old file.

A journal written before a tool moved replays as it does today; the
operations a moved tool yields are new lines with the call as their
parent.

## Alternatives

- **Keep adding tools, each with its laws.** That is today. It has no end
  and no measure.
- **A shell and nothing else.** Complete for reach, and blind: no
  preimage, no witness, no reserved store, no person.
- **Seven primitives by store.** Three of them are one law. It would be
  proved three times and drift.
- **One operation, "do".** A signature of one operation with a tag is the
  same signature with a worse judge: the laws are per operation because
  the premises are.
- **A typed calculus with handlers.** Proved about programs no model
  writes.
- **Verify a trace afterwards instead of a driver.** A checker over the
  journal proves what the tools reported. It is what Core can give another
  harness, and it is kept for that; for our own harness the driver costs
  the same proof and leaves no report to trust.

## Evidence and tests

- `sh check.sh lean` in the proofs image: `Term.lean` checks; 13 of 13
  mutants are refused, 11 of them at a ground instance too.
- `sh check.sh tlc`: both models hold in their configurations (204 and 51
  states; 57), six mutants violate the invariant they name, two probes
  show what is not promised.
- The table of published tools: no row needs an eighth operation; four
  gaps, named.
- Accepted when `Term.lean` is in `proofs/Calculus` with its mutants in
  the gate, the first tool (`edit`) runs behind the driver with its old
  path deleted, and the counted-work tests of the rows it touches hold.

## Rollout

The order of work is [#922](https://github.com/writfold-dev/writfold/issues/922).
What this changes in it:

| Planned | Effect |
|---|---|
| dev.91.7.4, the author's fact ([#1713](https://github.com/writfold-dev/writfold/issues/1713), [#1714](https://github.com/writfold-dev/writfold/issues/1714)) | **must precede**. A model's write to the memory is a `change` of records by a model; that it counts as a model's is what makes `judge` an operation of its own |
| dev.91.8, the proof run with the one authority | **is the base**: the judge. Nothing in it is delayed. [#1584](https://github.com/writfold-dev/writfold/issues/1584) lands as designed; its view is the preimage of `change`, so its laws are written with those names and become an instance later, without a second restatement |
| `Term.lean` into `proofs/Calculus` | rides dev.91.8 as its last rider if accepted in time; else the next proof run. It reads no kernel, and everything under `proofs/` is an input of every claim |
| [#1724](https://github.com/writfold-dev/writfold/issues/1724), Writfold commits what it wrote | is `change` of a ref of the KB's repository; one model for both |
| dev.92, tasks ([#989](https://github.com/writfold-dev/writfold/issues/989), [#950](https://github.com/writfold-dev/writfold/issues/950)) | unchanged in what ships. Its kernel's lifecycle is stated over what was started, of any kind, so that a child and a question are instances later ([#1745](https://github.com/writfold-dev/writfold/issues/1745)) |
| dev.92.1, a fast-forward by the host ([#1313](https://github.com/writfold-dev/writfold/issues/1313)) | becomes the ref instance of `change`; no kernel of its own |
| [#459](https://github.com/writfold-dev/writfold/issues/459), scripts | stays parked; [terms before a guest](2026-12-26-terms-before-a-guest.md) says what is built instead and what would un-park it |
| [#1424](https://github.com/writfold-dev/writfold/issues/1424), the edit format behind one seam | is the surface RFC's per-provider shape |

Steps, each useful alone:

1. **`change` of files.** `edit` gains a whole file over a view, delete,
   move and several files in one call, on today's kernels. Field use is
   the reason: files are written through the shell because `edit` cannot.
   ([#1736](https://github.com/writfold-dev/writfold/issues/1736))
2. **What a command changed, as facts**, with digests, renewing views.
   ([#1740](https://github.com/writfold-dev/writfold/issues/1740))
3. **The table of definitions and its gate**: every tool names the
   operations it may ask for. No behaviour changes.
   ([#1742](https://github.com/writfold-dev/writfold/issues/1742))
4. The laws into `proofs/Calculus`
   ([#1735](https://github.com/writfold-dev/writfold/issues/1735)),
   `change::admit` as one kernel
   ([#1737](https://github.com/writfold-dev/writfold/issues/1737)),
   the stamp ([#1741](https://github.com/writfold-dev/writfold/issues/1741)).
5. The driver, one tool at a time, `edit` first
   ([#1744](https://github.com/writfold-dev/writfold/issues/1744)).

## Unresolved questions

For the owner; a default is taken for each.

1. **Is the core this small?** Default: yes. Terms, one driver, a
   signature with two conditions. No handlers, no types on the client.
2. **Seven operations, with `judge` and `emit` apart from `exec` and
   `change`.** Default: yes; each has a law the other cannot have.
3. **Tools lose their IO.** Default: yes, one tool at a time, starting
   after dev.91.8. It is the costly part and the one that makes #1692
   impossible.
4. **`Term.lean` rides dev.91.8.** Default: yes if accepted before the
   kernel freeze, else the next proof run.
5. **The four gaps** (an outside worker, a process that is spoken to, a
   device, another machine). Default: none is built now; `tell` comes
   with tasks; an outside worker waits for a need.
6. **The two things not promised** (where a value flows; a device).
   Default: said plainly in the guide, and not worked around.

## References

1. Plotkin and Power, "Algebraic operations and generic effects", 2003.
2. Plotkin and Pretnar, "Handlers of algebraic effects", 2009.
3. Xia et al., "Interaction trees: representing recursive and impure
   programs in Coq", 2020.
4. Lucassen and Gifford, "Polymorphic effect systems", 1988.
5. Katsumata, "Parametric effect monads and semantics of effect systems",
   2014.
6. Miller, "Robust composition", 2006.
7. Klein et al., "seL4: formal verification of an OS kernel", 2009; Sewell
   et al., "seL4 enforces integrity", 2011.
8. Schneider, "Enforceable security policies", 2000.
9. Clarkson and Schneider, "Hyperproperties", 2010.
10. Felleisen, "On the expressive power of programming languages", 1991.
11. Tripunitara and Li, "A theory for comparing the expressive power of
    access control models", 2007.
12. Honda, Yoshida and Carbone, "Multiparty asynchronous session types",
    2008.
13. Mokhov, Lukyanov, Marlow and Dimino, "Selective applicative functors",
    2019.
14. Marlow, Brandy, Coens and Purdy, "There is no fork", 2014.
15. Jones, "Tentative steps toward a development method for interfering
    programs", 1983.

Published tool lists, read on 26 December 2026: Claude Code's tools
reference and its Code Mode page; opencode's tools page; pi's package
documentation; for Codex, community references to its source.

## Decision log

- 2026-12-26: drafted. The notion of completeness, the basis and the
  verdicts on the proposal were sent for review after the first hour;
  three answers were taken as given there: the calculus is parametric in
  the signature, grades are proved for sets and for numbers each by
  itself, and the judge reads the world. `ChangeCrash.tla` corrected the
  design of a torn result on its first run. A draft until the owner
  accepts it with the other studies of the day.
