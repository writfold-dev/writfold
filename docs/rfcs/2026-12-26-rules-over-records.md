---
rfc: "2026-12-26-rules-over-records"
title: "Rules over records: one proved core for the ontology, named properties first, and a surface that elaborates into it"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: https://github.com/writfold-dev/writfold/issues/1733
milestone: null
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-26-one-vocabulary-one-graph"
  - "https://github.com/writfold-dev/writfold/issues/1660"
---

# RFC: Rules over records

From an outside read of the ontology, each claim tested on v0.6.0-dev.91.7.1
and dev.91.7.2. The read said the vocabulary cannot express real ontologies,
that it should reach "stratified Datalog, which is PTIME", and that a small
schema language reads better than the TOML. This page is the first thing to
read; the rest of the RFC says what holds, what the core is and how it gets
there. Two RFCs stand beside it:
[the surface](2026-12-26-a-surface-for-the-vocabulary.md) (the languages
studied, the experiment, the parser) and
[the record format and the layout](2026-12-26-record-format-and-layout.md).

## The same eight cases in four notations

The domain is the one of the [ontology ladder](../guide/ontology-ladder.md).
Four columns for each case:

- **Today**: what v0.6.0-dev.91.7.2 reads, or "cannot be said" with what was
  run.
- **Fuller TOML**: the best TOML this RFC can design: several declarations
  in a file, inline tables, and rules as named shapes with no formula.
- **Alloy 6**: as an Alloy user would write it. Alloy searches for
  instances within a bound; the note under each says what does not carry
  over.
- **Proposed**: the candidate language of the surface RFC. It is a
  candidate: whether it replaces the TOML is decided by the experiment
  there, and nothing in steps 1 to 3 of this RFC depends on it.

### 1. A kind under a parent, with fields; the parent is never a record's kind

Today (two files; "abstract" cannot be said in a kind file, so it is a gate
of its own, whose query was run and is violated correctly by a record of the
parent kind):

```toml
# .writfold/vocabulary/kinds/workload.toml
schema = "writfold-asset-kind/1"
kind = "workload"
description = "Anything that runs"
required = ["owner"]
```

```toml
# .writfold/vocabulary/kinds/service.toml
schema = "writfold-asset-kind/1"
kind = "service"
description = "A deployed process with an API"
is_a = "workload"
lifecycle = "service"
required = ["locator"]

[field.locator]
type = "string"

[field.criticality]
type = "string"
enum = ["low", "medium", "high"]

[field.latency_budget_ms]
type = "integer"
minimum = 0
maximum = 60000
```

```toml
# .writfold/gates/no-bare-workload.toml
schema = "writfold-gate/1"
id = "no-bare-workload"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["writfold", "kb", "find", "--where", "kind:workload", "--expect", "none"]
scope = [".writfold/vocabulary/**", "inventory/**"]
description = "workload is never a record's own kind"
```

Fuller TOML:

```toml
[kind.workload]
description = "Anything that runs"
abstract = true
required = ["owner"]

[kind.service]
description = "A deployed process with an API"
is_a = "workload"
lifecycle = "service"
required = ["locator"]
field.locator = { type = "string" }
field.criticality = { type = "string", enum = ["low", "medium", "high"] }
field.latency_budget_ms = { type = "integer", minimum = 0, maximum = 60000 }
```

Alloy 6 (`Int` is a machine integer of the scope's bit width, so 60000
needs `for 17 Int`; a `String` must be one of the literals in the model):

```alloy
abstract sig Workload { owner: one Team }
enum Criticality { Low, Medium, High }
sig Service extends Workload {
  locator: one String,
  criticality: lone Criticality,
  latencyBudgetMs: lone Int
}
fact { all s: Service | all n: s.latencyBudgetMs | n >= 0 and n <= 60000 }
```

Proposed:

```text
abstract kind workload "Anything that runs" {
  owner: text
}

kind service is workload "A deployed process with an API" {
  lifecycle service
  locator: text
  criticality?: "low" | "medium" | "high"
  latency_budget_ms?: int 0..60000
}
```

### 2. A lifecycle, a change that needs a gate, and what must stay true of it

Today (built; the invariants are decided on the table, with a path printed
when one breaks):

```toml
# .writfold/vocabulary/lifecycles/service.toml
schema = "writfold-lifecycle/1"
lifecycle = "service"
states = ["planned", "active", "deprecated", "retired"]
edges = ["planned -> active", "active -> deprecated", "deprecated -> active", "deprecated -> retired"]
past = ["active -> retired"]
final = ["retired"]

[needs]
"deprecated -> retired" = ["gate:decommission"]

[invariants]
never = ["retired -> active"]
reaches_final = ["*"]
```

Fuller TOML: the same lines under `[lifecycle.service]`,
`[lifecycle.service.needs]` and `[lifecycle.service.invariants]`. This is
the case TOML already says well.

Alloy 6 (a change on the record and a change that needs a gate have no
counterpart; `check` explores traces up to a number of steps, where
Writfold decides the table exactly):

```alloy
enum State { Planned, Active, Deprecated, Retired }
sig Service { var state: one State }
pred change[s: Service] {
  s.state -> s.state' in Planned->Active + Active->Deprecated
    + Deprecated->Active + Deprecated->Retired + Active->Retired
}
fact { always all s: Service | s.state' = s.state or change[s] }
assert retiredStays { always all s: Service | s.state = Retired implies always s.state = Retired }
check retiredStays for 5 but 10 steps
```

Proposed:

```text
lifecycle service {
  planned    -> active
  active     -> deprecated
  deprecated -> active
  deprecated -> retired    needs gate decommission
  active     -> retired    on record
  final retired
  never retired -> active
  all reach final
}
```

### 3. At most one primary writer per database

Today: only by turning the relation round, so that the counted end is the
`from` end (ran: the second writer is refused at `record link`). A relation
that reads the natural way, service to database, cannot be counted at its
`to` end.

```toml
# .writfold/vocabulary/relations/primary-writer.toml
schema = "writfold-relation/1"
relation = "primary-writer"
description = "The one service that writes a database"
from = ["database"]
to = ["service"]
each_from = "at-most-one"
```

Fuller TOML:

