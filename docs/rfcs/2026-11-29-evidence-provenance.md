---
rfc: "2026-11-29-evidence-provenance"
title: "Law P, provenance: a cited reference answers an obligation only by an issuer it takes and a binding it has"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-11-29
updated: 2026-11-30
issue: "https://github.com/writfold-dev/writfold/issues/231"
milestone: "v0.6.0-dev.36"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Law P, provenance

Amends [gate evidence: binding and pins](2026-11-18-gate-evidence-binding-and-pins.md)
(stage 3, `own_evidence` and `evidence_from`) and builds on
[agent vocabulary](2026-11-25-agent-vocabulary.md) (`invocation.bound`).
The law and its kernels land first (#231, the first issue of
v0.6.0-dev.36), with no change to any verb. The keys that use them are
wired after that milestone's claims run (#232 to #234), in commits that
change no file under `crates/writfold-core/` or `proofs/`. A checklist
without the new keys reads exactly as it does today.

## The law (calculus first)

**New law, in `proofs/Calculus/Evidence.lean`. It extends L2
(`Calculus.met`, `met_inf`, `met_narrows`) from the standing of an
obligation to the references cited for it, and it is an existential word
in the sense of `Calculus.search` (a witness is enough).**

L2 says which *standings* an obligation takes (`Accept`). Nothing in the
calculus says which *references* a judgement may stand on. The kernels
that decide it today (`bind.answers`, `bind.answered`,
`bind.answered_from`, `bind.item_under`) are declared out of the calculus
in `proofs/laws.toml` ("a matching table, about no law of the core"), and
two more decisions sit outside the kernel altogether (below). Law P gives
them a law.

Sketch; the names are fixed here and each definition and theorem carries
the doc comment shown.

```lean
/-- Who issued a cited reference. Writfold ran a command (`check`) or
compared bytes (`citation`); a worker's report bound to a prepared
invocation (`report`); a recorded look, which is its recorder's word
(`look`); a statement (`statement`). Fixed by the reference's form, never
by what it says. -/
inductive Issuer where
  | check | citation | report | look | statement

/-- The class an issuer's reference reaches when it grounds (3.3, as
built: `ground` gives a look and a report the checked class). -/
def Issuer.cls : Issuer → Class
  | .statement => .attested
  | _ => .checked

/-- What a reference was made for, seen from the obligation citing it. -/
inductive Aim where
  | this | other | nobody

/-- How an obligation asks its references to be bound to it: any grounded
reference; evidence of its own; only evidence it names. A chain:
`named ≤ own ≤ any`. -/
inductive Binding where
  | named | own | any

/-- One cited reference, as the caller found it. `named`: the obligation
names it (a gate, an agent profile). -/
structure Cited where
  grounds : Bool
  issuer : Issuer
  aim : Aim
  named : Bool

/-- What an obligation wants of the references cited for it. -/
structure Want where
  takes : Issuer → Bool
  binding : Binding

/-- The widest want: any grounded reference of any issuer. -/
def Want.top : Want := ⟨fun _ => true, .any⟩

/-- Narrowing two wants: an issuer both take, the tighter binding. -/
def Want.inf (a b : Want) : Want := …

/-- Law P: a cited reference answers an obligation only when it grounds,
its issuer is one the obligation takes, and it is bound as the obligation
asks: not made for another obligation, and named where the obligation
names its evidence. -/
def answers (w : Want) (c : Cited) : Bool :=
  c.grounds && w.takes c.issuer &&
    match w.binding with
    | .any => true
    | .own => c.aim != .other && (c.named || c.aim == .this)
    | .named => c.named && c.aim != .other

/-- An obligation is answered when some cited reference answers it. -/
def answered (w : Want) (cs : List Cited) : Bool := cs.any (answers w)

/-- The aim of a reference made for `m`, seen from obligation `i`. -/
def aimOf {ι : Type} [DecidableEq ι] (m : Option ι) (i : ι) : Aim := …
```

