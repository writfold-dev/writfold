---
rfc: "2026-12-26-harness-calculus"
title: "The harness calculus: two sorts, four acts, one driver, and every tool a definition"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-26
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/1734"
milestone: "v0.6.0-dev.92.1"
supersedes: []
superseded_by: []
blocked_on: []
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
   every term over every signature of operations that meets stated
   conditions. A draft that checks is beside this file:
   [Term.lean](2026-12-26-harness-calculus/Term.lean). A dozen of its laws
   carry the weight (the table under "Proof obligations"); 28 planted
   mistakes are each refused. The laws are stated twice: for a run
   alone, and for a run beside others, where between any two lines
   somebody else moves (a child, a person, another session) and each
   law names what it needs of them.
3. **Two sorts of thing and four acts.** A world has *cells*, which are
   looked at and changed, and *workers*, which are started and told, and
   then waited for or stopped. A store (files, refs, records) and a kind
   of worker (a process in a box, a check, a child, the person, the
   outside) are *rows*: each says what its performer owes. Today there are
   seven performers. The number is no theorem. The reason to keep rows few
   is that each is a piece of unproved IO, so the rows are the trusted
   surface.
4. **Every tool is a definition.** What a model sees, every `kb` verb and
   every later convenience is a pure function from a call to the
   operations it asks for. A tool needs a definition and no law, and a
   gate refuses a tool without one. That is the exact sense in which the
   core need not be opened again.
