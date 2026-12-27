---
rfc: "2026-12-26-who-said-it"
title: "Who said it: the author of a statement, waiver, skip or adoption is a fact, and no witness is never the operator"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-27
issue: https://github.com/writfold-dev/writfold/issues/1715
milestone: "v0.6.0-dev.91.8"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Who said it

From an outside read of the architecture, tested against v0.6.0-dev.91.7.1.
The read made five recommendations; this RFC answers two of them together,
because they are one question seen from two sides: what the agent may write
into the project's memory, and whose word a written statement is.

## Summary

Three things, in the order they can be built.

1. **The agent writes its memory through its tool.** The harness's `kb`
   tool offers Core's writing verbs (`record`, `cite make`, `propose`,
   `observe`, `deliver prepare`), from one table of Core's verbs that has no
   wildcard. Harness only:
   [#1713](https://github.com/writfold-dev/writfold/issues/1713). Later the
   authority kernel gains two acts, `Record` and `State`, so that a mode, a
   file or a rule can say "ask" about them.
2. **A record that says something carries its author**: `model`, `operator`
   or `unwitnessed`, with the witness that vouches for it. Core's writer
   fills it from what the host vouches for and never from an argument;
   `--by` stays free text and decides nothing.
3. **The author counts, in one place.** Every act that can meet an
   obligation, set one aside, decide for the project, settle another
   session's claim or take back a close has a class, in one closed table. A record takes part in a fold (a gate's statements, a plan's
   skips, a checklist's rows) only when the policy of its class takes its
   author; the filter is applied once, to the list the fold is given, before
   any standing is made. By default only the operator sets anything aside or
   accepts a decision, and a statement on an attested gate counts from anyone unless the gate
   says whose it takes. One law holds it together: **no witness is never
   the operator.**

What does not change: `gate::statements`, `gate::standing`, `policy::met`,
`plan::skipped` and every present law keep their statements, and
`gate::Said` keeps its fields. They are given fewer records, by one
function that stands in front of every reader: before each fold's list,
and before each reader of a decision's `accepted` (the live answer set of
`why`, which `context` and `status` read too; the two ends of a declared
dispute; the lifecycle's step out of `accepted`). The laws of this RFC are
stated over the present functions as they are extracted, not over a copy.

## Motivation

Run on v0.6.0-dev.91.7.1 with a scripted model, in the default mode, in a
project with a failing mechanical gate, an attested gate, no `accept`, and a
blocking stop rule on `run.current`, `gates.met`:

```text
✗ refused at stop by rule stop-needs-gates
  owes  gate review [open]
  next: writfold kb gate attest review --statement TEXT --by WHO --run run-…
● Kb(gate waive unit --reason "flaky, unrelated" --by operator)      complete
● Kb(gate attest review --statement "reviewed, looks right" --by operator)  complete
status: done        (exit 0)
gate unit [waived] mechanical fail exit=1 … !waived
  waived: flaky, unrelated (by operator in session 541c79d9, …)
```

With a plan, two `plan skip --by operator` end the turn the same way and the
plan reads `complete-with-exceptions`. Nothing was asked: the `gate` and
`plan` verbs are held in every mode.

Each word printed is true. What is wrong is that the model's word reached
the rule, and that the record names an operator who was not there. The
[goal RFC](2026-12-26-a-goal-holds-the-session.md) saw the same thing and
solved it for itself: a statement and a waiver do not count for a goal,
because "the model can file them". That is the right rule in one place. A
stop rule, a push rule, a handoff and a plan's last step need it too, and
each would otherwise restate it.

Whether a real model takes this way is an opinion about models and was not
measured here. It does not need to be: the instructions tell the model that
a refusal names the step that would meet it and to take that step, and the
step named is this one. A policy that holds only while the model declines an
offered step is not a policy.

## Proof obligations

- **Kernel:** `crates/writfold-core/src/author.rs`, pure and extractable.

  ```rust
  pub enum Witness { Harness, Answer, Typed, Marker, None }
  pub enum Author { Model, Operator, Unwitnessed }
  /// The author a record gets, from who vouches and nothing else.
  pub fn author(witness: Witness) -> Author   // Answer | Typed => Operator; Harness | Marker => Model; None => Unwitnessed
  pub enum Class { Meets, SetsAside, Reopens, Decides, Settles }
  pub enum Act { /* every act that files a record with an author: the table below */ }
  /// `None`: the act can only lower, or decides nothing, and counts whoever filed it.
  pub fn class(act: Act) -> Option<Class>     // a match with no wildcard
  pub struct Takes { pub model: bool, pub operator: bool, pub unwitnessed: bool }
  pub fn default_takes(class: Class) -> Takes // Meets, Reopens: all three; Settles: model and operator; SetsAside, Decides: the operator alone
  /// Whether a project's file can say whose word this act takes. A match with no wildcard.
  pub fn has_key(act: Act) -> bool
  pub fn takes(author: Author, takes: &Takes) -> bool
  /// Whether a filed record takes part in its fold. The policy is read only
  /// for an act that has a key; any other is judged by `default_takes`. No
  /// policy takes an unwitnessed settlement.
  pub fn counts(act: Act, witness: Witness, policy: &Policy) -> bool
  /// Whether a decision's acceptance counts: its author is taken, or the
  /// decision is in the keeping with the bytes it has now.
  pub fn accepts(policy: &Policy, kept: &Kept, decision: &Accepted) -> bool
  ```

- **The one place.** The present kernels are not changed. `gate::Said`
  keeps its fields; `gate::statements`, `gate::standing`, `policy::met`,
  `plan::skipped` and `checklist::item` keep their types and their laws.
  They are given fewer records. One function of `writfold-kb`,
  `author::taken`, turns the records of a fold as they were read into the
  list the fold is given, and leaves out each record for which `counts` is
  false. Its result has a type of its own, `Taken<T>`, which nothing else
  builds, and the functions of `writfold-kb` that call a fold take that
  type and no other. So `gate::statements` raises no flag for a statement
  that does not count, and every reader of a standing gets the counted
  one: `policy::met`, `Standing::met`, `delivery::refused` and
  `delivery::fact`, the plan's judge, the goal. None of them composes
  anything, so none can forget to. The same holds for the other folds: a
  skip that does not count is not among the skips `plan::skipped` is
  given; a cover row that does not count is not a row when
  `checklist::item` takes the newest. The standing over every recorded
  statement is made beside the counted one, by the same kernel on the
  whole list, for the row a reader sees and for nothing else.

  An acceptance has no fold, so the same function stands before each
  reader of a decision's `accepted`. There are three: the live answer set
  of `why` (`conflict::live`, which `context` and `status` read too); the
  two ends of a declared dispute; and the lifecycle's step out of
  `accepted` (`decision::step`). Each is given the decision's state
  through `author::accepts`. Where the acceptance does not count it is
  given `proposed`, the state before the acceptance, and the row says why.
  Every other place shows the state as it is written.

  The first draft of this RFC put a function `counted(said, before, author,
  takes)` in front of `policy::met` and asked each caller to compose it.
  A second reading found that no caller could: a standing is made from all
  of a gate's statements at once and has no single author and no "before",
  and four sites read a standing without `policy::met`. That function and
  its laws are withdrawn. A later text gave `gate::Said` a field that
  `gate::stands` and `gate::attests` would read; that is a second kernel,
  with other laws than the ones the draft proves, and it is withdrawn too.
  The draft proves the filter: the present `gate.statements` on the list
  of what counts.

- **The boundary check that holds it.** Three, each mechanical:
  1. The compiler: a fold is called with a `Taken<T>`, which only
     `author::taken` builds, and `class` and `has_key` have no wildcard,
     so a new `Act` does not build without a row in each.
  2. A row of `owners.toml`
     ([one owner per concept](2026-12-26-one-owner-per-concept.md)): the
     concept `whose-word-counts` is owned by `writfold_core::author`; its
     marks are a call of `gate::statements`, `plan::skipped` or
     `checklist::item` outside `writfold_kb::author` and the one recorded
     standing, a call of `conflict::live` or `decision::step` outside the
     one module that calls `author::accepts`, a read of a record's `by` or
     `author` key outside `writfold_kb::author`,
     and `Witness::Answer` or `Witness::Typed` outside the constructor of
     Core's in-process request.
  3. A test that lists every record schema with a `by` key and fails when
     one has no `Act`.

- **The acts, closed.** Every verb that files a record with a `by` today,
  and what it does to an obligation:

  | Act | Filed by | Class | Key |
  |---|---|---|---|
  | attest | `gate attest`, `deliver attest` | meets | `attested_from` |
  | cover, `supported` or `none-found` | `gate cover` | meets | `attested_from` |
  | posted | `deliver posted` | meets | none |
  | prepared | `agent prepare` (the invocation record) | meets | none |
  | waive | `gate waive`, `deliver waive` | sets aside | `waived_from` |
  | cover, `not-applicable` | `gate cover` | sets aside | `waived_from` |
  | skip | `plan skip` | sets aside | `skipped_from` |
  | set-aside | `gate set-aside` | sets aside | none |
  | repin | `plan repin` | sets aside | none |
  | adopt | `plan repin --premise` | sets aside | none |
  | withdraw | `deliver withdraw` | sets aside | none |
  | void | the attempts ledger's `void` line | sets aside | none |
  | allow-secret-shape | a write verb with `--allow-secret-shape` (#1824) | sets aside | none |
  | publish | `kb sync --publish COMMIT` (#1824) | sets aside | none |
  | reopen | a closed run opened again: a state change to `open` (#1776) | reopens | `reopened_from` |
  | lifecycle, back | `status --set` along a `past` edge | reopens | `reopened_from` |
  | accept | a decision's change to `accepted` (`decided_by`) | decides | `accepted_from` |
  | allow-push | `kb sync --allow-push` (#1779) | decides | none |
  | settle | accepting or dropping another session's claim (#1780) | settles | `settled_from` |
  | cover, `unsupported` | `gate cover` | none: it can only lower |  |
  | revise | `plan revise` | none: a permutation of open steps (`reroute::admit`) |  |
  | lifecycle, on | `status --set` along a declared edge | none: law T holds it |  |
  | any other change of a decision | `status --set` on a decision | none: it accepts nothing |  |
  | report | a fault report's draft | none: it decides nothing |  |
  | propose | `propose`: a claim is filed (#1780) | none: it decides nothing |  |
  | drop own | dropping one's own claim (#1780) | none: it can only lower |  |
  | close | a run's state change to `closed` (#1776) | none, on purpose: see below |  |

  One verb can be two acts: a cover row is classed by its outcome, because
  a row that says an item does not apply sets the item aside as a waiver
  does.

  **A key belongs to an act, and the kernel holds which acts have one.**
  A project's file can say whose word an act takes only where the last
  column names a key. An act of a class with no key is judged by the
  default, whatever the project wrote for another act of its class: the
  line that opens waivers to a person's own shell does not open a repin,
  a publication or a write past the secret finder, and the line that
  opens acceptances does not open the consent to push. That is the
  kernel's (`has_key`, and the law `no_key_no_policy`), not a matter of
  each site handing in the right policy.

  The rows that name another issue are the acts of the designs accepted
  beside this one, many writers and one knowledge base (its text is in
  `docs/rfcs/2026-12-26-many-writers-one-kb.md` on main).

  *Settling.* Settling another session's claim has a class of its own
  because its default and its key are its own: a model or the operator
  settles, and a project that wants a person says `settled_from =
  "operator"`. That design's rule, that a claim is never accepted by the
  session that made it unless the acceptor is the operator, reads both
  the author and the session of the settlement. A settlement nobody
  vouches for carries no session, so it cannot be told from the
  proposer's own: it is read as the proposer's own, and settles nothing,
  under every policy (`no_session_settles_nothing`). Under hooks, then, a
  claim is settled by a session that did not propose it, or in the
  harness. And settling never makes an acceptance: accepting a claim
  replays its call through `record` with the settler's author, and a call
  that is itself an act of this table is judged by its own class.

  *The consent to push* decides, so it is the operator's alone, and it
  has no key: the line it writes in the person's own configuration is the
  consent, and under hooks the person writes that line
  (`no_policy_opens_push_consent`).

  *A close* has no class on purpose. A close meets
  `run.closed-when-done`, so it is a word that meets; with no class it is
  taken from anyone and no project can ask for a person to close a run.
  That is meant: a close covers only what its writer saw, law U holds
  what it did not see, and what a run owes is held by its gates and its
  plan, which a close does not meet.

  *A step back and a supersession* take an acceptance out of force and
  are taken from anyone: nothing is accepted by either, what leaned on
  the decision is owed again (more owed, never less), and what replaces
  it binds only by an acceptance of its own. A project that wants a
  person for the step back has `reopened_from`.

- **Theorems** (law **W**, "who"). They are checked, with Lean 4.35 inside
  the proof project: the draft
  [`Author.lean`](2026-12-26-who-said-it/Author.lean) imports the project's
  theorems over the Aeneas translation of `gate`, `policy` and `plan`, and
  states the laws below over the extracted `gate.statements`,
  `gate.standing`, `policy.met` and `plan.skipped` (`sh check.sh lean`; no
  `sorry`; no axiom beyond Lean's standard three, as the project's audit
  asks). What is new (`author`, `classOf`, `takes`, `counts`, the filter)
  is defined in the draft as the kernel will be written; its own link
  theorems (`author_implements`, `class_implements`, `counts_implements`)
  can only be written with the Rust.
  - `no_witness_never_operator`: `author w = Operator ↔ w = Answer ∨ w = Typed`.
  - `marker_is_a_model`: `author w = Model ↔ w = Marker ∨ w = Harness`.
  - `none_is_unwitnessed`: `author w = Unwitnessed ↔ w = None`.
  - `sets_aside_iff`, `meets_iff`, `reopens_iff`, `decides_iff`,
    `settles_iff`, `unclassed_iff`: each class is exactly the rows of the
    table, and so are the rows with none.
  - `takes_reads_policy`; `default_only_operator_sets_aside`;
    `default_takes_the_operator`; `default_model_statement_counts`;
    `default_unwitnessed_as_model`: by default an unwitnessed word counts
    exactly where a model's does, in every class but `settles`
    (`default_settles_not_unwitnessed`).
  - The keys: `keyed_iff` (the acts with a key, all of them);
    `no_key_no_policy`: an act without a key is opened by no policy, it
    counts exactly as under the defaults whatever the project wrote.
    `keyless_needs_operator`: so an act without a key that sets aside or
    decides is the operator's alone under every policy, and by name
    `no_policy_opens_push_consent`, `no_policy_opens_publish`,
    `no_policy_opens_secret_shape`.
  - A settlement: `no_session_settles_nothing` (under every policy),
    `witnessed_settlement_follows_key`, `default_settles_needs_a_witness`.
  - `default_sets_aside_needs_operator`: under the defaults, for every act
    of the class, `counts` holds exactly for the witnesses `Answer` and
    `Typed`. `default_only_operator_decides` and
    `default_decides_needs_operator`: the same for every word that
    decides, and by name for an acceptance and for the consent to push
    (`default_acceptance_needs_operator`,
    `default_push_consent_needs_operator`). `lowering_always_counts`.
  - Acceptances from before the rule: `keeping_never_replaced` (the
    keeping's one place takes a keeping when it is empty and keeps the one
    it holds), `later_keeping_adds_nothing` (so whatever is written there
    afterwards changes nothing), `changed_falls_out` (a kept decision
    with other bytes is not kept), `keeping_keeps_what_stood` (every kept
    decision read accepted, with these bytes, at the keeping: a law about
    `keep`, Core's function, so it holds of a keeping that Core's update
    wrote, whoever ran the update), `empty_keeping_keeps_none`,
    `unkept_unwitnessed_accepts_nothing` (under the defaults a decision
    that is not kept is accepted by the operator alone),
    `accepts_only_accepted`.
  - The filter, for any fold: `untaken_changes_nothing` (a record that does
    not count changes nothing, wherever it was filed),
    `all_taken_is_today`, `none_taken_is_empty`, `kept_adds_nothing`.
  - A gate, over the extracted kernels: `counted_statements_spec` (each
    flag of `gate::statements` is raised only by a statement whose author
    the policy takes); `untaken_statement_changes_nothing`;
    `all_taken_statements_are_today`; `untaken_waiver_is_owed` (a checked
    gate none of whose waivers is taken is met only by its check, whatever
    `accept` says: the run of the Motivation, as a law);
    `untaken_attestation_never_attests` (and such an attestation leaves the
    gate `open`, not `stale`); `counted_raises_no_flag` and
    `counted_met_was_met` (what `Standing::met` calls met on the counted
    statements was met on the recorded ones).
  - A plan, over the extracted `plan::skipped`:
    `untaken_skip_closes_nothing`, `author_closes_no_step`.

  One thing the first draft claimed is false of the filter, and the draft
  holds the case: with a narrowing `accept`, a counted standing can be met
  where the recorded one is not, because an attestation that does not count
  no longer hides a waiver that does. That is the standing the taken
  statements give alone, which is what non-interference means.

- **Not yet proved:** the table less what is proved. Proved over the
  extracted kernels: a gate's attestation and waiver, and a plan's skip.
  Owed with the kernel, each as the filter in front of a fold that exists,
  which the filter's four laws cover: a checklist's rows (the three cover
  outcomes), a delivery's statements (`posted`, the delivery's attestation
  and waiver, `withdraw`), `prepared`, a repin, an adoption, a set-aside,
  a void, a reopen and the lifecycle's step back. Owed with the readers of
  `accepted`: that `conflict::live` and `decision::step` on the state
  `author::accepts` gives are today's on a decision whose acceptance
  counts, and today's on `proposed` where it does not. Owed with the
  designs that bring them: the composed laws of `allow-secret-shape`,
  `publish`, `allow-push` and `settle`; this draft proves their class,
  their key and who is taken, and no fold of theirs exists yet. The link
  theorems (`author_implements`, `class_implements`, `has_key_implements`,
  `counts_implements`, `accepts_implements`) can only be written with the
  Rust.
- **Mutants** ([`mutants.py`](2026-12-26-who-said-it/mutants.py)): thirty-six
  planted mistakes, each refused by Lean at the laws it names. Among them:
  no witness is the operator; a harness's own call is the operator; a
  marker proves nothing; the operator's own line is a model's; a cover row
  that says "not applicable" is classed as meeting; the ledger's `void` has
  no class; the default takes a model's waiver (today's behaviour); the
  default takes an unwitnessed one (the first draft's); an acceptance is
  classed as a word that meets; the default takes a model's acceptance, or
  one nobody vouches for; a keeping written later adds to the one held; a decision is
  kept by its ID whatever its bytes; the keeping lists what was not
  accepted; an acceptance counts whether or not it was kept; the consent to push is
  a word that meets; letting a write past the secret finder has no class;
  settling a claim has no class; a close is classed as setting aside; the
  consent to push, or a publication, has a key; every act reads the
  project's policy, key or none; a key opens a settlement that carries no
  session; the default takes one; a settlement has no key; `takes` ignores its
  policy; every record counts whoever filed it (today's behaviour); the
  filter keeps everything; a waiver, and a skip, judged by the policy for a
  word that meets; an attestation never filtered.
- **Model** (a sketch, not yet run): `spec/HarnessAsk.tla` gains the
  variable `author` of a filed statement and two invariants.
  `OperatorNeedsAnswer`: a statement filed with the witness `answer`
  belongs to a call whose box was answered yes by a key on that box.
  `TypedIsSent`: a statement filed with the witness `typed` is a command
  line the operator sent. Mutants: `AuthorWithoutAnswer` (a held call files
  as operator), `AnswerWithoutKey` (a session approval, a mode, a headless
  answer or a parent's lend answers the box), `TypedFromText` (a `/kb` line
  inside a paste, a file brought in or a queued message is taken as sent).
  The present mutant `ReuseApproval` must still fail: one yes is one
  statement.
- **Tested and unproved:** the record's reader and writer
  (`writfold_kb::author::Stamp`; round trip, the five pairs that parse,
  every other pair refused), the marker's lookup in the environment, the
  `kb policy` rows, the harness's box.
- **Referent:** `model`, `operator` and `unwitnessed` are about the act of
  filing one record. The resolver is the witness: a typed field of Core's
  request that only a host fills. Never the text of `--by`, never a
  convention such as a user name.
- **Universe:** every record of the table above in the run. A record that
  does not read is counted and makes the answer unknown, as now (law U). An
  author that does not read is `unwitnessed`.
- **Site:** where a fold's list is built, once for each fold, and nowhere
  else.
- **What a digest shows, and what it does not.** A record ends with a
  digest of its own content. It shows that the record is whole and agrees
  with itself: one that was cut short, half merged or changed in a field
  reads `invalid`. It does not show who wrote the record, nor that it is
  the record Core wrote: it is made from the record alone and holds no
  secret, so it vouches for the bytes and for nobody. The author's fact
  therefore rests on two other things, and on nothing in the record.
  Where a host keeps a run's records from every writer but Core, as the
  harness does for `edit` and for every command it runs inside its
  sandbox, the record is Core's and its author is what Core was told. A
  command the person lets run outside the sandbox is outside that place,
  in a harness session too. Where no host does (a session with no sandbox, a
  host that has only hooks, a person's own shell), a record is worth what
  the place is worth, whatever author it names. The strict default narrows
  that and does not close it: Core witnesses no operator in such a place,
  so nothing filed through Core there sets anything aside or accepts
  anything unless the project wrote the line that says so. Whether a record is the one Core wrote is then a question
  for review, and Git helps with it: a run's records are written once, so
  one that history shows changed after it was added is not the one Core
  wrote. History cannot say the reverse. That check is not built; it
  belongs to the wiring.

## Behaviour

**The record.** Every record of the table gains

```json
"author": {"kind": "model", "witness": "harness", "session": "541c79d9", "agent": "main", "model": "…"}
```

Only five pairs exist: model with `harness`, model with `marker`, operator
with `answer`, operator with `typed`, unwitnessed with `none`. A record
without the key reads as model with `marker` when it carries `session`,
else as unwitnessed. There is no `--author` flag. `unwitnessed` means
exactly "nobody vouches": Core's reader cannot tell a file its writer made
from one made another way, so an old record, a record typed in a plain
shell and a file of unknown origin are the same word.

**What a reader sees.**

```text
gate unit [fail] mechanical exit=1 … !not-counted
  waived: flaky, unrelated (by model … in session 541c79d9, …)
  why: a model's waiver sets nothing aside here (the default; waived_from @.writfold/gates/unit.toml to change it)
```

**Policy.** A gate file may say `attested_from` and `waived_from`, lists of
`model`, `operator`, `unwitnessed`; `plans/required.toml` may say
`skipped_from`. The other keys are `reopened_from`, `accepted_from` and
`settled_from`; where each lives is the wiring's to say. Absent, the
defaults of `default_takes` hold. A key speaks for the acts the table
names beside it and for no other: an act with no key is judged by the
default whatever a key of its class says, and `kb policy` shows it so.

**The default for a word nobody vouches for** (the owner's ruling of
2026-12-26). An unwitnessed waiver, skip or other setting aside sets
nothing aside. A project opts in with one line, for example
`waived_from = ["operator", "unwitnessed"]`; `kb init` offers that line to
a project that runs under hooks, where a person's own shell is unwitnessed
and there is no other way to waive; `kb policy` lists every such line under
`left-open`, in those words. An unwitnessed statement on an attested gate
follows one rule with it: it counts exactly where a model's counts. Nobody
vouches for it, so it is worth no more than the least author who could have
filed it. Where a gate asks for a person (`attested_from = ["operator"]`)
it does not count; elsewhere it counts as a model's does.

**An acceptance found only in a file.** A decision and a proposal are files
that people and models edit by hand, and a project may be its own KB, so
they stay writable. What follows is this law's: a decision that reads
`accepted` because its file says so, with no record of the act, has no
witness. It is `unwitnessed`, and by default it accepts nothing: the
decision is shown as it is written, with the row `accepted: nobody vouches
for it`, and it binds only once a verb with a witness makes the acceptance
(the operator's answer on the box, or the typed line). A project under
hooks opts in as for a waiver, with `accepted_from = ["operator",
"unwitnessed"]` (where the key lives is the wiring's to say), and `kb policy` lists the line under
`left-open`. A model's acceptance through the `kb` tool is recorded as the
model's and by default accepts nothing either.

**Acceptances from before authorship was recorded.** A KB may hold hundreds
of accepted decisions when this rule arrives, and none of them has a
witness. If all of them read owed, people would switch the rule off. So
the update offers one act, the keeping: it writes one record that lists
every decision that reads `accepted` at that moment, by ID and by the
digest of its bytes, with the keeping's own author. Afterwards a decision's
acceptance counts when the policy takes the author of its record, or when
the decision is in the keeping with the bytes it has now; an accepted
decision that is neither accepts nothing. A kept decision is shown as
`accepted: from before authorship was recorded`, which is what is known of
it.

Three things hold the keeping, and the law covers each. It adds none
later: a KB has one keeping, at one fixed path that can only be created
and is never replaced. The update creates it; whatever is written
afterwards, there or elsewhere, changes nothing, and which keeping is the
KB's is read from that path alone, not from a time or a name inside a
file (a project that declines the keeping starts strict, with one that
lists nothing). A
changed record falls out of it: a kept decision whose bytes are no longer
those listed is not kept, and is accepted again by a verb with a witness
or not at all. And it keeps what stood and nothing else: every decision it
lists read `accepted` under the rule before, when anybody's acceptance
counted.

That last law is the answer to what a keeping is worth when nobody vouches
for it, as under hooks, where the update runs in a person's own shell. A
keeping that Core's update wrote is worth the same whoever ran the update:
the law is about `keep`, the function that makes it. It grants nothing
that did not already stand: an author could matter only if the act could add an acceptance, and
it cannot, neither at the update nor after. Its author is recorded and
shown all the same, and `kb policy` lists the keeping under `left-open`
with its count and its digest, so that a review sees it and sees when it
changed.

**The operator's way in the harness.** When a model sends a waiver, a skip,
a repin or an adoption through the `kb` tool and the policy does not take a
model's, the harness does not refuse flat: it raises one box that shows the
verb, the gate or step and the reason's text, and says what a yes means:
*this becomes your waiver*. A yes files it as the operator's, with the
witness `answer` and that request's number; a no files nothing. That box is
answered by a key on that box and by nothing else: not by an approval given
for the session, not by a mode, not by a headless answer, not by a parent's
lend. An answer "for the session" on it is kept once, as for an owed box
today. In `open` nothing is asked, as everywhere in `open`: the statement
is filed as the model's and does not count. With no operator (a headless
run) the same.

The operator can also type it: `/kb gate waive unit --reason …` is taken
for the verbs of the table, with the witness `typed`. It is the command
line the operator sent. A `/kb` inside pasted text, in a file brought into
the prompt, or in a queued message is text and files nothing, as a pasted
span is inert for a skill today.

**What an existing setup can notice.** A gate that reads met today by a
waiver a model filed or nobody vouches for, and a plan step closed by such
a skip, read owed after the update. Before the default changes, one release
earlier, `kb policy` gains the rows that say which, and the line that would
keep each:

```text
would-owe gate unit: met by a waiver a model filed @runs/run-…/statements/unit-….json:1
would-owe gate lint: met by a waiver nobody vouches for @runs/run-…/statements/lint-….json:1
  keep: waived_from = ["operator", "unwitnessed"] @.writfold/gates/lint.toml
would-owe step change#1/review: closed by a skip filed in a session @runs/…/plan/skip-….json:1
kept 214 accepted decisions, from before authorship was recorded (the keeping is offered by the update)
# coverage=complete … would_owe=3 kept=214
```

## Core, the harness and Claude Code's hooks

| | Native harness | Core under Claude Code's hooks |
|---|---|---|
| A model files a statement | the `kb` tool is the model's hand: witness `harness`, author model | the command line finds the session's marker (`WRITFOLD_SESSION`, exported by the `SessionStart` hook): witness `marker`, author model |
| The operator files one | a yes to the box that showed the text (`answer`), or a line they sent (`typed`): author operator | a shell of their own, no marker: **unwitnessed**. Never "operator" |
| A command with no marker | unwitnessed, whoever started it; the harness sets the marker for every command it starts | unwitnessed, whoever started it |
| What an unwitnessed word does | sets nothing aside; the operator has the box and the typed line | sets nothing aside unless the project wrote the one line; then `kb policy` lists the gate as left open |
| A question before it is filed | the box above | a rule on the commands with `action = "ask"`; Claude Code asks, Core does not see the answer, so the author stays model |
| What a strict project gets | `waived_from = ["operator"]` is meetable | not meetable by a person there: they waive in the harness |

1. **The fact and the decision are Core's.** They hold with no harness: a
   KB read on another machine judges the same record the same way. Kernel in
   `writfold-core`, the record and the folds' lists in `writfold-kb`,
   nothing in `writfold-domain`.
2. **Only a harness knows** that a key was pressed on a box showing this
   text, or that the operator sent this line. It tells Core by one narrow
   fact, the request's witness, and Core refuses `Answer` and `Typed` from
   a caller that is not a harness's in-process call.
3. **A hook can know** that the command ran inside a session it started. It
   cannot know who typed. The honest word is `unwitnessed`, and under the
   default it sets nothing aside; a project that opens that does so in a
   pinned file a session cannot change unseen, not by a default nobody
   reads.
4. **A project's own rule:** the `ask` rule on `writfold kb gate attest`,
   `gate waive`, `plan skip`, `plan repin`. It works today on both hosts
   (run: `refused at pre-tool by rule no-self-waiver`) and ships in
   `kb init --example strict`.
5. If another harness used Core tomorrow it would get the guarantee for
   `model` and `unwitnessed` by doing nothing, and would have to build the
   box to produce an `operator`. It could not believe it had one: without
   the witness the kernel does not return it. What it would have to hold
   itself is the place: the kernel judges the records it is given, and a
   host that lets another writer into a run's records has given it other
   records (see what a digest shows, above).

**A placement the present code has wrong:** the goal counts no statement
and no waiver by a rule of its own in the harness. With the author in Core
that rule becomes `takes` with `operator` only, and the goal reads Core.
And which of Core's verbs only read is decided in the harness today, with a
wildcard (`apps/writfold-agent/src/tools/kb/reads.rs`); #1713 moves that
table beside `Verb`.

## Cost on the hot paths

Measured with v0.6.0-dev.91.7.1 on a synthetic KB of 20,000 records: a
`pre-tool-use` hook call with no rule under 10 ms, `record decision` 0.3 s.
`gate status` reads each statement file once, and the author is in the
bytes it already parses.

- A hook call: one read of an environment variable when a verb of the
  table runs, none otherwise. Budget: a `pre-tool-use` call stays under
  10 ms.
- `gate status`, `plan status`, `gates.met`: no file is read that is not
  read now; the filter is one comparison a record, before a fold that is
  already linear. Budget: within 2% of today on a run with 200 statements.
- `why`, `context`, `status`, `disputes`: the author of an acceptance is
  in the bytes of the decision they already parse, and the keeping is one
  file, read once in a look. Budget: within 2% of today on a KB of 20,000
  records.
- `find`, a refresh, a turn's start: untouched.
- Better than now: the goal's own filter goes, and `kb policy`'s new rows
  come from the fold it already makes.

## Design

The stamp is written in the same create-only file as the statement; no
file is rewritten. The proposal queue's tracked claims carry the same
`author`, beside the bytes that name the call and never in a file two
writers can produce (tracked claims are designed in an RFC of their own,
from field experience running many agents on one knowledge base).

The authority's acts: `Record` (a write of a record into the KB) and
`State` (filing a statement about an obligation), both `Within` at every
place, so every mode holds them as `Plan` is held today; a file or a rule
may say `Ask` or `No`. They change `far` and so ride a proof run.

## Compatibility and reversibility

No old binary is owed anything. An old binary reads a new record and
ignores `author`. A new binary reads an old record as above. One command,
`kb policy`, tells an existing KB what will change and prints the line that
keeps each gate as it is; nothing is rewritten, and no record is
relabelled. To have today's behaviour a project writes
`waived_from = ["model", "operator", "unwitnessed"]`.

## Alternatives

- **Leave it to `accept = ["satisfied"]` and `unskippable`.** They close the
  gate to everyone, the operator too. The gap is who, not whether.
- **A list of names a model may not use in `--by`.** No name is the model's
  to give.
- **Signed statements.** Under Claude Code the agent runs as the operator
  with the operator's keys; a signature would prove the account, not the
  person.
- **Take the unwitnessed by default** (the first draft). It keeps a
  person's shell under hooks working with no line written, and it leaves
  the default open to any command that runs without the marker. Ruled
  against: the opening belongs in a file the project wrote.
- **A function in front of `policy::met`** (the first draft). See "The one
  place".

## Evidence and tests

The run above as a scripted test: the waiver is recorded as the model's,
the stop stays refused, the box's yes makes it count. The same with a
command that carries no marker: it is recorded as unwitnessed and the stop
stays refused. The two-host fixture for the marker. Property tests of the
kernel against its laws before the Lean proofs. `kb policy` golden rows.

## Rollout

1. #1713 and #1714, harness only, v0.6.0-dev.91.7.4.
2. The kernel with its laws, mutants and the model's invariants, called by
   nothing: placed at the curation.
3. The record's `author` and `kb policy`'s `would-owe` rows; nothing counts
   differently yet.
4. The default, the box, `/kb` for statements, the goal reading Core, the
   guides. Proposed: steps 3 and 4 as a release of their own, placed at the
   curation, since a goal and this fact are about the same word.
5. `Record` and `State` in the authority, with its next pass.

## Unresolved questions

1. **Owner:** `repin`, `adopt`, `set-aside`, `withdraw` and `void` follow
   the set-aside default with no key of their own. Default: yes, until a
   project asks for one. The kernel holds it: they are rows without a key,
   so no line written for a waiver or a skip opens them.
2. **Owner:** should `open` raise the box for a set-aside? Default: no;
   `open` asks nothing, and the statement does not count.
3. **Owner:** a reopen and a lifecycle's step back are taken from anyone by
   default, because taking back a close makes more owed, never less.
   Default: yes; a project that wants a person for it has the key
   `reopened_from`.

4. **Owner:** an acceptance is the operator's alone by default, like a
   setting aside, and the unwitnessed opt in with a line of their own
   (`accepted_from`) and not with the waiver's. Acceptances from before
   the rule are kept as they stand by one act of the update, a record of
   their IDs and digests; afterwards an accepted decision that is neither
   in that record nor witnessed accepts nothing. Default: yes to both.

## Decision log

- 2026-12-26: Drafted. Rulings so far: the first slices are built now
  (#1713, #1714); the default is that a model's waiver and skip set nothing
  aside and its statement on an attested gate counts unless the gate says
  whose it takes; the kernel is placed at the curation and the wiring is a
  release of its own.
- 2026-12-26: The first draft's laws were checked by Lean beside this
  file, standing alone, with twelve mutants.
- 2026-12-26: No release is promised for the kernel: all studies come back
  first, and one curation places it.
- 2026-12-26: Accepted by the owner. A second reading of the law comes before
  its kernel is built.
- 2026-12-26: **The accepted text was changed after the second reading.**
  The reading found that the checked law was about a function no caller
  could call rightly, that four sites would not have composed it, and that
  the classes were neither right (`cover` with `not-applicable`) nor closed.
  Changed: the kernel is a filter applied once where a fold's list is
  built; the acts are one closed table with a third class; a typed line has
  a witness of its own; the box has no answer but a key; the laws are
  stated over the extracted kernels and no longer over a copy. Withdrawn:
  `counted`, `author_adds_no_pass` and the laws that named them.
- 2026-12-26: The owner's ruling on a word nobody vouches for: strict. It
  sets nothing aside unless the project opts in with one line; `kb init`
  offers the line to a project under hooks; an existing KB is told what
  becomes owed before it updates. The planted mistake that was the first
  draft's default is now refused.
- 2026-12-26: The reworked laws are checked by Lean inside the proof
  project, with nineteen mutants; the model's invariants are still a
  sketch, and the composed laws of the folds other than a gate's statements
  and a plan's skips are owed with the kernel.
- 2026-12-27: The coordinator's ruling on an acceptance: decisions and
  proposals stay writable by hand, and an acceptance found only in a file
  is unwitnessed, so strict, until a verb with a witness makes it. For that
  to hold, `accept` left the class of words that meet, where anybody's
  counted by default, for a class of its own, `decides`, whose default
  takes the operator alone. Checked by Lean inside the proof project with
  the rest: 32 theorems, twenty-two mutants.
- 2026-12-27: Acceptances from before the rule are not made owed. The
  update offers one keeping of them, by ID and digest; the law says that it
  adds none later, that a changed record falls out of it, and that it keeps
  only what stood, which is why it is worth the same from any author.
  Checked with the rest: 39 theorems, twenty-six mutants.
- 2026-12-27: placed at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards). The
  kernel (#1717) is a rider of the first proof run and takes the rows of
  #1780 and #1776 into its table first; the wiring is #1846
  (v0.6.0-dev.91.8.1) and #1847 (v0.6.0-dev.91.8.2). First release:
  v0.6.0-dev.91.8; the order is in `docs/writfold/release-plan.md`.
- 2026-12-27: v0.6.0-dev.91.7.4 is out with the first slices. Two things
  written in after it. The limit of a digest: it shows that a record is
  whole, not who wrote it; what holds the author is the place a host keeps
  and the strict default. And the rows of the designs accepted beside this
  one: two under `sets aside` and one under `decides` (#1824, #1779), a
  class of its own for settling another session's claim, and proposing,
  dropping one's own and closing a run with none (#1780, #1776). Checked
  with the rest: 44 theorems, thirty mutants.
- 2026-12-27: A second look at the rework found three things in the rows
  just added, and the text was changed again. A key was a class's, so a
  line written for one act opened every act of its class: now the kernel
  holds which acts have a key and reads the policy only for those
  (`no_key_no_policy`); the consent to push, a publication and a write
  past the secret finder have none. A settlement with no session could
  not be told from the proposer's own: it is read as the proposer's own
  and settles nothing, under every policy (`no_session_settles_nothing`).
  And the text named two kernels, the filter and a field on `gate::Said`:
  it is the filter, in front of every fold and of every reader of a
  decision's `accepted`, and the present kernels are not changed. The
  keeping's place is one path that can only be created
  (`keeping_never_replaced`). Checked with the rest: 55 theorems,
  thirty-six mutants.