| Law | Doc comment | Kind |
|---|---|---|
| `Calculus.answers_needs_ground` | An ungrounded reference answers nothing. | new |
| `Calculus.answers_needs_taken` | A reference of an issuer the obligation does not take answers nothing. | new |
| `Calculus.other_never_answers_bound` | Evidence made for another obligation answers none that asks for its own or names its evidence, whoever issued it. | new |
| `Calculus.answers_inf` | Narrowing is a meet, exactly: a reference answers the narrowed want when it answers both. | extends `met_inf` |
| `Calculus.want_narrows` | A narrower want is answered by no more references. | extends `met_narrows` |
| `Calculus.want_top` | The widest want is answered by any grounded reference (the rule before binding existed). | new |
| `Calculus.answered_iff_witness` | An obligation is answered exactly when some cited reference answers it. | instance of `search_yes_iff` |
| `Calculus.own_is_unshared` | A reference made for one obligation and named by none answers at most one obligation that asks for its own evidence. | new |
| `Calculus.issuer_refines_class` | Taking exactly the issuers whose class a policy accepts answers as accepting by class does: `takes` is `Accept` one level down. | ties law P to L2 |
| `Calculus.issuer_never_promoted` | Grounding never changes a reference's issuer. | extends `class_never_promoted` |

`own_is_unshared` is the theorem behind declining `max_shared` (ask 3b):
under own evidence the ceiling is one, by law, and a reference shared on
purpose is one the obligations name.

### Kernels linked to it (`proofs/laws.toml`)

| Function (`writfold_core::bind`) | Today | After | Link theorem | Laws |
|---|---|---|---|---|
| `need` (new) | decided in `writfold-kb` (`gate/checklist/evidence.rs:76-84`) | linked: `Calculus.Want.inf` on the binding | `need_implements` | `answers_inf`, `want_narrows` |
| `relate` (new) | decided in `writfold-kb` (`bound.rs` `classify`) | linked: `Calculus.answers` (the pair `named`, `aim`) | `relate_implements` | `other_never_answers_bound` |
| `takes` (new) | none | linked: `Calculus.answers` (the issuer clause) | `takes_implements` | `answers_needs_taken`, `issuer_refines_class` |
| `answers` | `[[out]]` | linked: `Calculus.answers` (the binding clause) | `answers_implements` | `other_never_answers_bound`, `want_narrows` |
| `answered_under` (new) | none | linked: `Calculus.answered` | `answered_under_implements` | `answered_iff_witness`, `answers_needs_ground`, `answers_needs_taken` |
| `answered` | `[[out]]` | linked: `Calculus.answered` at `Want.top`'s issuers | `answered_implements` | `answered_iff_witness`, `want_top` |
| `answered_from` | `[[out]]` | `[[out]]`, unchanged: the loop inside `answered` | | |
| `item_under` | `[[out]]` | `[[out]]`, unchanged: returns the local `checklist.Item` | | |

`bind.Need` and `bind.Bound` move from `[[local]]` to `[[word]]`
(`needBinding` onto `Calculus.Binding`; `boundOf` onto the classes of
`(named, aim)` that `answers` tells apart). `LAW_COVERAGE` gains six
judged functions (four new, two that were declared out) and loses two
declared out; the laws page is regenerated in the same commit.

## Proof obligations

**Kernel:** `writfold_core::bind` (in the Charon `start_from` list,
`proofs/Writfold/Bind.lean`).

```rust
pub enum Issuer { Check, Citation, Report, Look, Statement }

/// The issuers a checklist takes (`takes`); all true when the key is absent.
pub struct Takes {
    pub check: bool,
    pub citation: bool,
    pub report: bool,
    pub look: bool,
    pub statement: bool,
}
pub fn takes(allowed: &Takes, issuer: Issuer) -> bool;

/// What an item needs. `default_own`: the gate says `evidence = "own"`;
/// `listed_own`: the item is in `own_evidence`; `named`: it has an
/// `evidence_from` entry.
pub fn need(default_own: bool, listed_own: bool, named: bool) -> Need;

/// Who a reference was made for (`observe --for`, `agent prepare --for`).
pub enum For { Nobody, This, Other }

/// How a reference relates to an item. `names`: the item names it.
pub fn relate(names: bool, made_for: For) -> Bound;

/// `Ref` gains `issuer`.
pub struct Ref { pub grounded: bool, pub bound: Bound, pub issuer: Issuer }

pub fn answered_under(need: Need, allowed: &Takes, refs: &[Ref]) -> bool;
```