5. **One driver that is the proved one.** Tools stop doing IO. The driver,
   which is `turn::step`, judges and performs each operation, and the Lean
   has the theorem that this machine runs the tool's term
   (`drives_iff_runs`). A proved kernel that nobody calls
   ([#1692](https://github.com/writfold-dev/writfold/issues/1692)) cannot
   occur, because nothing else can act.

It is a draft. It changes no behaviour by itself. Three RFCs beside it
carry the parts that change what a person or a model sees:
[one `change` over three stores](2026-12-26-one-change-three-stores.md),
[the surface a model sees](2026-12-26-the-surface-a-model-sees.md) and
[terms before a guest](2026-12-26-terms-before-a-guest.md) (scripts: not now, and what would
change that).

The first draft was read by two reviewers. What they found, and what
changed, is under "Decision log"; every fault found has a planted mistake
that now fails.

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
| Seven orthogonal primitives | false | `patch`, `vcs` and the `kb` writes are one act on three stores; "control" joins three acts on workers with three different laws; the check behind a gate is hidden inside `kb`. No argument separates the seven, and none is possible: the count of rows is not a theorem |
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

| Cells | What they are | Who may write them |
|---|---|---|
| Trees | a file at a path in the work tree, a work folder, a child's tree; absent is a value | the host, and a contained process inside its box |
| Refs | a branch tip, a worktree's head, the objects behind them | the host only: `.git` is reserved |
| Records | a KB record, a plan's position, a checkpoint, a receipt, a ledger line | the host only, through Core |
| The judge's own | statements, answers given, an allowance, a count of refusals | the driver only |

| Workers | What they are | What is known of them |
|---|---|---|
| A process in a box | a command, a build, a test | it changes nothing outside its box; what it did inside is not known beforehand |
| A process without a box | a command the person let out | nothing: it is the person's own shell |
| A check | a declared checker over fixed bytes | as a process; its receipt is written by the host |
| A child | another agent under a narrower authority | every operation of its own is judged |
| The person | | answers once, to the question shown, and only by a key pressed after it was shown ([#1808](https://github.com/writfold-dev/writfold/pull/1808)) |
| The outside | a page, a remote, a service | it is sent bytes and may answer; what stands there afterwards is not ours to compare |

### Terms and the driver

A **term** is done, or asks for one operation and goes on with what it is
shown of the answer:

```text
t ::= ret r | call o (fun shown => t)
```

A term is finite. The model's loop is a sequence of terms and stays
outside: each response is one. A batch of calls, a tool's definition and a
child's whole run are terms too.

The **driver** runs a term in a scope `g` (a child's narrower authority,
a bound a person approved). For each request it asks the one judge, in the
world as it is then. A passed operation is performed and the world
answers; a refused one is not performed, is answered with the refusal, and
leaves only the judge's own note (a count of repeats). Every line is
journaled.

```text
g o   may w o   can o w a   k (shows a) runs from apply o a w      not (g o and may w o)   k (no o) runs from note o w
--------------------------------------------------------------      --------------------------------------------------
     call o k runs from w, journal: (o, shows a, ran)                  call o k runs from w, journal: (o, no, refused)
```

Three things in these rules matter later.

- **The answer fixes the effect, and the client is shown part of it.** Of
  a process the client learns its output and what the host observed, not
  all it did. So the journal holds what was shown and cannot rebuild the
  world: `resume_runs` gives the term that is left and says nothing of
  the world, and two runs shown alike may end in two worlds (a ground
  case is in the draft).
- **The judge reads the world.** Answers given, rules, what was seen and
  what was spent are cells. What the world answers is not determined (a
  process, a page and a person answer as they please); everything else
  is.
- **The rules are atomic.** Judge and performer act in one step in one
  world. The machine that runs does not; what bridges the gap is the
  stamp ("Sound", "The judge and the state it read") and is not a
  consequence of the Lean.
- **Nobody is alone.** A child works while its parent runs, a person
  edits a file, another session writes the memory. The first form of the
  rules has nobody else between two lines; the second ("Beside others")
  has any step of the surroundings there, and says which law needs what
  of them.

### Sound

Soundness is a property of the journal, and holds of every term, typed or
not: **every operation that ran was passed by the scope and by the judge
in the world it ran in** (`sound`). The driver is a reference monitor, and
a monitor can enforce exactly the safety properties of its trace [8]. That
tells in advance what this calculus can promise and what it cannot.

In the Lean, `sound` holds by the shape of the rule: one rule judges and
performs. In the machine a pass and a start are two moments. So `sound`
reaches the machine only under two hypotheses, which the link theorem
names and which are owed by code and checked by a model:

1. **The verdict fed to a start is the judge's for the state it starts
   in.** This is the stamp ("The judge and the state it read";
   `JudgeStamp.tla` (planned)).
2. **Nothing the performer reads moved between its own compare and its
   act.** This is the view compared at the write, per store ("What a
   store owes"; `ChangeCrash.tla`, `spec/HarnessEdit.tla`).

With what each performer owes, soundness of the journal becomes soundness
of the world: **no cell changes that the permit does not hold**, the
judge's own books apart (`nothing_beyond`).

Not in the Lean, and said so in its header: the judge's third word. The
judge says hold, no or ask. `ask` is the driver putting a question to the
person in front of the operation and judging again with the answer among
the cells. The laws of a yes (what it covers, when it is void) are
`Authority.lean`'s and `JudgeStamp.tla` (planned)'s. And a line has a third fate
that the rules do not have: **not known**, when the host stopped after a
start. The journal opens a line before a performer starts and closes it
after; an open line is never replayed. For an operation that cannot be
looked at afterwards (a message sent), the result after a stop is "may
have been sent", and it is not sent again.

### Complete

"One `change` reaches every permitted world" is proved (`change_complete`)
and is nearly the definition of `change`. The content of completeness is
elsewhere.

A tool is **definable** over a signature when some term over it has the
tool's effect on the world and learns what the tool learns: the tool's
answer is a function of what the term was shown. A signature is
**complete for a world** when every tool over that world is definable.
This is expressibility in Felleisen's sense [10] and simulation in
Tripunitara and Li's [11], with knowledge added.

What is proved of it:

- **A tool over finitely many cells is defined** (`tool_defined`): any
  tool that reads a finite list of cells and, from their values and
  nothing else, names writes that the permit admits, is the term "look at
  each, then one change". It ends admitted, in the world with exactly
  those writes. The store it is proved over is built in the draft
  (`store`), which also shows that the conditions asked of a signature can
  be met.
- **Its limit.** That theorem is "when nobody writes between". Beside
  others it holds where they keep the cells the tool reads and writes
  (`tool_defined_beside`), and with that premise dropped it does not
  check. Where they do not, the change is refused (`compared_beside`:
  an admitted change found every preimage where it ran) and the term is
  run again, and a retry without bound is no term. So "definable" is
  *up to a refusal by somebody else's write*.
- **A change may carry a rule.** A write whose value must be taken under
  the store's own lock (the next ordinal, the next line of a ledger, a
  splice into bytes as they then are) is not a value in the call. Such a
  write names what must hold of the value found and a function of it,
  from a closed list (a splice, a put, a delete, a move, an append), and
  the performer applies it under the lock by calling the proved function
  for it. The laws are proved of it as of a change with values
  (`rewrite_cas`, `rewrite_exact`, `rewrite_frame`, `rewrite_sound`,
  `rewrite_determined`), and a change with values is the case of an
  equality and a constant function (`changes_iff_rewrites`). The world
  after is a function of the world before and the call; it is not in the
  call. A host that updates under a lock is stronger than a term of look
  then change, and the calculus says so here.
- **A run depends on the cells it touched and no others** (`footprint`):
  from a world that agrees on every cell a line of the run declared, the
  same term is shown the same and ends the same. So **no term decides a
  question about every cell** of a store that has more cells than a run
  touches (`complete_undefinable`).
- **The conditions can be met twice**: by a store whose changes carry
  values (`store`) and by one whose changes carry rules (`rstore`).
- **It can be refuted** (`cannot_tell`): take any relation between worlds
  under which the judge says the same and whatever one world answers the
  other can answer with something shown alike that keeps the relation. A
  term run in two related worlds is shown alike, line for line. So **a
  tool whose answer differs between two related worlds is definable by no
  term, however long**: the signature lacks an observation.

Three tools that know more than the terms of a smaller signature:

| A tool that knows | What no term tells apart without it | So the signature has | Proved |
|---|---|---|---|
| that nobody wrote the file since the agent saw it | digests alone: a file with the same bytes written in between | a **view**: the digest and the write generation. The preimage of a change is a view, not a hash ([#1584](https://github.com/writfold-dev/writfold/issues/1584) has this; "compare-and-swap on SHA-256" does not) | yes, a ground case: `digest_cannot_tell_writer`, with a planted mistake |
| which call changed a file | a process's word: a file changed by the command or by another program | `change`, which names its cells before it writes | as `opaque_is_no_change` |
| that nothing else matches (`search` with `coverage=complete`) | single looks: a finite run touched finitely many cells, so two trees that differ in a file never touched are shown alike | `look` at a set of cells, with its remainder: a listing is a cell, and "complete" is of what the listing named | yes, without another writer: `complete_undefinable`. Beside another writer a file can be moved from a folder not yet listed into one already listed and is never seen; the run with a step of somebody else between two lines is now in the file ("Beside others"), this lemma on it is not, and it is argued |

The first was nearly missed by this design, and is why the measure has
content: "compare the hash" sounds complete and is not.

**The thesis.** That the world above is all an agent's work touches is not
a theorem. It is a thesis, as Church's is, and its evidence is the table of
every published tool below. A tool that cannot be defined names a store or
a kind of worker that has no row, never a missing verb.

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

These three are the premise applied, `change_complete` again, and the
fact that a function has one value. They are kept because they are the
sentences people get wrong about a shell.

A process without a box has its own row and none of these laws. The
journal holds it and the judge passed it; nothing is said of what it
touched. It is the person's own shell
(`uncontained_never_violates`, `Run.lean:319`).

## Proof obligations

### The core, in `proofs/Calculus/Term.lean`

The draft is [Term.lean](2026-12-26-harness-calculus/Term.lean): plain
Lean, core only, checked with Lean 4.35, no `sorry`. `sh check.sh lean`
runs it and [mutants.py](2026-12-26-harness-calculus/mutants.py). It has
92 theorems; many are lemmas and corollaries. The laws that carry the
weight:

| Law | Statement | Planted mistake that must break it |
|---|---|---|
| `sound` | Every operation that ran was passed by the scope and the judge in the world it ran in, and what was shown is of an answer the world gave | the driver does not ask the judge; the scope is ignored |
| `runs_bind`, `bind_runs` | **No laundering.** A composition's run is a run of the first part, then of the second on its result, each judged alone; and nothing else is in its journal | |
| `within_sound`, `within_never_refused` | A term judged within a bound asks for nothing outside it; while scope and judge pass the whole bound, nothing in it is refused or asked about again | the bound forgets the continuation |
| `plan_exact` | A term whose calls depend on nothing it is shown has an exact list, and its journal is that list | |
| `costs_sound` | A run never asks for more than the term was judged to cost | the cost of a call is not taken off |
| `resume_runs`, `shown_determines` | After any prefix of a journal, what is left is a term whose run is the rest: no operation twice, none skipped. Two runs shown alike end with the same result; the world is not fixed by what was shown | |
| `nothing_beyond` | With a judge that passes only what is held, no unheld cell changes, the judge's own books apart | a performer owes no frame; a refusal's note owes none; a refusal leaves no note |
| `apart_indep`, `swap_ran`, `commute_all` | Two operations of which neither writes what the other reads or writes, **nor what the verdict on the other reads**, are independent: same world, same answers in either order, and neither turns a pass on the other into a no. Any number of such leave the same world in every order | independence checked on one side only; **the verdict's reads left out** |
| `change_cas`, `change_exact`, `change_frame`, `change_sound`, `change_determined`, `change_complete`, `prefix_admitted` | A change found every preimage; every named cell holds its new value; no other cell moved; no unheld cell moved; the result is fixed before it is made; every permitted world is one change away; every prefix of an admitted change is admitted | no preimage; not held; a cell named twice; the old value written |
| `move_two_cells`, `move_keeps_bytes` | A move names its source and its target: it found the bytes at the one and nothing at the other, and they are not one cell. A move and a write of its source in one call name a cell twice. The target is written first, so however far a move got when it was cut off, the bytes are at one of the two names | **a move read as its target alone**; **a move that removes its source first** |
| `rewrite_cas`, `rewrite_exact`, `rewrite_frame`, `rewrite_sound`, `rewrite_determined`, `changes_iff_rewrites` | **A change that carries a rule** (append, the next ordinal, a splice): what was wanted held of every value found; every named cell holds its rule of the value found there; nothing else moved; the world after is fixed by the world before and the call. A change with values is the constant case | the rule is not applied; nothing is wanted of the value found |
| `cannot_tell`, `digest_cannot_tell_writer` | See "Complete" | **a look that shows the write generation** |
| `tool_defined`, `footprint`, `complete_undefinable` | See "Complete" | a refusal's note depends on cells it did not declare |
| `sound_beside`, `left_is_resume`, `steps_keep`, `frame_beside`, `compared_beside`, `tool_defined_beside`, `pool_projects`, `line_guarantee` | See "Beside others" | see there |
| `drives_iff_runs`, `one_op_bound`, `tool_bound` | **The machine runs the term.** A tool is a function `next` of what it was shown so far, and there is no other notion of a tool; the machine that holds no term and asks `next` does exactly a run of the term `next` unfolds to. A tool of one operation stays within any bound that holds that operation; a tool of several stays within what each of its requests is within | **what was shown is not fed to the tool** |
| `observed_never_whole`, `whole_needs_whole_view` | A digest shown after a command renews a view for a splice that names its bytes, and is never a view of the whole file | **a digest read as a whole view** |

Bold marks a mistake planted for a fault a reviewer found. Also in the
file: `progress`, `scope_narrows`, `exec_sound` and its two companions,
`some_term_iff_valid` (below) and a store of cells built to show that the
conditions asked of a signature can be met.

**Why not "the journal of some term".** The first draft's link theorem
said that every sequence of outputs of the step machine is the journal of
a run of some term. A reviewer proved that this says no more than that
each line is valid where it stands (`some_term_iff_valid`: take the term
that asks for the lines whatever it is shown). No law about a term's
shape would reach the machine through it. `drives_iff_runs` names the
term. What a valid journal does carry is `sound` and `nothing_beyond`,
which are laws of journals: so the link to the code has two parts, and
the first is cheap (see "What remains trusted").

### Beside others

Between two lines of a run the world moves: a child's line, a person's
edit, a process that ends. So the run is stated a second time
(`StepsE`), with steps of the surroundings before any line and after the
last. The surroundings are as weak as the truth: **any** step of a stated
relation, the *rely*. And the run may be cut off (an interrupt, a stop
of the host), so it ends with the term that is left. The first form is
the case of no surroundings and a term that is done (`runs_steps`,
`steps_runs`); nothing proved of it changed. This is rely and guarantee
in Jones's sense [15], and only the part that is needed.

| Law, beside others | What it needs of the surroundings | Planted mistake |
|---|---|---|
| `sound_beside`: every line that ran was passed in the world it ran in, with an answer that world gave | **nothing** | the judge is not asked |
| `left_is_resume`, `shown_fixes_left`: the term that is left is `resume` of what was shown. The journal fixes the term left; it never fixes the world | **nothing** | |
| `within_beside`: a term within a bound asks for nothing outside it, and what is left is within it | **nothing** | |
| `compared_beside`: a change that was answered "admitted" found every preimage in the world where it ran. Whatever others wrote, it wrote over no value that was not there; what others wrote makes it refused, not wrong | **nothing in the model**, where a store compares and writes in one step. Which stores do is said below; on a file that exists it is an obligation that is not met | |
| `steps_keep`: a relation between worlds that composes holds from the first world to the last, if every step of the surroundings is in it (the rely) and every line that scope and judge pass is in it (the guarantee) | that relation | |
| `frame_beside`, `nothing_beyond_beside`: a cell that no line wrote and no refusal marked is as it was | they **keep that cell** | **the law stated as if nobody else moved** |
| `cannot_tell_beside`: two related worlds are shown alike | they can do in the related world what they did in this one | **the same** |
| `tool_defined_beside`: every run of "look at each, then one change" ends admitted | they **keep the cells the tool reads and writes** | **the same** |
| `drives_steps`: the machine beside others runs the term beside others, to where it was cut off | nothing | the machine has no step for the surroundings |

**Where the compare and the write are one step.** `compared_beside`
needs no rely because in the model a store answers and writes in one
step in one world. A performer owes that step (under "What remains
trusted": nothing a performer reads moved between its compare and its
act), and not every performer can give it.

| Cells | Compare and write | So, beside another writer |
|---|---|---|
| Refs | one step: Git's ref transaction takes the old value | refused, never wrong, against anybody who moves refs through Git |
| Records | one step among writers that take Core's write lock | refused, never wrong, among Core's verbs of any session. A hand edit takes no lock and is seen at the next index |
| A file expected absent (a create, a move's target) | one step: the call that fails if the name exists | refused, never wrong, against anybody |
| A file that exists | **two steps**: the digest again, then the rename | one step against the lines of agents that one engine performs one at a time. Against a writer that takes no lock of ours (an editor, Git, a process that a sibling's `run` started) a write between the two is written over and not seen: `spec/HarnessEdit.tla` shows it (probe `WindowLoss`), and `ChangeCrash.tla` (planned) does not model it. The law is not claimed there; "What a store owes" says what can be had in its place |

**Who meets a rely.** A law with a rely is worth what holds the others
to it. For each kind of cell, who else writes it, and what holds them:

| Cells | Who else writes them | What holds them to the rely |
|---|---|---|
| The judge's books of a session (answers, the allowance, the ledger, stamps) | the agents of that session | the engine performs the lines of a session's agents one at a time, and another session has books of its own. Owed by the engine, and named here so that an event loop keeps it |
| The files of an agent's tree, where a child has a tree of its own | the child and its processes | the child's scope, and the box of each process (a premise that is tested and not proved, as in `exec_sound`). The frame holds: `others_keep` |
| The files of a tree that parent and child share: the default, a scope below the starter's in one work tree | the child and its processes | nothing. No file of that tree has the frame for the parent while the child runs. What the parent has is the compare: its change is refused, with the window above where a process wrote |
| Files, from outside the session | another session, a person, an editor, Git | nothing. No frame is claimed |
| Refs | another session, a person with Git | nothing, and the ref transaction compares |
| Records | another session's verbs of Core; a hand edit | Core's lock for the first, nothing for the second |

**Several agents.** A pool (`Pool`) is who has which term left, and the
world. One step is the world moving by itself, an agent appearing, or
one line of one agent, judged in the world as it then is and labelled
with the agent. `pool_projects`: seen from one agent, a pool is a run
beside others, whose surroundings are the world's moves and the lines of
everybody else. So each law of the table holds of every agent in every
interleaving, with the others as its rely. `line_guarantee` says what a
line gives the others: it changes only cells that an operation of its
scope writes, or that a refusal marks. Together (`others_keep`): a child
whose scope writes nothing of its parent's leaves the parent's cells as
they were, whatever the order of their lines. That is a sentence about
children in a tree of their own. A child in its starter's tree, which is
the default, may write what the parent reads, and the parent then has
"refused" from the compare and no frame. The laws of the tree of
agents and of their queues (a child's scope is below its starter's, a
handle ends once and is told once, a queue grows at its tail) are built
on this pool in the study of agents, as relations given to `steps_keep`;
they are not proved a second time here.

Three limits of the pool, in words:

- **A line is one step, so no two lines overlap.** That is true of a
  look and of a change. It is not true of a process: `exec` is one step
  in section 4 of the file, and in truth its writes fall between the
  lines of its siblings. Beside others a process is a start, then moves
  of the world under its box (for everybody else a rely: what is outside
  the box is kept), then an answer at its end.
- **Judge and performer are one step for each agent.** Between the
  agents of one tree the study of agents has the bridge for one class of
  verdict: a verdict that asks only cells that no scope writes and no
  refusal marks is the same after any run of the pool (`verdict_fixed`
  in its `OnPool.lean`,
  [agents and messages](https://github.com/writfold-dev/writfold/pull/1831)).
  Every other verdict needs the stamp.
- **`born` has no cause here.** The study of agents ties it to a passed
  start of its owner. And `pool_projects` speaks of an agent that has a
  term when the stretch begins: an agent born in the middle has no
  projection without a lemma that cuts a pool's run at its birth. The
  study of agents has that lemma on this pool (`born_projects` in its
  `OnPool.lean`); it is not in this file.

What still has no surroundings: the diamond (`swap_ran`); `footprint`
with its consequence; fuel (`costs_sound`); the list shown beforehand
(`plan_exact`, of which a run that is cut off has a prefix); and
`exec_sound`. Fuel and the list speak of the journal alone and would go
through as `within_beside` does; they are not stated. `exec_sound`
matters more, because a process is the main other writer and is one
step there. And judge and performer are one step here too.

Open, and in the file's header: grades as one ordered monoid (sets and
numbers are proved, each by itself); the verbs on what was started
(their laws are the study of agents'); journals of more than two
independent calls in any order (`commute_all` is about worlds; the
statement for n calls, with each call's identity and the journal as a
permutation, was written in review and is not yet proved); the diamond
beside others; that complete coverage beside another writer is not
definable (the run now exists, the lemma does not); the third fate of a
line.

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
| A batch: one with too many calls is refused whole, never cut; results are released in call order | `batch_refused_whole`, `batch_bounded`, `release_in_call_order` | `proofs/Calculus/Batch.lean:306`, `:462`, `:510` |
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

| Model | Says | Planted mistakes, each violating what is named |
|---|---|---|
| [ChangeCrash.tla](2026-12-26-harness-calculus/ChangeCrash.tla) (planned) | A change of three cells with another program writing (its own value, the very value the change would write, or a commit on top) and the host stopping. The journal holds it before the first write; a cell is only ever old or new; what is written is a prefix. A store with an atomic commit is whole at every moment, and its commit and the journal's closing line are two steps with a stop between. **After a stop the next start writes nothing**: it looks, and says what the cells hold | `NoIntent` (`LoggedFirst`), `NoRecheck` (`NeverOver`), `InPlace` (`NoThird`), `NoLook`, **`Redecide`**, **`TipOnly`** (`ToldTrue`), **`FinishForward`** (`NeverLate`) |
| [ExchangeWindow.tla](2026-12-26-harness-calculus/ExchangeWindow.tla) (planned) | One edit of a file that exists, beside a writer that takes no lock: it replaces the file or writes it in place. The new file is put in place by an exchange and the file that came back is compared; if it is not the preimage the two are exchanged back and the call is refused. The performer removes nothing another writer wrote, and after a refusal the new file is not under the name. A proposal ([#1832](https://github.com/writfold-dev/writfold/issues/1832)), not the design | none; three probes |
| [JudgeStamp.tla](2026-12-26-harness-calculus/JudgeStamp.tla) (planned) | What a verdict read moves between the pass and the start. The performer starts only if it is as it was, else the call is judged again and started in one step. A person's yes is void only when what they were shown moved or they took it back. Siblings that never rest cannot hold a call for ever (a liveness property, with fairness, where what is shown moves finitely often) | `NoCompare`, `SilentMove`, **`BackIgnored`** (`StartedAsJudged`), **`OneStamp`** (`NoSecondBox`), **`Requeue`** (`Starts`) |

Probes, each showing what is not promised: `Torn` (a file tree is no
transaction), `Happened` (a look after a stop says what stands, not what
happened: a commit made and reset away cannot be told from one never
made), `Revoked` (a no after a start ends nothing), `Restless` (while
what the person is shown keeps moving, the call is asked again and does
not start), `Rename` (today's last step: a write between the compare and
the rename is removed), `LateWriter` (a writer that holds the file open
and writes after the exchange loses its write), `Flicker` (a call that
ends refused had its bytes under the name for a while).

The models corrected the design three times. The first run of the first
draft showed that after a stop the host knows of a cell only what it
holds, so a result names the cells that hold the new value and never "the
cells I wrote". The review showed that the first model moved a ref and
closed the journal in one step; split, a moved tip was read as "refused"
though the commit had been made (`Redecide`). And the first stamp was one
counter for everything a judge could read, so a sibling's line in the
ledger threw a person's yes away (`OneStamp`).

### Kernels, and what stays tested

| Kernel | In | Becomes |
|---|---|---|
| The driver's step | `crates/writfold-core/src/native/turn.rs` | it asks a tool's `next`, judges, dispatches, feeds what was shown; linked by `drives_iff_runs` |
| `change::admit` | `crates/writfold-core/src/native/change.rs`, new | held, view or preimage, no cell twice; the prefix; what stands after a stop; three stores |
| The stamp | `crates/writfold-core/src/native/authority.rs` | a verdict names what it read, by kind |
| What may run together | `crates/writfold-core/src/native/batch.rs` | independence over declared cells, the verdict's among them |

Tested and not proved: each performer's frame (it writes only what it
declared: the sandbox for a process, a table test and a property test for
the others), that a performer's compare and its write are not parted by
its own doing, each tool's `next` (it is plain Rust, pure and total; for
safety it need not be trusted, see "Design"), the journal's bytes, Git's
own behaviour. Referent, universe and site are those of the
[one authority RFC](2026-12-24-one-authority.md): the operation's declared
cells are its universe, and a cell the host cannot classify is judged at
its strictest place.

## The basis

### Two sorts, four acts

| Sort | Act | Its law, for every row | Rows today (a performer each) |
|---|---|---|---|
| Cells | **look** | the answer carries its digest and its remainder; a gap stays a gap; a derived value is no witness | files; a revision; records; a child's journal |
| Cells | **change** | compare, swap, frame, exact; the decision before the first write | files; refs; records |
| Workers | **start** | judged before it starts; started once; its result released once | a process in a box (`exec`); a check (`judge`); a child (`spawn`) |
| Workers | **tell** | the bytes are fixed before they are judged; told once | the person, who answers (`ask`); the outside, which may answer (`emit`, `web`); a child (`mail`) |
| Workers | **wait**, **stop** | on what was started; a stop is bounded | arrive with tasks ([#989](https://github.com/writfold-dev/writfold/issues/989)) |

Seven performers do all of today's IO: `look`, `change`, `exec`, `judge`,
`spawn`, `ask`, `emit`. A row is added when a store or a kind of worker
has obligations of its own, and what a row adds is exactly that: what its
performer owes. The laws of the acts do not change with it.

What each worker row owes, beside the law of its act:

| Row | Owes | Without the row |
|---|---|---|
| A process in a box | it changes no cell outside its box, for its whole run, children included (the sandbox: tested, not proved). It witnesses nothing | no program of the project runs |
| A process without a box | nothing. The journal holds it; the person let it out | |
| A check | as a process; and the host writes the receipt | see below |
| A child | its statements are the parent's with narrowing appended; every operation of its own is judged; fuel is shared and given back once | a process is not a principal: its calls are not judged |
| The person | one answer, to the question shown; nobody present never asks | nothing else widens |
| The outside | the bytes are those shown before the yes; once; never taken back; after a stop "may have been sent" | a command with the network can send, but what it sent is not known |

**Why `judge` is a performer and not a definition.** A check is "start a
process, then write a record of what it found". With an author on every
request ([who said it](https://github.com/writfold-dev/writfold/pull/1716))
that is two operations, and a receipt written by a model counts for
nothing ([#1714](https://github.com/writfold-dev/writfold/issues/1714)) by
a law of the judge about authors. But a definition is untrusted, and the
receipt's author must not be. The rule, once for all of its kind: **a
performer may write the host's own records of what it did (the journal's
line, a view, a ledger line, a receipt, where something was sent), and no
tool may.**

**Why the outside is told and not changed.** The other side offers no
preimage to compare and nothing to restore. That is the one line between
what can be undone and what cannot, and it is drawn by the row, not by the
tool. A page fetched is the same row: it sends bytes the model chose (the
address) and takes an answer. Whether a route may be repeated (a fetch) or
not (a post) is what the operator declares of it.

**Why not the proposal's seven.** `patch`, `vcs` and the `kb` writes are
`change` on three rows, one law proved once. `control` was three acts.
The check was hidden in `kb`. Counting names is the game this RFC ends.

### What a store owes

`change` is one law. Its performers differ, and the law says what each
owes, so that nobody reads "transaction" into files.

| Store | Its performer owes | After the host stopped in the middle |
|---|---|---|
| Refs | **the whole**: every ref of the change moves or none (Git's ref transaction). The commit is built first without a ref (`commit-tree`), its name is written in the journal's line, and only then the ref moves; the closing line is a step after that | the change stands when the planned commit is the tip **or an ancestor of the tip** (another program committed on top). A reflog may be off or expired and is no evidence |
| Records | **each record whole** (a reader, or a process stopped at any step, sees a file's old bytes or its new bytes), and **a plan of several files as a prefix**: Core publishes the files of one plan one after another. A value taken under the lock is a rule in the call, not a value | the files before the stop are there and the others are not. No later verb finishes another verb's plan |
| Files | **a prefix**: the decision first (every preimage stands), the change journaled before the first write (digests, no bytes), each file replaced by rename where its preimage still stands, in the order named. Where the preimage is "absent" (a create, a move's target) the write is by a call that fails if the name exists (a link, or a rename that does not replace), never by compare and then rename. A move writes its target first. A file found not as decided ends the change | each file holds the new value or it does not; the bytes say which, and never who wrote them |
| A checked-out branch (a ref, the index and files, by one Git operation) | **neither**. Git checks once, writes files, then moves the ref. Refused beforehand if a changed file is in the way | files may be moved under the old ref; the look names them |

**After a stop the next start writes nothing.** It reads the journal's
open line, looks, and says what stands: "holds the new value" for a file,
"stands" for a ref, never "written" and never "refused". Finishing is a
new change, asked for and judged as any other, because nobody judged the
rest in the state the host wakes in: another branch, a stricter mode, a
no, days later. While the host lives it goes forward; that is one judged
operation still running.

Two things are not finishing, and are allowed. A file found to hold the
new value gets the view the call would have given it: the agent wrote
those bytes, and the digest says they stand. And a later KB verb may
commit records that an earlier, judged verb had already written, under
the KB's own switch; the commit's message says that they are a part of an
unfinished write, and a reader of such a plan must see it as a part and
not as the whole ([many writers, one KB](https://github.com/writfold-dev/writfold/pull/1785)).
That is recording what stands. No new content is written by anybody.

**A file that exists, beside a writer without a lock.** Between the
digest and the rename such a writer can write, and the rename removes
what it wrote. No second compare closes this, and no file system has a
compare-and-rename. Linux has an exchange (`renameat2` with
`RENAME_EXCHANGE`): the new file takes the name and whatever stood there
comes back in the same step. So the performer can compare what it
*removed*, and not what it saw a moment before. If the file that came
back is the preimage, the change is written. If not, somebody wrote in
between: the two are exchanged back, the change is refused as if the
compare had caught it, and nothing of theirs is lost. This is proposed
([#1832](https://github.com/writfold-dev/writfold/issues/1832)) and
checked in a small model
([ExchangeWindow.tla](2026-12-26-harness-calculus/ExchangeWindow.tla) (planned),
bounded). It turns "written over" into "found and kept", and it is not
the one step of the law. Between the two exchanges the new bytes are
under the name, and a reader sees bytes of a change that is then refused
(probe `Flicker`). A writer that holds the file open and writes later
writes into the file that came back, and loses its write exactly as
today (probe `LateWriter`); only a lock that the other writer takes
closes that. And a file system without the exchange refuses it (9p, NFS
and most file systems in user space do; ext4, XFS, Btrfs and tmpfs have
it; macOS has the same step on APFS): there the performer does today's
rename and its result says that the window was open.

`prefix_admitted` is why a prefix is acceptable: it is itself a change
that the same permit admits and that a smaller call would have made. A
change of one file is whole on every store and costs what an edit costs
today.

### What was asked: is anything missing?

| Asked about | Answer |
|---|---|
| Time and waiting | `wait` on what was started, with an end. A timer is `wait` on the empty set with a deadline; nothing new. Time enters as an answer of the world, never read inside a step. That something *eventually* happens is not a safety property and stays in TLA+ |
| Cancel | `stop`. A no that arrives after a start ends nothing by itself (`JudgeStamp`, the probe) |
| Memory across a cut of the context | Cells of the records store (a checkpoint, a plan's position) and `look`. A cut changes no view ([#1584](https://github.com/writfold-dev/writfold/issues/1584)). A run resumed on **another machine** holds no view at all: its journal names worlds that are not there |
| Asking a person | `ask` |
| Pictures | A value that `look` returns, not an operation ([pictures as content](2026-12-26-pictures-as-content.md)) |
| Secrets | **Not solved, and said so.** A secret is a cell whose value must not reach the model. The host can use one without showing it (a provider key, a route's server). A process that holds one can print it; only a box without the secret prevents that |
| Undo | A change that kept its preimage is undone by a change (compare-and-swap again, so an undo over somebody else's later write is refused). A process's writes are undone only if its box was a tree of its own. What was told is never undone. An undo of a change that was cut off takes back the files that hold the new value, which are the ones its report named |

## Every published tool, in four acts

The test of the thesis. A tool that cannot be placed is a gap, and the gap
is named as a store or a kind of worker with no row.

### Writfold today

| Tool | Is |
|---|---|
| `read` | `look` at a file, or at `agent:N` |
| `search` | `look` at a set of files, with its remainder |
| `web` | `tell` the outside an address, and take its answer. A redirect to another origin is named and not followed where the mode asks; in open it is followed, each hop a `tell` of its own that is claimed before it is made, five at most. With a store attached the page is then filed: a `change` of records |
| `skill` | `look` at a declared skill; the ledger line is the performer's |
| `edit` (`before`/`after`, `edits`, `create`) | `change` of one file: a splice, or a create over absence |
| `commit` | `look` at what the named paths hold against the tip (the plan, journaled with the call), then `change` of a ref: the tip moves to a commit of exactly those files |
| `worktree` | `change` of refs (a new branch) and of a tree (a new folder) |
| `adopt` | `change` of the parent's files, each preimage the base, each value the child's |
| `run` | `exec`; with `outside: true`, a process without a box |
| `kb` (13 reading verbs) | `look` at records |
| `kb stale`, `kb check` | `look`, and `judge` for each held checker (Core starts them) |
| `kb gate run` | `judge` |
| `deliver` | `judge` of a candidate that exists. It prepares none: preparing is a `change` of records and is [#1713](https://github.com/writfold-dev/writfold/issues/1713)'s |
| `kb plan`, `kb checkpoint` | `change` of records |
| `publish` | `emit`: `tell` the outside the candidate's bytes; where it went is the performer's record |
| `report` | `change` of a record on this machine; sending it is the person's |
| `spawn` | `spawn` |
| `mail` | `tell` a child or the parent |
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
the four acts and today's rows, with what Writfold's stores and addresses
are once the three RFCs beside this one are built.

| Tool | Harness | Is | Definable |
|---|---|---|---|
| Read, read | all four | `look` at a file | yes |
| Glob, Grep, glob, grep, find, ls | Claude Code, opencode, pi | `look` at a set of files | yes |
| Edit, edit | Claude Code, opencode, pi | `change`: a splice | yes |
| Write, write | Claude Code, opencode, pi | `change`: a whole file over a view or over absence | yes, with "put" |
| `apply_patch`, `patch` | Codex, opencode | `change` of several files: add, update, move, delete | yes, as a prefix on a file tree: neither of them is a transaction either |
| NotebookEdit | Claude Code | `change`: a splice of a JSON file | yes |
| Bash, shell, bash | all four | `exec`, in whatever box the harness has; with none, a process without a box | yes |
| Bash in the background, Monitor, `write_stdin` | Claude Code, Codex | `exec` with `wait`, `stop`, `tell` | with tasks; **`tell` to a process has no row** today |
| TaskStop | Claude Code | `stop` | with tasks |
| Agent, subagent, Workflow | Claude Code, opencode | `spawn`, and a term of spawns | yes |
| SendMessage, ListAgents | Claude Code | `tell`; `look` at the agents | yes within one session; **a second session has no row**: another principal's world |
| AskUserQuestion, question | Claude Code, opencode | `ask` | yes |
| EnterPlanMode, ExitPlanMode | Claude Code | a scope: the term runs under a bound that holds no change, then `ask` | yes, as a scope |
| TodoWrite, TaskCreate and its kin, `update_plan` | Claude Code, Codex | `change` of records of the session | yes |
| EnterWorktree, ExitWorktree, `worktree_*` | Claude Code, opencode | `change` of refs and a tree; removing one is a gap in the surface | yes |
| WebFetch, webfetch | Claude Code, opencode | `tell` the outside an address, with an answer | yes |
| WebSearch, websearch, `web_search` | Claude Code, opencode, Codex | `tell` the outside a query, with an answer | the row exists; the route does not. Definable where the operator names a search service |
| MCP tools, resources and events | Claude Code, opencode, Codex | `tell` an outside service the model's own arguments, with an answer | the row exists; routes do not, but for publishing a candidate's bytes. A call that changes the other side is judged as sending, once |
| LSP | Claude Code | `tell` and `wait` on a long-lived process | **no row**: `tell` to a process |
| Skill, skill | Claude Code, opencode | `look` at a skill | yes |
| `view_image`, `generate_image` | Codex, opencode | `look` returning a picture; a process that makes one | yes, with pictures as content |
| browser, computer use | opencode, Claude Code | a device that is looked at and acted on | **no row: a device**. No box, no preimage; reachable only by a process without a box |
| CronCreate, ScheduleWakeup, RemoteTrigger | Claude Code | a timer that starts a term later, here or in a cloud | here: `wait` and a wake ([#989](https://github.com/writfold-dev/writfold/issues/989)). **A cloud has no row, and is more than a row: another machine** |
| PushNotification, SendUserFile, Artifact, CodeHost | Claude Code | `emit` | yes, through a route the operator named |
| REPL, `execute` | Claude Code, opencode | a term written as a program | a term; see [terms before a guest](2026-12-26-terms-before-a-guest.md) |

Read as a whole: nothing in four tool lists needs a fifth act. What is
missing are rows:

- **`tell` to a process** (a language server, a terminal program). A row,
  with tasks.
- **Routes to the outside that answer** (a search service, an MCP
  server). The row exists (`web`, `publish`); what is missing is the
  operator naming the route, and for a call that changes the other side
  the rule of sending: fixed bytes, once.
- **A device** (a browser, a desktop). A row with almost no law: no box
  and no preimage, so neither `exec_sound` nor compare-and-swap speaks of
  it. The journal and the judge remain.
- **Another machine or session.** Not a row: see "Ten futures".

## Design

### A tool is a function, the driver acts

Today a tool declares its effects, is handed what was held, and does its
own IO (`crates/writfold-harness/src/tool.rs`, `Tool::run`). Its claims
are checked as it makes them. That is a monitor around code that could do
otherwise.

Decided here:

- **A tool is a pure, total function**
  `next(call, state, shown so far) -> one operation | done(result)`.
  It holds no file handle, starts no process and opens no socket.
  `xtask quality` refuses a tool module that names `std::fs`,
  `std::process` or `std::net`, by the table of owners of the
  [one owner per concept RFC](2026-12-26-one-owner-per-concept.md).
  `state` is what the engine already holds and journals: views, what a
  child changed, kept preimages.
- **For nearly every tool `shown so far` is empty**: the call is one
  operation, and the result is a function of what that operation showed.
  Then what the tool declares *is* the operation, and "a tool cannot
  leave what it declared" is true by construction and needs no check as
  it runs
  (`one_op_bound`).
- **The term exists in Lean only.** It is the unfolding of `next`. The
  machine holds what the tool was shown and asks `next` again; it stores
  no function, so it is first-order Rust and passes the extraction, which
  refuses a closure kept in a value and so refuses a term as data.
  `drives_iff_runs` is the link at the level of the model: what this
  machine does is exactly a run of the unfolded term.
- **Performers do the IO**, one per row, in one module each. A performer
  takes a token that only the step's dispatch makes, as `Permit` is made
  today. The driver is the only caller.
- Because `sound` holds of every term, a tool's `next` need not be proved
  or trusted for safety. What depends on it is only whether the tool does
  what its name says.

So a proved kernel that nobody calls cannot occur for the calculus: the
driver is the kernel, and there is no other way to act. Where a tool is
moved, the old path is deleted in the same change.

This shape was proposed in review as a shortcut, and it is taken. It was
then tried against every tool of today's and the proposed surface, to
find the one that breaks it:

| Tool | Operations | Does it break "one operation"? |
|---|---|---|
| `read`, `search` (one page a call; the cursor is in the call), `skill`, `kb` reads | one `look` | no. What a look computes (a pattern matched, ignored files left out, a walk cut at a deadline) changes what is shown and nothing else; the accounting of what was not seen is proved |
| `edit` in every form, `worktree` make, undo | one `change` | no; the value is computed inside the performer (below) |
| `commit` | a `look` (which files the named paths hold, where each lies), then one `change` of a ref with exactly those cells | **two**: the cells of a commit of a folder are known only after the look. Today that look is the host's plan, journaled with the call |
| `merge` from a child, taking a command's own tree | one `change` whose cells come from `state`: what the child or the command changed is recorded when it ends | no |
| `merge` of a branch | one `change`; Git finds the conflicts and refuses | no; Git is the performer |
| `run`, `kb gate run`, `deliver`, `kb check`, `ask`, `mail`, `publish` | one `start` or one `tell` | no. `kb check` starts a process per held checker inside Core's `judge`: which checkers, Core decides from the gates' definitions, by its own laws |
| `web` | a `tell`; in open, a `tell` more for each redirect to another origin, five at most; with a store attached, a `change` of records to file the page | **up to seven, bounded**: each hop is shown to `next` and asked for as an operation of its own, which is how it is claimed today |
| `spawn` with a tree of its own | a `change` (a branch and a folder that are absent), then `spawn` | **two, in a fixed order**: a list known before either runs. `next` asks for the second after the first was shown |
| `run` with a tree of its own | `exec`; taking the result is a second call by the model | it would break it if taking were automatic: the cells written are known only when the command has ended. As two calls the second is judged with its exact cells, and a person sees the diff first |

So nothing breaks it, and three tools need more than one operation
(`spawn` with a tree, `commit`, `web`). A reviewer found the last two in
the code; the first draft of this table had them as one. `next` takes
what was shown so far for that reason; such a tool declares a bound and
is held to it as it runs (`tool_bound`, `within_sound`). A refusal ends
a tool: after a no it is done.

**What "one operation" hides in a performer.** Work moved from a tool
into trusted code is no gain. The rule: *a performer decides nothing
about what is written or who may*. Whatever of that is decided or
computed is a proved pure function that the performer calls between two
acts of IO, with data from the call, or it belongs to a component with
laws of its own (Core, Git), which is then named in the last column. A
performer of `look` may compute what it shows.

| Performer | IO it does | What it calls to decide or compute | Trusted beyond the IO |
|---|---|---|---|
| `look`, files | read bytes; walk a folder with what was skipped | digest; the accounting of what was seen and what is left (`Cover`, `Extent`, `Listing`) | |
| `change`, files | read, write beside, sync, compare, rename; a hard link to the old file | `change::admit`; the rule of the call applied to the bytes (`splice::apply_all`) | |
| `change`, refs | start Git with hooks and filters inert: `commit-tree`, then `update-ref` with the old tip | `change::admit` for the tip | **Git**: building a commit from named files, finding a merge's conflicts. Which files a path names is a `look` before it, not the performer's |
| `change`, records | Core's writer under its lock | Core's own kernels | **Core's planners**: which records a verb writes, their ids and the time are decided in Core from its index and files before the lock is taken. They are Core's, with Core's laws and tests, and not proved here |
| `exec` | start the sandbox; the inventory before and after | what changed, from two inventories | **the sandbox** |
| `judge` | Core's gate run: the checker in a box | the receipt's binding (`KbWriteGated`) | Core's gate run, which has its own laws: it reads the gates' definitions and decides which checkers start |
| `spawn` | another driver | attenuation, the share of fuel | |
| `ask`, `emit` | the box on the screen; a route's send, with the mark "sending" written first where every session's judge reads it | what is shown is what is sent (`Report`, `Route`); where a name or address may be reached | the route's program; name resolution |

Each performer has a size budget in the table of owners, and a boundaries
check that it calls only the kernels listed for it.

### What remains trusted

By name: the performers above, the sandbox, Git, Core's planners, a
route's program, name resolution; the engine's obedience to the step's
output, held by the dispatch token, which is used once; that a tool's
`next` is the function the machine asks (one call site); the translation
and Lean's kernel.

The link to the extracted step has two parts, and it is the first work
after acceptance:

1. **Every trace of `turn::step` is a valid journal** (`Valid`). That
   alone carries `sound` and `nothing_beyond` to the code, because they
   are laws of journals and of no term (`valid_is_some_run`).
   `dispatch_needs_pass` in `Turn.lean` is half of it.
2. **Every trace is a prefix of what `Drives` does for the tool's
   `next`.** That carries the laws about a term's shape: the bound, the
   exact list, the cost, resume. A prefix and not the whole, because an
   interrupt or a deadline ends a call after its IO and before the tool
   is shown anything.

Its hypotheses, named so that code and models owe them:

- the verdict at a start is the judge's for that state (the stamp);
- nothing a performer reads moved between its compare and its act;
- each dispatch starts at most one performer, and the performer does what
  the signature says of the operation: its answer is one the world can
  give, its effect is `apply` of it, within the declared cells;
- `state` is taken once, when the call starts; a tool of several
  operations is shown results and never a newer `state`;
- between two operations of one tool others may write: the tool's second
  operation carries its own preimages (it is a `change`), so their write
  makes it refused, and never wrong where the store compares and writes
  in one step (`compared_beside`; which stores do is under "Beside
  others");
- what the engine records after a tool ran (the ledger line, the view) is
  part of the operation's effect, not a second write.

With tools of one operation part 2 is a step of the machine as it is
today plus the feeding of one result, and not the simulation of a
coroutine that the first draft called the costly part.

### The judge and the state it read

The judge reads the world, and the world moves between a pass and a
start: an answer is taken back, a policy file changes, a sibling spends
from a shared allowance. Today the engine judges authority once more at
the start (`Engine::at_start`, called from
`crates/writfold-harness/src/drive.rs`) and fails the call if the answer
changed; it does not ask Core's site again.

- **A verdict carries the identity of what it read**, not of everything a
  verdict could read. A sibling's line in the ledger that this verdict
  did not read moves nothing here.
- **The performer starts only while what the verdict read is as it was.**
  Otherwise the call is judged again, not refused.
- **A person's yes is for what they were shown**: the call and the cells
  it names as they stood. It is void only when that moved. A rule that
  moved and still asks does not ask again.
- **A yes taken back before the start is gone**: the call is asked
  again. The program does the same.
- **Judging again and starting are one step**, under the lock that guards
  the engine's statements. So a sibling that keeps moving something this
  verdict reads cannot hold the call for ever. The lock covers what the
  engine holds; it holds no file still. For a file or a record the
  verdict read, the start *is* the compare: a move after it and before
  the performer's first act is a move after the start.
- **What is not promised**: that a call starts while what the person is
  shown keeps moving. A sibling that keeps writing a cell the call names
  has the person asked again each time (the probe `Restless`). The other
  choice starts on a yes for something else.
- Promised is soundness at the start. A no after the start ends nothing;
  `stop` does.

What is compared, by kind of thing a verdict reads:

| Kind | Compared at the start | Cost | Not covered |
|---|---|---|---|
| The engine's statements, answers, mode, allowance | a generation number per thing read | a few comparisons of numbers | |
| A policy or settings file statements were read from | size, time and inode as taken when it was read; the digest if they differ | a `stat` per file the verdict read | a write that keeps all three |
| Core's site decision (a requirement's standing, a record) | size, times and inode of exactly the files and folders the decision read (the matched rules, the session's ledger where a `saw:` or a freshness was evaluated, the run's pointer and plan, the index), returned with the decision; Core has this already for its index (`index/stat.rs`) | one `stat` for each file and folder the decision read, two to six for a rule; nothing on Core's write path | a write that keeps size, both times and inode |
| A decision of Core whose scope is every record (the vocabulary gate) | the KB's generation: one number that every writer bumps under the write lock and that stands for all records and their listings ([rules over records](https://github.com/writfold-dev/writfold/pull/1766) defines it), with the metadata of the receipt and of the vocabulary's files | one read of the generation in place of a `stat` for each record | a hand edit of a record outside Core, until the next index |
| What the person was shown | the views of the cells the call names | already taken by the performer's own compare | |

A batch with a compare at each start is a prefix in start order: call 1
runs, call 2 is judged again and may ask.

`JudgeStamp.tla` (planned) is this, with five ways to get it wrong and two probes
of what is not promised. A reviewer showed that the first form of the
Core row, one generation for the whole KB, repeated inside Core the
fault of one stamp for everything, and missed a hand edit; the row above
is the reviewer's.

### What may run together

Two calls may run in either order when their effects commute, each may
be answered after the other as before it, and **neither moves the verdict
on the other** (`Indep`, `swap_ran`). The first draft proved the diamond
under a premise that no operation changes any verdict. Our judge reads a
ledger, one-time answers and an allowance, so that premise was false of
it: an edit of one file and a read of another are apart as files, and the
edit can still unmeet a requirement the read's verdict depends on.

One sufficient case is proved, and it is the one decided before either
call answers:

- **Apart** (`apart_indep`): neither writes what the other reads or
  writes, nor what the verdict on the other reads.

The ledger is cells too, **one for each thing a line is about**: what was
read of one file (a chain of ranges, which Core reads in order), whether
the checkpoint is fresh. Two looks at two files write two cells and are
apart. Two reads of one file write one cell and run in the order
written. A change writes the freshness cell, which a rule may read as
absent. The first revision of this text had a second case, "both only
add to a set that the judge reads without regard to order"; a reviewer
refuted it three ways (a rule that reads absence; ranges read in order;
and equality of verdicts fails even where a look *gives* what a later
call needed), and it is withdrawn. What is true of it is kept in the
definition: independence asks only that a pass stays a pass, so a look
that makes a later call pass is independent of it. Fuel is reserved at
admission, as `Budget.lean` does, so that no call's verdict reads what a
sibling spends. The ledger's room is reserved at admission in the same
way: were its size one cell that every line writes, no two calls could
ever run together.

| Together with | `look` | `change` | `exec`, tree read-only | `exec` that may write | `judge` | `spawn` | `ask`, `emit` |
|---|---|---|---|---|---|---|---|
| `look` | yes | if it reads none of the change's cells, and no rule on the look reads what the change unmeets | yes | no | yes | yes | in order |
| `change` | | if no cell is shared | not known what the command needs, so no | no | no | own tree: yes | in order |
| `exec`, tree read-only | | | yes | no | yes | yes | in order |
| `exec` that may write | | | | no | no | own tree: yes | in order |

A command that may write declares its whole box, so it runs alone against
anything in that tree. That is the price of opacity, and a reason to give
a command a tree of its own. What is never reordered: `ask` and `emit`,
which a person sees.

"In either order" is not yet "at the same time". Operations take time,
and the step from one to the other needs each performer to touch only its
declared cells **for its whole run**: for a process that is its box held
throughout, children included. It is a premise, stated with the frame.

`commute_all` extends the diamond to any number of calls for the world.
For journals each answer must also be one the world gives after the
others, along the same induction; that is open.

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
| A clock | E | An answer of the world, sampled at the edge and never read inside a step. That something happens *in time* is liveness and is not the core's |
| Answers by chance (a sampled model, a flaky test) | E for every law here | Every law holds for all answers. A law about expectation would be a true change |
| Money | C | `Costs` over numbers that add; a price is a `cost` |
| A store with other consistency (a database, a tracker) | C | `change` where the store compares, `tell` where it does not |
| A process that is spoken to | C | `tell` to a process; the laws of what was started |
| Agents that speak to each other as peers | E for safety, T for protocol | Each message is judged. That a conversation ends or never deadlocks is what session types give [12]; not taken, and modelled per protocol in TLA+ as today |
| Undo, speculation, "all of it or none" | E | A scope with a tree of its own, then one `change` against the base |
| Where a value may flow, coarsely (after a page was read, sending asks) | **C and one theorem to prove** | A mark per agent that only rises: a class on each answer, a child's report carries the child's mark, a cut of the context does not lower it. "After this agent was shown something of class X, a `tell` to the outside asks" is a property of one trace and sound for any client, because the client is assumed to mix everything it was shown: `cannot_tell` up to the first such answer, `sound` after it |
| Where a value may flow, finely (this result does not depend on that page) | **T, and not promised** | A term is a closure: the driver cannot see that a later operation does not depend on an answer, except where `Plan` holds. Not a property of one trace [9] |
| Another machine (a remote runner, a session in a cloud, a run resumed elsewhere) | **T for two laws** | The outcome of a request is often not known (the third fate of a line). What a verdict read cannot be compared at a start on the other side, so soundness at the start becomes soundness within a lease. The other machine needs a performer and a judge of its own. The quiet form is already wanted: a run resumed on another machine holds no view |
| A device with no preimage (a desktop) | **T for two laws** | No box and no compare. `sound` and the journal hold; `exec_sound` and compare-and-swap do not apply |

Of twelve, eight are rows or nothing. The first draft had "another
machine" as a row; a reviewer showed it is not. What is a true change is
said, and the calculus does not grow to hide it.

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
  Taken: the run beside others, with the surroundings as any step of a
  stated relation and each law naming the relation it needs; laws are
  stated of the journal, not of the state alone; every change compares.
  Not taken: a program logic with rely and guarantee in every triple.
  Four of the laws need no rely, and the rest need one sentence each.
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
| Judge one call | `effects()` once, `decide`, the site; authority once more at the start | the same; at the start a comparison of a few numbers, a `stat` for each policy file the verdict read, one small read for Core's generation where the site was consulted | |
| A tool's operation | the call is judged, the tool's own steps are held against its permit | one judgment for a tool of one operation: the call is the operation | |
| `change` of one file | read, digest, temporary file, sync, digest again, rename | the same six, and one hard link where undo is kept; no journal line beforehand | |
| `change` of n files | n calls: n requests to the model, or one command | one call: n times the above and two journal lines of digests, no bytes | n - 1 requests |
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

- `sh check.sh lean` in the proofs image: `Term.lean` checks (92
  theorems, 29 ground cases, no `sorry`); 28 of 28 planted mistakes are
  refused, 20 of them at a ground case too.
- `sh check.sh tlc`: the three models hold in their configurations (586
  and 524 distinct states; 722, with a liveness property; 447), ten
  planted mistakes violate what they name, seven probes show what is not
  promised. Bounded checks.
- The table of published tools: nothing needs a fifth act; the missing
  rows are named.
- Accepted when `Term.lean` is in `proofs/Calculus` with its mutants in
  the gate, the first tool (`edit`) is a function behind the driver with
  its old path deleted, and the counted-work tests of the rows it touches
  hold.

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
   signature with stated conditions. No handlers, no types on the client.
2. **Two sorts and four acts, with rows.** Default: yes. `judge` stays a
   performer of its own: a receipt's author must not be a definition.
3. **A tool is a pure function, and performers do the IO.** Default: yes,
   one tool at a time, starting after dev.91.8. It makes #1692
   impossible.
4. **After a stop the next start writes nothing.** Default: yes. The
   looser choice finishes forward what the journal holds; nobody judged
   that in the state the host wakes in.
5. **`Term.lean` rides dev.91.8.** Default: yes if accepted before the
   kernel freeze, else the next proof run.
6. **The missing rows** (`tell` to a process, routes that answer, a
   device). Default: none is built now; `tell` comes with tasks; a route
   waits for a need.
7. **Coarse marks on what an agent was shown** (after a page, sending
   asks). Default: not built now; it is a row and one theorem when it is.
8. **What is not promised** (fine flow of values; a device; another
   machine without a lease; a start while what the person is shown keeps
   moving; exactly once for what is sent across a stop). Default: said
   plainly in the guide, and not worked around.
9. **A checked-out branch as a compared prefix.** A reviewer gave an
   order of Git plumbing that would make it one: build the tree without
   touching the work tree, write each changed file through the file
   performer, swap the index, move the ref last. Default: not taken. It
   makes the host the author of a checkout (line endings, modes, links,
   sparse trees), which is Git's; the row stays "neither, refused
   beforehand if a changed file is in the way".
10. **Coarse marks now and not later.** The same reviewer argues the mark
   of question 7 should be built now. Default: the owner's call with the
   other studies; the calculus needs no change for it.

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
- 2026-12-27: revised after two reviews of the first draft, one from
  outside and one by a referee who ran the checks and added lemmas. What
  was wrong and is now changed, each with a planted mistake that fails:
  the first crash model moved a ref and closed the journal in one step,
  and a look after a stop compared the tip alone (`Redecide`, `TipOnly`);
  the diamond assumed no operation moves any verdict, which is false of a
  judge that reads a ledger (`verdict-reads-ignored`; independence is now
  semantic, with `Apart` one case); the stamp was one counter, so a
  sibling could throw a person's yes away or hold a call for ever
  (`OneStamp`, `Requeue`); a move was one cell (`move-one-cell`); a digest
  from a command would have granted a whole view (`digest-is-whole`);
  the answer fixed what the client learns, which is false of a process
  (now `shows`); "the journal of some term" carried no law to the machine
  (`some_term_iff_valid`; now `drives_iff_runs`, `answer-not-fed`).
  Decided by the coordinator and taken: a cut-off change is not finished
  at the next start (`FinishForward`). Taken from the outside review: a
  tool is a pure function of the call. Taken from the referee: two sorts
  with rows in place of seven operations, a ground case for
  `cannot_tell`, a store that meets the conditions, the theorem that a
  tool over finitely many cells is defined and its limit, "another
  machine" as a true change, coarse marks as a row. Kept against the
  referee: `judge` as a performer.
- 2026-12-27, later: closed what would have opened the core again, and
  one more round with the outside reviewer on what was refused or open.
  In the Lean: a change that carries a rule, with a change of values as
  its constant case; one notion of a tool (`next`; the section on
  surfaces is gone); a run depends on the cells it touched, so no term
  decides a question about every cell. Ruled by the coordinator: a yes
  taken back before the start has the call asked again (`TakeBack`,
  mutant `BackIgnored`); the records store owes each record whole and a
  plan as a prefix, and a later commit of what stands is recording, not
  finishing. Taken from the reviewer, each checked in the code: a move
  must write its target first and by a call that does not replace
  (`move_keeps_bytes`); the planned commit's name must be in the journal
  before the ref moves; `web` and `commit` are tools of more than one
  operation; the stamp for Core is the metadata of what the decision
  read; the link has a cheap first part (`Valid`); "both only add to a
  set" is false and withdrawn, and independence asks one way only; an
  undo of a cut-off change takes what its report named; a liveness
  assumption that the configuration hid is now a probe (`Restless`).
  Agreed by the reviewer after evidence: no finishing at the next start;
  no reflog; no cap on judging again; `judge` as a performer. Parked: a
  checked-out branch as a compared prefix; coarse marks now. Open: the
  diamond's journals for n calls (statement written); a step of somebody
  else between two lines; the two parts of the link.
- 2026-12-27, last: the foundation closed on three more things, asked by
  the coordinator after the referee read the heads. A run beside others:
  steps of the surroundings between two lines, any step of a stated
  rely, the run possibly cut off; each law again with the rely it needs
  (soundness, replay, the bound and a compared change need none; the
  frame, `cannot_tell` and `tool_defined` need one, and each has a
  planted mistake that states it as if nobody else moved); the machine
  beside others; a pool of agents, of which each sees the others as its
  surroundings. The statement was agreed with the study of agents
  first, which builds its tree and its queues on the pool. Nothing
  proved before had to change. The store also with rule-carrying
  changes. The ledger's room is reserved at admission, not a cell every
  line writes. And one row for a decision of Core whose scope is every
  record, in the words agreed with the ontology's RFC.
- 2026-12-27, after the referee read section 10: its core stands, and
  five things were said too widely and are now said as they are.
  "Refused, never wrong" holds where a store compares and writes in one
  step: refs, records under Core's lock, a file expected absent. For a
  file that exists, against a writer without a lock, it is an obligation
  that is not met, and the window is named. A table says who meets each
  rely. Children that share a tree have no frame there. A process's
  writes are moves of the world under its box. Fuel, the list shown
  beforehand and `exec_sound` joined the list of what has no
  surroundings yet. No Lean name changed. One idea from the coordinator
  for the window was judged and kept as a proposal with a model and an
  issue: an exchanging rename, which finds and keeps another writer's
  write and does not refuse beforehand.
- 2026-12-27: accepted at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards).
  Reason: the referee's verdict is accept; the draft checks (92 theorems,
  28 planted mistakes refused) and by itself it changes no behaviour.
  First release: v0.6.0-dev.92.1; the order is in
  `docs/writfold/release-plan.md`.