```toml
[relation.writes]
description = "A service that writes a database"
pairs = ["service -> database"]
each_to = "at-most-one"
```

Alloy 6:

```alloy
sig Service { writes: set Database }
fact { all d: Database | lone writes.d }
```

Proposed:

```text
relation writes: service -> database "A service that writes a database" {
  at most one source per target
}
```

### 4. No dependency cycles

Today: cannot be said. Ran: `api depends-on web` and `web depends-on api`,
and `kb vocab check` prints `vocabulary=conforms`. `kb path api api` answers
"a shortest path of 0 hop(s)", which is right and is no cycle check.

Fuller TOML:

```toml
[relation.depends-on]
description = "What a workload needs to work"
pairs = ["workload -> workload"]
acyclic = true
```

Alloy 6:

```alloy
fact { no w: Workload | w in w.^dependsOn }
```

Proposed:

```text
relation depends-on: workload -> workload "What a workload needs to work" {
  acyclic
}
```

### 5. Decommission, over the whole KB: nothing still in service depends on a retired workload

Today: only for one record at a time, as a gate bound to a record. The
standing rule cannot be said: `--where` has no way to speak of the record at
the far end of a link (ran: `out:depends-on[state:retired]` is refused at
its column).

```toml
# .writfold/gates/decommission.toml
schema = "writfold-gate/1"
id = "decommission"
version = 1
class = "mechanical"
timeout_seconds = 60
argv = ["writfold", "kb", "find", "--where", "out:depends-on=@record !state:retired", "--expect", "none"]
scope = [".writfold/vocabulary/**", "inventory/**"]
description = "nothing that is still in service depends on this record"
```

Fuller TOML (a named shape: forbid a link whose two ends match):

```toml
[rule.no-live-use-of-retired]
description = "Nothing still in service depends on a retired workload"
forbid = "depends-on"
from = "is:workload !state:retired"
to = "is:workload state:retired"
```

Alloy 6:

```alloy
fact { no a, b: Workload | b in a.dependsOn and a.state != Retired and b.state = Retired }
```

Proposed:

```text
rule no-live-use-of-retired "Nothing still in service depends on a retired workload":
  no a: workload, b: a.depends-on | a.state != retired and b.state = retired
```

### 6. A join over two fields: a service and a database it depends on are in the same environment

Today: cannot be said. A field is compared with a literal, never with the
field of another record.

Fuller TOML (the shape gains one key):

```toml
[rule.same-env]
description = "A service and a database it depends on share an environment"
forbid = "depends-on"
from = "is:service"
to = "is:database"
differ = ["env"]
```

Alloy 6:

```alloy
fact { all s: Service, d: s.dependsOn & Database | s.env = d.env }
```

Proposed:

```text
rule same-env "A service and a database it depends on share an environment":
  all s: service, d: s.depends-on | d is database implies s.env = d.env
```

### 7. A kind of Writfold's own records: a decision with a field of the project's, and a rule about it