| `default_own` | `listed_own` | `named` | `need` |
|---|---|---|---|
| any | true | any | `Own` |
| any | false | true | `Named` |
| true | false | false | `Own` |
| false | false | false | `Any` |

| `names` | `made_for` | `relate` |
|---|---|---|
| any | `Other` | `Other` |
| true | `Nobody` or `This` | `Named` |
| false | `This` | `This` |
| false | `Nobody` | `Unbound` |

`answers`, `answered`, `answered_from` and `item_under` keep their code.

**Theorems** (`proofs/Writfold/Bind.lean`, beside the link theorems in
`proofs/Writfold/Conform/`):

- `need_spec`, `relate_spec`, `takes_spec`: the tables.
- `need_without_default`: `need(false, o, n)` is the match
  `evidence.rs` computes today.
- `own_default_narrows`: `answers(need(true, o, n), b)` implies
  `answers(need(false, o, n), b)`.
- `own_default_keeps_named`: `need(true, false, true) = Named`.
- `other_item_never_answers`: `answers(Own, relate(n, Other))` and
  `answers(Named, relate(n, Other))` are false.
- `named_needs_naming`: `relate(n, f) = Named` implies `n`.
- `takes_all_unchanged`: with all five true,
  `answered_under(need, all, refs) = answered(need, refs)`.
- `answered_under_narrows`: `answered_under` implies `answered`.
- `untaken_never_answers`, with corollary `check_only_needs_check`: with
  only `check` taken, a covered item cites a grounded reference issued by
  a check.
- `binding_never_widens` (existing), restated over `answered_under`.

**Mutants** (each must be killed, and each is listed under "Caught by" on
the laws page):

| Mutant | Breaks |
|---|---|
| `default-ignored`: `need(true, false, false) = Any` | `need_spec`, `need_implements` |
| `default-loosens-named`: `need(true, false, true) = Own` | `own_default_keeps_named`, `own_default_narrows` |
| `other-is-named`: `relate(true, Other) = Named` | `relate_spec`, `other_item_never_answers`, `relate_implements` |
| `takes-ignored`: `takes` returns true | `takes_spec`, `untaken_never_answers`, `takes_implements` |
| `look-read-as-check`: `takes` reads `check` for `Look` | `takes_spec` |

**The `next:` line needs no kernel.** A reference is proposed only when
`answered_under` holds of it alone, so every proposed reference is a
witness of law P (`answered_iff_witness`). The chooser is rendering.

**Tested and unproved:**

- Reading `takes`, `evidence` and `agent:<profile>` entries, with
  `kb lint` diagnostics (`gate/checklist/evidence.rs`).
- Classing a reference by issuer from the branch
  `gate/ground.rs` `resolve` already takes: a token or locator is
  `Citation`; `gate:<id>` or a gate receipt is `Check` when it grounds as
  `Grounded` and `Statement` when it grounds as `Attested`; a statement
  file is `Statement`; an observation is `Look`; `delivery:` is `Report`.
- Reading the agent of a report from its invocation record, and who a
  look or a report was made for.
- The `next:` line: tested by running the printed command in the fixture
  and asserting the item is then covered.

**Referent, universe, site.** The word `covered` keeps its register row.
No new word claims all or none. The sites are unchanged: `gate cover` at
write time, `gate status` on every read.

## Summary

A checklist item is covered by citing references. Today any grounded
reference answers any item unless the item is listed in `own_evidence` or
`evidence_from`, and a look the agent recorded itself grounds exactly as
a gate's receipt does. A week of field use showed the result: one
self-written look backing 14 gates, 77 of 337 supported rows resting on a
note with no command behind it, and a review checklist covered six times
from the work of an agent that was not the reviewer.

Law P is added to the calculus and `bind` is linked to it. Then a
checklist definition may say:

1. `takes = [...]`: the issuers whose references can answer an item.
   Absent: all five, as today.
2. `evidence = "own"`: every item that names no evidence of its own is
   treated as listed in `own_evidence`.
3. `evidence_from` entries of the form `agent:<profile>`: the item takes
   a report bound to a prepared invocation of that profile.
4. And an owed item's `next:` line names the reference that would answer
   it, or the one command that would make such a reference.

Nothing is added to a cover row, an observation or a receipt. No
reference changes how it grounds. What a harness reported about a session
(its `agent_type`) stays in the guarded tier
([session ledger](2026-11-27-session-ledger.md)) and never enters a
checklist's standing.

## Motivation

Reported from a week of daily agent work on v0.6.0-dev.31:

- 108 of 337 supported rows shared an observation across gates. One note
  backed 14 gates.
- 77 supported rows rested on a look with no command behind it.
- A self-review checklist was covered six times from the work of a
  general-purpose or research agent, not the review agent.

Checked on `main@8ec04f20`:

- `own_evidence` and `evidence_from` name declared items only
  (`gate/checklist/allowed.rs:24-55`, `evidence.rs:28-66`).
- `evidence_from` takes gate IDs only: each word after the item must be a
  slug (`evidence.rs:50`).
- An `ok` look of a kind with no declaration embeds a citation that never
  ages (`docs/guide/gates.md`, "Observations as evidence"), so
  `observe --source note --locator "checked it" --status ok` grounds for
  ever, as `Grounded`, the word a passing receipt gets
  (`core/src/ground.rs` `of_observation`). The conformance theorems model
  a look and a report as class `checked`
  (`proofs/Writfold/Conform/EvidenceGround.lean:141`, `:174`): what is
  checked is the look's embedded citation, or that the report is bound
  and ready. A policy over standings cannot tell them from a receipt.
- A report prepared `--for` an item answers it under `own_evidence`
  whichever profile produced it (`gate/checklist/bound.rs:52-72`).
- The need of an item (`evidence.rs:76-84`) and the binding of a
  reference (`bound.rs` `classify`) are decisions made outside the
  kernel, and the four `bind` functions are outside the calculus.
- `bound:` lines report a shared reference and decide nothing
  (`bound.rs:1-9`).

## Behaviour

### `takes`

```toml
# .writfold/gates/review.toml
schema = "writfold-gate/1"
id = "review"
version = 2
class = "checklist"
scope = ["src/**"]
items = ["errors: errors are handled or propagated", "tests: changed behaviour has a test"]
takes = ["check", "report"]
```

One or more of `check`, `citation`, `report`, `look`, `statement`, each
once. It applies to `supported` rows. A `none-found` row cites looks by
definition and is not narrowed by `takes`; a checklist that takes no
`look` and lists items in `none_found` is a `kb lint` warning
(`policy.none-found-untaken`).

`gate cover` refuses, exit 3, nothing written:

```text
review.errors takes evidence issued by a check or a report (takes @.writfold/gates/review.toml:8): runs/run-…/observed/20261129T101500Z-3fa2c1.json is a look
```

On a read, a row whose only answering references are of an untaken issuer
is `stale`, with `why: the checklist no longer takes a look (takes @…:8)`.

### `evidence = "own"`

```toml
evidence = "own"
evidence_from = ["tests: unit"]
```

Every item with no `evidence_from` entry and not in `own_evidence` needs
evidence of its own: a look recorded `--for` it, or a report prepared
`--for` it. `tests` keeps taking only `gate:unit`. An item added later is
covered by the default without anyone editing a list.

Under `evidence = "own"` a look or a report made for one item answers no
other item (`own_is_unshared`). A gate named in `evidence_from` can still
answer several items, on purpose. `max_shared` is not built.

### `evidence_from` naming an agent profile

```toml
evidence_from = ["errors: agent:reviewer", "tests: unit agent:reviewer"]
```

A word of the form `agent:<id>` names an agent profile
(`.writfold/agents/<id>.toml`). The item then takes a `delivery:`
reference that grounds (ready, live, passing `invocation.bound`) and
whose invocation record names that agent, unless the report was prepared
`--for` another item. `kb lint` reports a profile that is not defined
(`ref.undefined`).

```text
review.errors takes evidence from agent:reviewer (evidence_from @.writfold/gates/review.toml:9): delivery:20261129T101822Z-91ab0c is a report of general-purpose
```

A look or a note that names the reviewer is not a report. It is refused
for an item that names `agent:reviewer`, whatever it says.