Today: cannot be said. The vocabulary judges assets and relationships only
(ran: `find --where 'is:decision'` is refused, `kind "decision" is not
declared`).
[One vocabulary, one graph](https://github.com/writfold-dev/writfold/pull/1727)
opens the built-in kinds to declared fields and to `find --where`; the rule
needs the far end and is this RFC's.

Fuller TOML:

```toml
[kind.decision]              # built in: only fields are added
field.risk = { type = "string", enum = ["low", "high"] }

[rule.no-accepted-on-retired]
description = "No accepted decision references a retired asset"
forbid = "references"
from = "is:decision state:accepted"
to = "is:asset state:retired"
```

Alloy 6:

```alloy
sig Decision { references: set Asset, risk: lone Risk, state: one DecisionState }
fact { no d: Decision, a: d.references | d.state = Accepted and a.state = Retired }
```

Proposed:

```text
extend kind decision {
  risk?: "low" | "high"
}

rule no-accepted-on-retired "No accepted decision references a retired asset":
  no d: decision, a: d.references | d.state = accepted and a.state = retired
```

### 8. A path with an exception: no public service reaches a restricted store except through a gateway

Today: cannot be said.

Fuller TOML (the shape gains a closure mark and one key):

```toml
[rule.public-through-gateway]
description = "A public service reaches a restricted store only through a gateway"
forbid = "depends-on+"
from = "is:service exposure=public"
to = "is:store classification=restricted"
not_through = "is:gateway"
```

Alloy 6:

```alloy
fact {
  no s: Service, r: Store | s.exposure = Public and r.classification = Restricted
    and r in s.^(dependsOn - (Gateway <: dependsOn))
}
```

Proposed:

```text
rule public-through-gateway "A public service reaches a restricted store only through a gateway":
  no s: service, r: store | s.exposure = public and r.classification = restricted
    and s reaches r over depends-on not through gateway
```

### What the page shows

Lines that are not blank, comments included, for the eight cases together:

| | Today | Fuller TOML | Alloy 6 | Proposed |
|---|---|---|---|---|
| Lines | 58, for the four cases it says or half says | 56 | 28 | 37 |
| Cases said in full | 2 of 8 (cases 1 and 2), 2 more by a detour (3, and 5 for one record) | 8 | 7 (case 2 without its gated and on-record changes; no descriptions) | 8 |
| Files | 6 | 1 | 1 | 1 |

- **The named shapes carry further than expected.** `acyclic`, `each_to`,
  `abstract` and one rule shape (forbid a link, or a path, between two
  filtered ends, with `differ` and `not_through`) say all eight cases in
  TOML with no formula. Of the nineteen rules found in the guides, the RFCs
  and the read ([the list](#the-nineteen-rules)), the shapes say eighteen.
- **Declarations are where the language reads better**: case 1 is 9 lines
  against 12 in the fuller TOML and 30 today (the gate included), and a
  field is one line that reads as "a key and what it takes".
- **Rules are where TOML strains**: `from = "is:service exposure=public"`
  is already a small language inside a string, and a rule outside the one
  shape (two hops, "or" between two links) has no TOML form at all short of
  a formula in a string.
- **Alloy's own syntax is not the candidate.** Its integers, strings,
  scopes and `check` commands belong to bounded search; its logic, a
  quantifier over a set and a join with a closure, is what carries over,
  and it is the core below.

## Summary

1. **The theory in the read is wrong in three places, and a smaller notion
   is the right target.** Stratified Datalog is not fixed-point logic and
   neither captures polynomial time on a KB without an order; a Kleene or
   Fitting fixed point is the wrong third value. The target stated here is
   **law Q**: a rule is a formula of Alloy's kernel logic (first-order,
   every quantifier over a kind, with the closure of a relation), evaluated
   on one finite KB of which parts may be unread. It always ends; a `yes` or
   a `no` holds in every KB that the unread parts could turn out to be; on a
   KB read whole it is the usual answer; hiding a file never flips an
   answer; a broken rule names its records. It is **sound and not
   complete**: it can answer `unknown` where the answer is in fact certain,
   and the RFC says when.
2. **Of the six gaps, four are real.** Abstract kinds and the properties
   of a relation (no cycles, a count at the `to` end) close with three keys
   and no rule language. A link judged at both ends, a field compared
   across a link and a path are real and need the core. Writfold's own
   records are real and are #1725's. Several parents and composed values
   are true and nobody has needed them. "No implication" is false.
3. **One core, proved once; everything else elaborates into it.**
   `rule::eval` in `writfold-core` over the instance, with `Calculus.Rule`
   above it. A draft of the calculus is checked by Lean beside this RFC: 31
   theorems, no `sorry`. The named properties and the rule shape are small
   formulas of it; a formula surface, if one comes, adds nothing to prove.
4. **N rules cost one read of the KB.** On 15,000 records a query gate run
   is 0.50 s, of which the query is 0.10 s. Ten rules as ten gates are 5 s;
   ten rules in one `vocab check` are one snapshot and about ten
   milliseconds of evaluation.
5. **One unreadable file should not turn every answer unknown.** Today it
   does: one broken relationship file makes 3,668 of 3,668 "has no link"
   answers undecided. The file's name gives its ends; the doubt can be one
   pair.
6. **The surface is a separate decision with an experiment.** Steps 1 to 3
   ship in today's TOML and are needed whatever the surface is.

This RFC **builds on**
[one vocabulary, one graph](https://github.com/writfold-dev/writfold/pull/1727)
(#1725) and replaces none of it: that RFC makes every record kind a subject
of the vocabulary and of `find --where`, and makes a `ref` field an edge.
This one starts where its alternatives stop: the far end of a link, the
closure, the properties of a relation, and the kernel under them.

## What the read claimed, and what holds

### The theory

| Claim | Verdict | Source |
|---|---|---|
| Codd: relational algebra says exactly the first-order questions | True for questions that do not depend on the domain; a quantifier over a kind is always such a question | Codd 1972; Abiteboul, Hull and Vianu, *Foundations of Databases*, ch. 5 |
| Immerman and Vardi: first-order logic with a least fixed point is polynomial time | Only on structures with an order. Without one it cannot say "an even number of records" | Immerman 1986; Vardi 1982; Libkin, *Elements of Finite Model Theory*, ch. 10 |
| Stratified Datalog is that fixed-point logic | False. Stratified programs are its existential fragment and strictly weaker; this corrected a claim of 1985 | Kolaitis, *The expressive power of stratified programs*, Inf. Comput. 90(1), 1991 |
| A three-valued Fitting or Kleene fixed point keeps the laws | Wrong tool. Fitting's fixed point leaves a pair on a cycle undefined, so it cannot say "no path"; its third value comes from the program. Ours comes from input that was not read | Fitting 1985; Van Gelder, Ross and Schlipf 1991 for the well-founded model, which is two-valued on a stratified program |
| Lifting to three values keeps "unknown never admits" | True in the form of certain answers: evaluate with what was read as a lower bound and what could be added as an upper bound | Libkin, TODS 41(1), 2016; Console, Guagliardo and Libkin, KR 2016; Torlak and Jackson, *Kodkod*, 2007, for partial instances with bounds |
| Cedar's evaluator is proved in Lean | The Lean model is proved; the Rust is tested against it by differential random testing, and the parser by round trips | *How We Built Cedar*, arXiv 2407.01688 |

The titles and results in the last column were checked against catalogue
pages and abstracts on 26 December 2026; chapter numbers are from memory.

So "PTIME-complete" is not a milestone that exists for an unordered KB, and
it would not be the right one: a language that captured polynomial time
would let a rule do arithmetic on record identifiers, which nobody asked
for and which no witness could explain.

### The six gaps, each run on the released binary

| Gap | True? | Who needed it | Smaller than a rule language? |
|---|---|---|---|
| 1. Several parents | True: `is_a = ["a", "b"]` is `key.type` | Nobody: no guide, RFC or field report asks; the read's own example is an invented service | Not taken. A second parent makes two lifecycles and two field tables meet; the present answer is a field (`pii = true`) and a rule about it |
| 2. Abstract kinds | True as a key (`key.unknown`) | The ladder's `workload` | Yes: a gate `kind:workload --expect none` does it today (ran); one key `abstract = true` says it where it belongs |
| 2. Disjoint kinds | Not a gap: a record has one kind and the kinds are a tree, so two kinds that are not on one line of descent are disjoint already | | |
| 3. No cycles | True, and real: a two-cycle conforms (ran) | Every dependency graph; the module order of this repository (`boundaries.toml`) is the same rule kept by other code | One key, `acyclic = true`, and one small kernel |
| 3. A count at the `to` end | True in that direction | "At most one primary writer" | Turning the relation round works today (ran); `each_to` is one key that reuses the proved `counted` |
| 3. Symmetric, inverse, sub-relation | True | Asked once and declined with a reason in [vocabulary from adoption](2026-12-22-vocabulary-from-adoption.md) (a second name for a relation read from its other end); no new case | Not taken |
| 4. Implication | False: "every A is B" is `A !B --expect none` (ran) | | A consequence with two parts is two gates |
| 4. "Or" | Half true: for `--expect none` it is two gates, with the witnesses in two listings; for `--expect some` it cannot be said | No case found | Not taken alone; the core has it |
| 4. The far end of a link, a field across a link, a path | True (ran). The growth rule sent such questions to SPARQL over an export that was removed on 18 December, so today they can be asked nowhere | The standing decommission rule; "no accepted decision references a retired asset" (#1725); "no service depends on a database another team owns" ([semantic core](2026-12-02-semantic-core.md), named there as the sentence that would reopen the question) | The rule shape, over the core |
| 5. Composed values | True as a type (`"object"` is `value.unknown`) | Nobody yet. Flat keys work (`slo_p99_ms`, ran); an undeclared object is `free` and passes | Not taken. If a case comes: a dotted key, `[field."slo.p99_ms"]`, judged by the present field kernel |
| 6. Writfold's own records | True | #1725 | That RFC |

A way round a rule was looked for and none was found. Probed on
dev.91.7.1: a relationship file that does not parse under `!in:`, a
lifecycle that does not read under `state:` and `out:R=ID`, an excess
count, a typed comparison, the abstract gate. Each kept law U.

### The nineteen rules

Every rule sentence found in the guides, the RFCs of 1 to 3 December, #1725
and the read, with what says it:

| Rule | Today | Named property | Rule shape | Formula only |
|---|---|---|---|---|
| Every service runs on a cluster | yes | | | |
| No service is without an owner | yes | | | |
| At most one owner per service | yes | | | |
| No record of a kind being phased out | yes | | | |
| High criticality needs a runbook and a monitor | yes, two gates | | | |
| A lifecycle's `never`, `through`, `reaches_final` | yes | | | |
| A cache is retired only when no live service caches in it | yes, per record | | | |
| Nothing in service depends on this record | yes, per record | | | |
| The parent kind is never a record's kind | yes, a gate | `abstract` | | |
| At most one primary writer per database | turned round | `each_to` | | |
| No dependency cycles | | `acyclic` | | |
| Nothing in service depends on a retired workload (standing) | | | forbid | |
| No accepted decision references a retired asset | | | forbid | |
| A production service does not depend on a staging database | | | forbid | |
| A service and its database share an environment | | | forbid, `differ` | |
| No service depends on a database another team owns | | | forbid, `differ` | |
| Every kernel crate is governed by an accepted decision | | | require | |
| No public service reaches a restricted store except through a gateway | | | forbid, closure, `not_through` | |
| Every workload is placed: an active one on a cluster, a retired one in an archive | | | | yes |

Eight are said today, three more by a named property, seven more by the one
rule shape, and one needs a formula. That last one is constructed for this
RFC (it is the example of what the evaluation cannot decide, below); no
user has asked for it.

## Law Q: what can be asked, and what an answer means

**The rules.** A rule is a formula over the records: an atom about one
record (its kind, its state, a field against a literal, as `find --where`
reads them), an atom about two (a live link of a relation, a field of one
equal to a field of the other), "the same record", `not`, `and`, "some
record", and the closure of a formula with two free records ("reaches").
`all`, `or`, `implies`, `no`, `at most one` and `acyclic` are written with
these. This is the kernel logic of Alloy, first-order logic with transitive
closure, and nothing else of Alloy. Every quantifier ranges over the
records, restricted by a kind, so a rule always names its universe (the
scope rule of #1725 holds by construction) and no rule needs a check for
safety or for strata: there is nothing to stratify.

**The KB as it was read** is a view: the records that read, three-valued
atoms, and one flag saying whether the list of records is whole. This is
Kodkod's partial instance: what was read is a lower bound, what the unread
files could add is the upper bound. A **completion** of a view is a KB with
nothing unread that agrees with everything the view decided.

**The theorems** (in the Lean draft beside this RFC; the names are the
draft's):

| Law | Statement | Draft |
|---|---|---|
| It ends | The evaluation is structural over the formula and a search bounded by the number of records over the closure; a rule with `k` quantifiers that are not over a link costs at most records to the power `k` | the kernel's totality, open |
| Sound | A `yes` holds in every completion and a `no` fails in every completion, under negation, under a quantifier and under the closure | `eval_sound` |
| Unknown never admits | A rule that was not decided lets nothing through | `unknown_never_admits` |
| Absence needs the whole | "No record" is said only of a whole list, and "no path" only over a whole list and with no path even through the links in doubt | `someT_no`, `reachT_no`, `acyclic_needs_whole` |
| Exact when whole | On a KB read whole no rule is undecided, so the answer is the two-valued one | `eval_whole` |
| Hiding never flips | A view that knows less (a file or a folder unread) answers the same or `unknown`: never the other answer, and never an answer where the fuller view had none | `hiding_never_flips` |
| A witness | A broken rule over every record names a record that breaks it; a relation said to have a cycle has one over links that are certain | `all_no_witness`, `cycle_is_witness` |

**What it is not: complete.** Soundness says a told answer is right. It
does not say that every certain answer is told, and no polynomial
evaluation can: certain answers of first-order questions over incomplete
data are coNP-hard in the size of the data in general (Libkin 2016). The
evaluation here is Kleene's, and it loses an answer when one doubt is used
twice. A case a user could meet:

> Every workload is placed: an active one has a cluster that hosts it, and
> one that is not active is in an archive.

`quay-api` has both links, each in its own relationship file, and its own
asset file has a merge conflict in it and does not parse, so its state is
not told. Whatever its state is, it is placed, so the rule certainly holds
of it. The evaluation says `unknown`: "active and hosted" is unknown, "not
active and archived" is unknown, and the "or" of two unknowns is unknown
(`lost_certain` in the draft is the bare form of this). The answer is still
honest: it is `unknown`, it names `quay-api.json` as the file not read, and
fixing the file settles it.

So the claim is three sentences, and "complete" covers none of them more
widely than this:

- on a KB read whole, a rule's answer is exact, and there the rules say
  every first-order question over the atoms (Codd), with closure;
- on a KB read in part, every told answer is certain;
- on a KB read in part, a rule whose evaluation uses each doubt once loses
  nothing (the known result for formulas that read each unknown once; not
  proved here, and stated in the claims register as not proved), and a rule
  that uses a doubt twice may say `unknown` where the answer is certain.

## Proof obligations

- **Calculus** (`proofs/Calculus/Rule.lean`, from the draft): `View`,
  `World`, `Completes`, `Hides`, the formula `F`, `eval`, `sat`, and the
  laws above. To add when it is linked: `un` and `bin` are the atoms of
  `Calculus/Where.lean` (`outAtom`, `inAtom`, `hasAtom`, `Query.holds`,
  `fitAtom`), so that a rule and `find --where` read a record alike
  (`rule_atom_is_where_atom`); `Hides` for a vocabulary is the one of
  [#1660](https://github.com/writfold-dev/writfold/issues/1660)
  (`Calculus/Hidden.lean`), reused and not restated.
- **Kernels** (`crates/writfold-core/src/rule.rs` and `rule/`):
  - `rule::eval(formula, view, env) -> Tri`, total, structural over the
    formula; the quantifier is a loop over the view's records.
  - `rule::reach(edges, start, goal, mode) -> Tri`: a search with the
    number of records as fuel, once over the certain links and once over
    the links not ruled out.
  - `rule::witness(formula, view) -> Binding`: the first binding that
    breaks a rule over every record, in ID order.
  - `rule::shape(shape) -> Formula`: a named property or a rule shape as
    its formula. Elaboration is in the kernel so that it is proved once.
  - `rule::cost(formula, sizes) -> Cost`: the bound a lint refuses on.
- **Theorems over the kernels:** `eval_is_calculus` (the kernel's word is
  `Calculus.Rule.eval`'s); `reach_computes` (with the fuel of the record
  count the search answers as `reachT`: a path found is a path, and a
  search that ends with no path over the links not ruled out has none);
  `witness_breaks` (the binding makes the body `no`); `shape_is_formula`
  for each shape, and for the two that exist already `each_to_is_counted`
  (the formula of `each_to` equals `Counted.counted` on the reversed links)
  and `acyclic_refuses_at_write` (a link that closes a cycle over certain
  links is refused, and a write is never refused on a doubt); `cost_bounds`
  (the work counted is at most the bound).
- **Mutants** (each in the draft as a small definition with the law it
  breaks, and each to be planted in the Rust):
  - negation that reads a doubt as a yes (`notBad`): breaks
    `not_keeps_unknown`, `eval_sound`;
  - "none" said of a list that is not whole (`someBad`): breaks `someT_no`,
    `absence_needs_whole`;
  - a record in doubt read as a "no" under a quantifier (`someLoose`):
    breaks `all_yes_whole`, `eval_sound`;
  - "no path" told from the certain links alone (`reachBad`): breaks
    `reachT_no`, `hiding_never_flips`;
  - a search that stops one round early: breaks `reach_computes`;
  - `each_to` counted on the `from` end: breaks `each_to_is_counted`;
  - a cycle refused at write over a link in doubt: breaks
    `acyclic_refuses_at_write`.
- **Tested and unproved:** building the view from the index (the reader),
  the lines a broken rule prints, the TOML keys, the lint's cost message.
  The reader is held to `Calculus.Instance` by the replay of
  `scripts/instance-replay`, extended to rules.
- **Referent:** a rule's subject is the snapshot `kb vocab check` reads
  (`kb=` and `identity=` in the trailer); a record in a witness is resolved
  as a link's end is (law R). The answer carries both identities, so a
  caller that judges again at another state can tell (asked for by the
  harness calculus).
- **Universe:** the records of the kinds the rule names, and the links of
  the relations it names; the remainder is printed as the files not read
  and the bindings not decided. One row per rule in the claims register.
- **Site:** `kb vocab check` and the vocabulary gate. A rule is one more
  member of `conforms`: a broken rule makes the word `misfit`, an undecided
  one `unknown`. `record link` judges `acyclic` and `each_to` before it
  writes and refuses only on a witness. No hook evaluates a rule; a hook
  reads the gate's receipt, as today.

**What is open in the draft**, with no `sorry` hidden: the kernel is not
written; the closure is stated with a path and not computed; the view is
given, not built from `Calculus.Instance`; counting is not tied to
`Counted`; completeness for rules that use each doubt once is not proved.
The file lists these at its end.

**Size, counted.** The read says "about 250 lines". The draft's definitions
are 82 lines of Lean, and the rest of its 476 lines are 31 theorems and
their comments. The kernel is estimated
at 350 lines of Rust (the formula and the view as slices 40, `eval` 90, the
lookup of a pair 30, `reach` 70, `witness` 40, `shape` 60, `cost` 20), and
the proofs over the extracted kernel at 600 to 900 lines, most of them
`reach_computes`. So 250 is the right order for the evaluator alone, and
the whole is about four times that. A general Datalog engine (safety,
strata, joins by a fixed point) would be two to three times this kernel and
is not needed: the closure is the only fixed point any of the nineteen
rules uses.

## Design

### Named properties (step 1, in today's files)

```toml
# .writfold/vocabulary/relations/depends-on.toml
acyclic = true          # no record reaches itself over live links of this relation
each_to = "at-most-one" # as each_from, counted at the other end

# .writfold/vocabulary/kinds/workload.toml
abstract = true         # no record has this kind as its own; a subkind fits
```

Each is a formula of the core and can be shipped before the core is, on
the kernels that exist: `abstract` is one more place judged by `placed`;
`each_to` is `counted` over the links read from their `to` end; `acyclic`
is the one new kernel, `rule::reach`, with `cycle_is_witness` and
`acyclic_needs_whole`.

```text
$ writfold kb vocab check
relationship rel:depends-on__web__api [explicit] web depends-on api @inventory/relationships/depends-on__web__api.json:4 !vocab=misfit
  vocab: depends-on is acyclic, and this link closes a cycle: api -> web -> api @.writfold/vocabulary/relations/depends-on.toml:6
$ writfold kb record link depends-on web api
writfold kb: refused: depends-on is acyclic; api already reaches web (api -> web), so linking web to api would close a cycle (.writfold/vocabulary/relations/depends-on.toml:6)
```

The cycle is printed as the path, checked by the proved `chain` before it
is printed, as `kb path` does. With a relationship file unread the answer
is `untyped` and names the file; a cycle over links that did read is still
a misfit, because it is a witness.

### Rules (step 3)

A rule lives in the vocabulary, has a name and a description, and is one of
two shapes (in today's TOML, one file per rule under
`.writfold/vocabulary/rules/`):

```toml
schema = "writfold-rule/1"
rule = "no-live-use-of-retired"
description = "Nothing still in service depends on a retired workload"
forbid = "depends-on"                # or "depends-on+" for a path of one hop or more
from = "is:workload !state:retired"  # clauses of find --where, about the near record
to = "is:workload state:retired"     # the same, about the far record
# differ = ["env"]                   # and the two records differ in this field
# not_through = "is:gateway"         # with "+": no inner record of the path matches
```

`require = "hosts"` with `from` and `to` is the other shape: every record
that matches `from` has a link to one that matches `to`. Both elaborate to
a formula by `rule::shape`. The clauses are the atoms `find --where` has,
read by the same reader, so a rule adds no atom and no second meaning.

What a broken rule says, and an undecided one:

```text
$ writfold kb vocab check
rule no-live-use-of-retired [violated] Nothing still in service depends on a retired workload @.writfold/vocabulary/rules/no-live-use-of-retired.toml:2
  breaks: api [active] depends-on db [retired] @inventory/relationships/depends-on__api__db.json:4
  breaks: 585 more; --rule no-live-use-of-retired lists them
rule same-env [unknown] A service and a database it depends on share an environment @.writfold/vocabulary/rules/same-env.toml:2
  undecided: web depends-on stg: web has no readable `env`
  not read: inventory/assets/web.json (does not parse, line 3)
# coverage=partial … vocabulary=misfit rules=2 held=0 violated=1 undecided=1 …
```

Each `breaks:` line is a binding: the records, the link that joins them
with its file and line. `kb vocab check --rule NAME` lists every binding,
by ID, with a cursor as any listing.

### The doubt one unread file makes

Today a relationship file that does not parse makes every absence in the KB
undecided. On 15,000 records, with
`inventory/relationships/depends-on__dat-06000__dat-07414.json` broken:

```text
$ writfold kb find --where 'is:service !out:depends-on'
# note: 3668 records could not be decided (a value or a declaration did not read); none is not told
# coverage=partial records=15107/15108 shown=0 … matched=0 undecided=3668 unreadable=1 …
```

Before the file broke, 3,668 services matched. The broken file is a link
between two databases. An asset file that does not parse does the same to
2,377 of 2,377 databases. This is sound and it is far too coarse: under
rules, one conflict marker in one file would turn every rule of the KB
`unknown`.

The remedy: **a relationship file's name is its triple.** `record link`
already names the file `<type>__<from>__<to>.json`. Make it the law of the
layout: a file under `inventory/relationships/` whose content does not say
the triple of its name is invalid (a misfit named by `kb lint --records`),
never a link of another triple. Then a file that does not read can only be
the link its name says, or nothing: one pair in doubt, with `whole` left
up. In the view it is `bin q a b = unknown` for that pair and no more.
The same for an asset: its file's stem is its ID, so an unreadable asset
file is one record with every atom in doubt. A name that does not parse as
a triple, an ID with `__` in it, or a folder that cannot be listed leaves
the doubt as wide as today. Law: `named_file_bounds_doubt` (the view built
with the named doubt is completed by every KB that agrees with what read
and gives that file any content its name allows). Mutant: the unread file
taken as no link (the doubt dropped).

With it, the case above answers 3,668 again, `coverage=partial`, and names
the one file.

### Cost, counted

Measured on a synthetic KB of 10,000 assets (6,000 services, 4,000
databases), 5,000 `depends-on` links and 50 decisions, v0.6.0-dev.91.7.1,
one process a verb, other work on the machine; the baselines of #1725 on
its 20,000 records are beside them.

| | Here | #1725's baseline |
|---|---|---|
| `index rebuild` | 0.80 s | 1.53 s |
| `index status`, the floor of a verb | 0.09 s | 0.11 s |
| `find --where 'is:service'` | 0.14 s | 0.14 s |
| `find --where 'is:service !out:depends-on' --expect none` | 0.12 s | |
| `vocab check` | 0.46 s | 0.46 s |
| `gate run` of that query | 0.50 s | |
| `gate run` of `argv = ["true"]`, the same scope | 0.40 s | |
| `gate run` of `argv = ["true"]`, a scope of the vocabulary only | 0.40 s | |

The work of each rule, from a prototype that reads the same index (Python,
so each time is an upper bound for a kernel in Rust):

| Rule | Work | Time |
|---|---|---|
| read records and live links once | 10,000 rows and 5,000 rows | 23 ms |
| forbid over one hop (case 5) | 5,000 links, two lookups each | 1.1 ms |
| a field across the hop (case 6) | 5,000 links | 0.8 ms |
| `acyclic` (case 4) | each link once: 5,000 | 2.3 ms |
| a path with an exception (case 8) | a search back from the far ends: 2,515 links | 1.7 ms |
| ten hop rules on one snapshot | 50,000 lookups | 4.8 ms |
| two quantifiers with no link between them | 2,770,801 pairs | refused by the lint, below |

- **Where it is faster than today.** A rule as a query gate is one gate
  run: 0.50 s, of which the child process that asks the query is 0.10 s and
  the gate run itself 0.40 s (twelve Git processes, the same for
  `argv = ["true"]`). The read's "the subprocess is the cost" is a fifth of
  it. The gain is elsewhere: **ten rules as ten gates are 5.0 s; ten rules
  in the vocabulary are one `vocab check`**, one snapshot and about ten
  milliseconds more, under one receipt of the vocabulary gate.
- **Budgets on the KB above.** `vocab check` with ten rules: no more than
  0.55 s (0.46 s today). `record link` on an acyclic relation: one search
  from the new link's far end, no more than 5 ms over what it costs now. A
  hook call, `find` without `--where`, a turn's start, a refresh and a
  rebuild: nothing added; a rule is read by `vocab check` and by the gate
  and by nothing else.
- **The bound.** `rule::cost` counts, for each quantifier, the links of the
  relation it walks or, when it walks none, the records of its kind. `kb
  lint` refuses a rule with two quantifiers that walk no link when the
  product of their kinds' sizes is above ten million, and a rule with three
  (`policy.cost`, with the product and the fix: join them by a relation).
  At run time the work limit of `WRITFOLD_KB_WORK` applies as it does to
  `path`: a rule cut by it is `unknown` with `reason=work-limit`, never
  `holds`.
- **SQL.** No rule is evaluated by SQL. The view is read from the index
  once, as `vocab check` reads its snapshot now, and the proved kernel
  judges every binding. If a later release wants candidates from the index
  for one anchored atom, as #1726 does for `find --where`, it is the same
  bargain: the index lists, the kernel judges, and the law is that a record
  left out would have been a `no` (`anchor_complete`), with the equality
  test of #1726. A second evaluator beside the proved one is what #1692
  found in 29 places and is not added here.
- **In process or as a gate.** Both. A rule is judged in process by
  `vocab check`; what makes its answer evidence is still the receipt of the
  vocabulary gate over the vocabulary and the records. The fixed 0.40 s of
  a gate run is its own finding (#1760).

### Built-in kinds: a prelude that shows, and a part that stays closed

#1725 lets a project add fields to the built-in kinds. What a project gains
from seeing them as declarations: `kb vocab` lists `decision`, `ticket`,
`investigation`, `signature`, `correction` and `runbook` beside its own
kinds, each `[built-in]` with its fields, its states and the relations it
is an end of, so that a rule and a query are written against something that
can be read; `kb vocab --json` carries them in the normal form.

What must stay closed, because a proved decision or a verb stands on it:

| Closed | Stands on it |
|---|---|
| A decision's states and its table (`draft` to `verified`, `superseded`), and that `superseded` names a successor | `decision::State`, `decision::step`; `why`, `status`, a `kind=proposal` citation's `state=` |
| A ticket's six words; an investigation's `concluded` | `status`, the tracker rows; `investigation::conclude` |
| Run, checkpoint and every create-new sort (`receipt`, `planEvent`, `pin`, `statement`, …) | law L and law T; they are not kinds of the vocabulary and no rule ranges over them |
| The names of the built-in fields and what they index (`references`, `assets`, `tickets`, `superseded_by`) | the edges of `context`, `impact`, `uses`, `timeline` |
| The ten built-in relation types' names | `record link`, the walk |

So a project may **add** a field, **add** a rule over a built-in kind, and
**narrow** a built-in field's values (an `enum` under the parent's, as a
subkind does today). It may not rename, remove, retype or re-order a
lifecycle of a built-in kind. In the calculus this is the law the
vocabulary already has, said of one more parent: a declaration only
withholds (`declaring_only_withholds`), and the built-in declaration is the
parent every extension is under (`extension_only_narrows`: every record
that fits the extended kind fits the built-in one). Mutant: an extension
that widens a built-in field's `enum`. Subkinds of a built-in kind are
#1725's open question and stay there.

### Core or harness

All of it is Core, and all of it works under Claude Code's hooks with no
harness: the kernel in `writfold-core`, the reader and the verbs in
`writfold-kb`, the answer through `kb vocab check` and the vocabulary gate.
The harness evaluates no rule. Where a harness verb depends on the KB it
sees a requirement of a site whose standing is a `Tri` that Core supplied,
folded into the site's `Decision` and carried into the authority as a
`rule` statement, which can only withhold (`project_only_narrows`,
`Calculus/Authority.lean`); a rule of the ontology never makes a call pass.
The ontology is a second closed core beside the harness's calculus, and the
seam is that one word with the identity of the snapshot it was said of.
Definitions under `.writfold/` (gates, tools, profiles, guard rules) stay
definitions and are not records a rule ranges over.

## The surface

Once rules exist, something has to carry a formula. Three honest options:

| | A. Named shapes in TOML, no formula | B. Rules in a language, declarations in TOML | C. Declarations and rules in one language |
|---|---|---|---|
| Says, of the nineteen rules | 18 | 19 | 19 |
| New grammar | none: the clauses are `find --where`'s | a formula grammar | a formula grammar and a declaration grammar |
| A person reads | one table per rule; the clauses are text in a string | two notations for one model: names declared in one, used in the other | one page |
| Costs | three keys and one schema | a parser, a printer, places for diagnostics | the same, and a new reader for what 4,500 lines read today |
| Its best case | every rule anyone has asked for, shipped first, nothing to maintain | none: it has the cost of C and the split of A | the model on one page; fields in one line each |

**Recommendation.** Ship A first: it is needed under every option (the
properties are declarations in any surface, and the shape is a formula the
core must hold anyway). Then decide between staying at A and moving to C by
the [experiment](2026-12-26-a-surface-for-the-vocabulary.md#the-experiment);
B is not worth having. If models write, repair and read the candidate no
worse than the TOML, adopt C for the vocabulary and its rules, and nothing
else: the first step of C is a printer (`kb vocab print`), which is useful
alone and is the one command that translates today's files.

**The strongest argument against C** is A's own row: eighteen of nineteen
rules with no grammar at all, and the record of this project, which has
twice built a language of its own (Weft, Splicery) and then removed it
from the product (#54). What is different here is weighed in the surface
RFC: those languages were written by an agent in every task, against tools
it knew; a vocabulary is written once and read often. That difference is
an argument, not a measurement, which is why the experiment decides.

**The growth rule.** The [growth rule](../writfold/vocabulary-grammar.md#the-growth-rule)
closed `find --where` to paths and joins and sent such questions to SPARQL
over the export. The export was removed on 18 December 2026 (#488), so its
second line points at nothing, and its trip-wire counts additions towards
"reading SHACL", which was declined the same day. This RFC replaces it with
one line: *a rule or a property is added only as a formula of the core,
with the rule sentence that needed it in the list above.*

## How it stands to the work beside it

- **[#1727](https://github.com/writfold-dev/writfold/pull/1727), one
  vocabulary, one graph: built on.** It owns the universe (every record
  kind), the scope rule, a `ref` field as an edge with an origin, declared
  fields on built-in kinds, `vocab draft`, #1726 and #1729. A rule's `bin`
  atom reads its edges of either origin (`origin_never_decides`), and a
  rule names a kind in every quantifier. This RFC is blocked on it for
  step 3 and not for steps 1 and 2.
- **Many writers, one KB** (a design beside this one): its measured merges
  decide the [record format](2026-12-26-record-format-and-layout.md); it
  owns `runs/` and the tracked proposals queue. It needs equal arguments to
  give equal bytes, which nothing here changes.
- **The harness's calculus:** the seam above. Nothing changes in `Tri`,
  `search`, `universal` or a gate's standing.
- **[#1660](https://github.com/writfold-dev/writfold/issues/1660), hiding
  never flips:** its `Hides` and `Kept` are for the vocabulary's files;
  `Calculus.Rule.Hides` is the same order for records and links and is to
  be stated over one definition when both land. Step 1 waits for #1660,
  which changes `countPlaces`.

## Compatibility and reversibility

Nothing is owed to an older binary. A vocabulary that uses none of the new
keys reads as it does today, with the same `identity=`. A KB with a cycle
in a relation it then declares `acyclic` becomes a misfit, which is the
point; `kb vocab check --if FILE` (#1729) shows it before the key is
written. Reverting drops the keys and the `rules/` folder; no record
changes.

## Alternatives

- **Stratified Datalog as the core**, as the read proposes. More to prove
  (safety, strata, a fixed point with joins), nothing more that any rule
  found needs, and a three-valued fixed point that needs care the closure
  does not. Declined.
- **Only the properties, no core.** It closes three gaps and leaves the
  standing decommission rule unsayable. It is step 1, not the end.
- **A filter on the far end in `find --where`** (`out:R[is:database
  state:retired]`), the follow-up #1727 names. It says cases 5 and 7 and
  grows the string grammar that the read rightly counts against the TOML;
  it has no place for `differ` or a path. The rule shape says the same and
  more, with the two filters in two keys. `find --where` stays as it is.
- **Each rule a query gate, as today.** Ten rules are ten gate runs and
  ten receipts, and a rule about two records cannot be asked.
- **Do nothing.** The ladder's fourth rung keeps its guardrails to one
  record and its links, and "no cycles" stays unsaid in a tool whose own
  repository keeps that rule by other code.

## Evidence and tests

The eight cases above as fixture vocabularies with a KB each, whole and
with one file broken; the nineteen rules as a table test (each said, or
refused with the reason); the replay against `Calculus.Rule` on generated
KBs with hidden files, checking `hiding_never_flips` on the binary; the
budgets as tests on the synthetic KB; the planted mistakes in
`laws/core_mutants.py`.

## Rollout

Each step ships alone. Nothing is accepted here: the owner takes the
studies together and one curation places them.

1. **`acyclic`, `each_to`, `abstract`** in today's files
   ([#1755](https://github.com/writfold-dev/writfold/issues/1755),
   [#1756](https://github.com/writfold-dev/writfold/issues/1756)). Small and
   useful by itself: the first closes the most common graph rule there is.
   `acyclic` brings `rule::reach` and its two laws and waits for a proof
   run; the other two reuse proved kernels. After #1660.
2. **The doubt of an unread file, bounded by its name**
   ([#1757](https://github.com/writfold-dev/writfold/issues/1757)). A proof
   run (`named_file_bounds_doubt`). Useful alone: `find --where` and
   `each_from` gain from it today.
3. **The core and the rule shape**
   ([#1758](https://github.com/writfold-dev/writfold/issues/1758),
   [#1759](https://github.com/writfold-dev/writfold/issues/1759)):
   `Calculus.Rule` linked, `rule::eval`, `rules/*.toml`, the lines of a
   broken rule. A proof run, with the mutants first. After #1727's edges.
4. **`kb vocab print`** and the experiment
   ([#1761](https://github.com/writfold-dev/writfold/issues/1761),
   [#1762](https://github.com/writfold-dev/writfold/issues/1762)): no
   decision logic; may ship at any time, also first.
5. **The surface, as the experiment says**, and the prelude's listing
   ([#1763](https://github.com/writfold-dev/writfold/issues/1763)).

Issues this makes needless or changes: the far-end filter named as a
follow-up in #1727 (said by the rule shape); the growth rule's second line
and trip-wire ([#1764](https://github.com/writfold-dev/writfold/issues/1764));
"counts above one, incoming direction" in the vocabulary guide's list of
what is not built (the incoming direction is `each_to`).

## Unresolved questions

For the owner, each with the default this RFC proceeds on.

1. **Is the core a formula evaluator (this RFC) or only the three
   properties?** Default: the core, after the properties.
2. **Does a broken rule make `vocabulary=misfit`, or is it reported beside
   it?** Default: it is one more member of `conforms`, so `misfit`: one
   word, one gate.
3. **Is a relationship file's name its triple, by law?** Default: yes; a
   file whose content disagrees with its name is invalid.
4. **Several parents and composed values.** Default: not taken until a
   project brings a case; the list above is where the case is added.
5. **The surface.** Default: the shapes in TOML now; the experiment, then C
   or stay.

## Sources

Checked on the web on 26 December 2026 through a tool that summarises
pages; quotations are as relayed. Marked *memory* where not fetched.

- Kolaitis, *The expressive power of stratified programs*, Information and
  Computation 90(1), 50-66, 1991: stratified programs are the existential
  fragment of fixed-point logic, which is strictly more expressive.
- Immerman, *Relational queries computable in polynomial time*, 1986, and
  Vardi, *The complexity of relational query languages*, 1982: the capture
  of polynomial time on ordered structures; parity is not definable
  without an order (as surveyed in arXiv 1403.6611).
- Fitting, *A Kripke-Kleene semantics for logic programs*, 1985; Van
  Gelder, Ross and Schlipf, *The well-founded semantics for general logic
  programs*, JACM 38(3), 1991 (*memory*).
- Libkin, *SQL's three-valued logic and certain answers*, TODS 41(1), 2016;
  Console, Guagliardo and Libkin, KR 2016 (as cited in the
  [semantic core](2026-12-02-semantic-core.md) report).
- Torlak and Jackson, *Kodkod: a relational model finder*, TACAS 2007
  (*memory*): partial instances as lower and upper bounds.
- *How We Built Cedar: A Verification-Guided Approach*, arXiv 2407.01688:
  1,673 lines of Lean model, 5,714 of proofs, 24,915 of Rust; the Rust is
  checked against the model by differential random testing.
- Alloy 6: `alloytools.org/alloy6.html` (`var`, the temporal operators, the
  horizon in steps).
- Runs: the v0.6.0-dev.91.7.1 and dev.91.7.2 release binaries on throwaway
  KBs; Lean 4 in the proofs image over the calculus of `main`.

## Decision log

- 2026-12-26: Drafted from an outside read of the ontology, with the runs
  and the Lean draft above. Left a draft: the owner accepts the studies of
  this day together.