What this judges: tracked records. What it does not judge: which harness
agent type ran the package ([agents](../guide/agents.md)).

### The guarded-tier companion (no new mechanism)

A team whose reviewer is spawned by the harness's own tool gets, from the
[session ledger](2026-11-27-session-ledger.md) (#186):

```toml
# .writfold/guards/review-needs-reviewer.toml
schema = "writfold-guard-rule/1"
id = "review-needs-reviewer"
event = "pre-tool-use"
commands = ["writfold kb gate cover review"]
require = ["saw:spawn:reviewer"]
saw_by = "session"
action = "deny"
description = "cover the review checklist only after the harness reported a reviewer spawn"
```

That fact is of class `reported` (`Calculus.Event.cls`,
`reported_never_met`): it can hold a call back and can never meet a gate.
The two tiers answer different questions and neither is promoted into the
other.

A reviewer the harness spawns can also carry a bound report, on main
today: prepare the invocation first, hand the package directory to the
harness's own spawn, and deliver with `--invocation` (the recipe of
#235). [The guard, second round](2026-11-29-guard-second-round.md) adds
the refusal at the right moment: a spawn of that agent type waits for
the prepared invocation (`invocation.prepared:<profile>`).

### A `next:` line that names what would answer

Today an owed item prints
`next: writfold kb gate cover review errors supported REF… --by WHO`
(`gate/checklist/show.rs:115`), and a guard refusal prints `<item>` as
well (`gate/policy.rs:96`). The reported cost was 8 blind retries and 36
`--help` calls.

For the first owed item, `gate status`, `gate cover`'s refusals, `plan
status`, the session-start plan position and a guard refusal print one of:

| The item | `next:` |
|---|---|
| has a reference that answers it (law P) | `writfold kb gate cover review errors supported <that reference> --by WHO`, with up to three such references and `(+N more)` |
| names a gate that is not met | that gate's own `next:`, then the cover line |
| names an agent and has no report | `writfold kb agent prepare reviewer --input FILE --out DIR --for review.errors` |
| needs its own evidence and has none | `writfold kb observe --source KIND --locator TEXT --status ok --for review.errors`, when the checklist takes a look |
| takes any reference and has none made for it | the cover line with `REF…`, and one line `refs: gate:<id>, a look of this run (runs/<run>/observed/…), a citation token, or delivery:<candidate>` |

A reference is never proposed because it is merely present in the run.
With no `own_evidence`, `evidence_from` or `evidence = "own"`, nothing is
proposed beyond the forms, because any choice would be Writfold picking
evidence for the agent.

`--by`: at a guard site that knows the actor (after #186), the line
prints `--by agent:<actor type>`. Everywhere else it prints `--by WHO`.
`--by` stays text recorded as given.

Placeholders left in any `next:` line come from one closed list (`TEXT`,
`FILE`, `DIR`, `URL`, `KIND`, `WHO`), and a test over every golden
refuses any other.

### What an existing setup can notice

- After the calculus slice: nothing. Every golden is byte-identical.
- After the wiring: nothing without the new keys. New keys `takes`,
  `evidence`; `agent:<id>` words in `evidence_from`. Each joins the
  definition's canonical lines only when written.
- New refusal texts at `gate cover`; a new `why:` on a stale row.
- `next:` lines for checklist items change text when an answering
  reference exists.
- `--json`: an item row gains `"takes": [...]` when the key is written,
  and each cited reference gains `"issuer"`.
- `gate status` gains `shared=N` in its trailer and `--json`. Report only.

## Design

- `Spec` gains `takes: Takes` and `default_own: bool`. `evidence.rs`
  `check` calls `bind::need`.
- `Item::from` becomes a list of `Named::Gate(id)` or `Named::Agent(id)`.
- `bound.rs` `classify` gathers `names` and `made_for` and calls
  `bind::relate`.
- `ground.rs` `Resolved` gains `issuer`, set in each branch of `resolve`.
  It is not written to the cover row.
- Canonical lines: `takes=[…]` in the order check, citation, report,
  look, statement; `evidence="own"`.
- Size budgets: `generated.rs` is at 387 of 400 lines, `cover.rs` at 383,
  `judge.rs` at 371. The `next:` chooser goes in a new module.

No protocol changes: no new file is written, and no write gains a step.
No TLA+ model.

## Compatibility and reversibility

An older binary refuses a definition with `takes` or `evidence` as it
refuses any unknown key, and refuses `agent:reviewer` as "not a gate ID".
The gate then reads `invalid` there. A team rolls the keys out after its
machines have the release. Removing the keys restores today's behaviour.

## Alternatives

- **Stamp each observation and cover row with the hook's `agent_type`**
  (as asked). A verb run in the agent's shell is not shown the event;
  only the hook is. And the value is of class `reported`: by
  `reported_never_met` no policy takes it. It stays in the session
  ledger, where a guard can use it.
- **`evidence_kinds = ["delivery:reviewer-report"]`** (asked in the
  follow-up report, so that a note naming the reviewer grounds nothing).
  It is `takes = ["report"]` with `evidence_from = ["errors:
  agent:reviewer"]`: the issuer and the profile, the two things law P
  already tells apart. No third key.
- **`agent prepare --adopt-spawn`** (asked in the follow-up report): an
  invocation recorded from a harness `spawn` event after the work.
  Declined for the reason the first alternative is: the event is of
  class `reported`, and a record written from it would carry it into
  `invocation.bound`, a mechanical pass (`class_never_promoted`).
- **`max_shared = N`.** A count cannot tell one test run answering three
  items from one note answering fourteen. `own_is_unshared` proves the
  second case cannot stand under own evidence. A team that still wants a
  ceiling reads `shared=N` from `gate status --json`.
- **A field on the look saying whether a command was behind it.** The
  recorder would fill it in. The issuer is read from the reference's
  form, which the recorder cannot choose (`issuer_never_promoted`).
- **Give a look the class `attested` in the calculus.** The more faithful
  model; it would change the standing word stored in every row that cites
  a look. Unresolved question 1.
- **Per-knob kernels with no law** (the first draft of this RFC). The
  four existing `bind` functions are already outside the calculus; three
  more would have joined them.
- **Do nothing; list every item in `own_evidence`.** Works today and is
  the interim advice. It fails open on the next item added.

## Evidence and tests

- The calculus builds (`lake build`), the axiom audit passes, the laws
  page is regenerated, `LAW_COVERAGE` has no remainder.
- Kernel tests for the three tables; claims for every new theorem with
  the mutants above.
- `crates/writfold-kb/tests/gate_issuers.rs`, `gate_evidence_default.rs`,
  `gate_evidence_agent.rs`, `gate_next_lines.rs`: as listed in #232 to
  #234.
- Every existing checklist golden is byte-identical without the keys.
- Guides: [gates](../guide/gates.md), [policy](../guide/policy.md),
  [agents](../guide/agents.md), [research](../guide/research.md),
  [adopting](../guide/adopting.md), [assurance](../guide/assurance.md),
  changes.md.

## Rollout

1. **v0.6.0-dev.36, #231 (law and kernels):** law P in
   `proofs/Calculus/Evidence.lean`; the `bind` kernel with `need` and
   `relate` moved in from `writfold-kb`; link theorems; `laws.toml`; the
   laws page; mutants; the milestone's claims run. No behaviour change.
2. **#232:** `evidence = "own"` and `takes`.
3. **#233:** `agent:<profile>` in `evidence_from`.
4. **#234:** the `next:` lines.
5. **#235:** the recipe for a reviewer the harness spawns (documentation
   and a test).

Steps 2 to 5 touch no file under `crates/writfold-core/` or `proofs/`. If
one finds that a kernel must change, the change goes back through #231's
law first, and the claims run is taken again.

## Unresolved questions

1. **Owner, for review:** should an `ok` look stand as `attested` rather
   than `checked` in the calculus? *Default: no change now; `takes` is
   the policy, and `Issuer.cls` records the mapping as built.*
2. **Owner, for review:** `--by agent:<actor type>` printed at a guard
   site. *Default: yes; it is text, recorded as given.*
3. One report per item for an agent-named item. *Default: a named report
   may answer several items that name its profile, reported as
   `!shared`; a team that wants one per item prepares with `--for`.*

## Decision log

- 2026-11-29: drafted from asks 2, 3 and 7a of the field feedback on
  v0.6.0-dev.31, after checking each claim against `main@8ec04f20`.
  Accepted under the owner's standing acceptance of 21 November 2026; not
  yet reviewed by the owner. Declined as asked: a harness `agent_type`
  stamped into tracked rows, and `max_shared`.
- 2026-11-29: restructured on the owner's direction that the calculus
  comes first: one law (P) for the class, the existing `bind` functions
  linked to it instead of new functions declared out, and the law and
  kernels in a milestone ahead of the wiring.
- 2026-11-29: groomed with the plan for the same team's follow-up
  report. Its ask 3 (`evidence_kinds`, a report and not a mention) is
  this law, with no new key; `agent prepare --adopt-spawn` is declined
  with the reason `agent_type` in tracked rows is. The law issue is the
  first of v0.6.0-dev.36 (#231), and the wiring follows that milestone's
  claims run (#232 to #235).
- 2026-11-30: the law and its kernels landed (#231, v0.6.0-dev.36); no verb, flag, output or format changes. Amended while proving: (1) `need` is linked to a new `Calculus.Binding.need` (the table), with the laws `need_default_narrows` and `need_default_keeps_named`, rather than to `Want.inf`: an item both listed and named is `Own`, which is not a meet. (2) `bind.Bound` is a word onto a new `Calculus.Tie` (`Tie.of named aim`, made for another wins over being named) and `answers` is stated over it; `bind.Issuer` and `bind.For` are words onto `Calculus.Issuer` and `Calculus.Aim`. (3) `takes_implements` and `answers_implements` name `Calculus.answers` through a reference read back from its tie (`tieCited`). (4) Added `attested_only_statement`, `bound_mono`, `answered_is_search`, `issuers_top`, `tie_other_wins` and `tie_named_needs_naming`; `own_default_narrows` is stated over the model (`answersB`). (5) Mutants: the five named here, `answered-under-ignores-takes`, and nine Calculus mutants. `writfold-kb` now takes an item's need from `bind::need` (with `default_own = false`) and a reference's tie from `bind::relate`, and judges `answered_under` with every issuer taken; each reference is classed by issuer from its form (`bound.rs` `issuer`), read by nothing until `takes` is wired (#232). LAW_COVERAGE judged=125 declared_out=161 remainder=0 of 286 (was 119, 163 of 282).
- 2026-11-30: `takes` and `evidence = "own"` wired (#232), no change under `crates/writfold-core/` or `proofs/`. The none-found warning is a `kb lint` policy warning (`defs/lint_policy.rs`), not a parse warning, and is issued as `value.conflict` with warning severity: the closed code list lives in `writfold_core::diag`, and this issue changes nothing under `crates/writfold-core/`, so the dedicated code `policy.none-found-untaken` comes with the next core change. A row whose answering references are of issuers `takes` leaves out is refused with the issuer named; on a read it is stale, and since `takes` joins the digest the first read after adding it says "the definition changed"; a row under an unchanged definition says `the checklist no longer takes a look (takes @…)`. `shared=N` is a trailer count present only when not zero, so a status with no shared reference is byte-identical.
- 2026-11-30: `evidence_from` naming an agent profile wired (#233), no change under `crates/writfold-core/` or `proofs/`. A cited report's `names` is true when its invocation record's agent is one the item names (`bound.rs` `profile`), and the tie is `bind::relate`, so a report prepared `--for` another item is `Other` whatever profile made it. A report of another profile is refused with the profile named before the general refusal; `ref.undefined` comes from `defs/lint_agents_from.rs`.

- 2026-11-30: the `next:` line wired (#234), no change under `crates/writfold-core/` or `proofs/`, in a new module `gate/checklist/propose.rs`. Candidates are the run's gates (`gate:<id>`), its looks recorded `--for` the item and its delivered reports; each is grounded as `gate cover` grounds it and kept only when `answered_under` holds of it alone. A gate the item's newest row stood on, when not met, is proposed as the gate's own command (the `unit` went stale case). Not built here: `--by agent:<actor type>` at a guard site (the guard's refusal of `gates.met` names `gate status`'s lines, which print `WHO`); `gate waive`'s refusal names `gate status` instead of an item it cannot judge.
