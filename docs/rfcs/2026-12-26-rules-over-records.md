---
rfc: "2026-12-26-rules-over-records"
title: "Rules over records: one proved core for the ontology, its reader proved with it, keywords first and rules in the vocabulary language"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-27
issue: https://github.com/writfold-dev/writfold/issues/1733
milestone: "v0.6.0-dev.92.1"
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
read: eight cases, in the notation the owner adopted on 27 December 2026
beside three others. The rest says what holds, what the core is, what was
wrong in the first draft, and how it gets there. Two RFCs stand beside it:
[the vocabulary language](2026-12-26-a-surface-for-the-vocabulary.md) (its
grammar, its reader, its editors) and
[the record format and the layout](2026-12-26-record-format-and-layout.md).

## The eight cases in the vocabulary language

Each case as it would stand in a file of `.writfold/vocabulary/`; a case
shows its own lines, not the whole vocabulary. The page is read by the
prototype reader beside the surface RFC, as are the two whole examples
there ([the harbor estate](2026-12-26-a-surface-for-the-vocabulary/harbor.vocab),
[this repository's own rules](2026-12-26-a-surface-for-the-vocabulary/writfold.vocab)).

```text
-- 1. A kind under a parent, with fields; the parent is never a record's own kind
abstract kind workload "Anything that runs" {
  owner: team via owned-by
}

kind service is workload "A deployed process with an API" {
  lifecycle service
  locator: text
  criticality?: "low" | "medium" | "high"
  latency_budget_ms?: int 0..60000
}

-- 2. A lifecycle: a change that needs a gate, one only recorded, an end state, a path that must not exist
lifecycle service {
  planned -> active
  active -> deprecated
  deprecated -> active
  deprecated -> retired needs gate decommission
  active -> retired on record
  final retired
  never retired -> active
  all reach final
}

-- 3. At most one service writes a database
relation writes: service -> database "A service that writes a database" {
  at most one source per target
}

-- 4. No cycle of dependencies
relation depends-on: workload -> workload "What a workload needs to work" {
  acyclic
}

-- 5. Nothing in service depends on something retired
rule no-live-use-of-retired "Nothing still in service depends on a retired workload" {
  no a: workload, b: a.depends-on | a.state != "retired" and b.state = "retired"
}

-- 6. A field compared across a link
rule same-env "A service and a database it depends on share an environment" {
  all s: service, d: s.depends-on & database | s.env = d.env
}

-- 7. A rule over Writfold's own records
extend kind decision {
  risk?: "low" | "high"
}

rule no-accepted-on-retired "No accepted decision references a retired asset" {
  no d: decision, a: d.references | d.state = "accepted" and a.state = "retired"
}

-- 8. A path with an exception
rule public-through-gateway "A public service reaches a restricted store only through a gateway" {
  no s: service, r: s.^depends-on not through gateway |
    s.exposure = "public" and r in store and r.classification = "restricted"
}
```

A word in quotes is a value; a bare word is a name: a variable, a kind, a
relation, or a field after a `.`. `s.depends-on` is the records `s` links
to, `^` is "over one hop or more", `&` is "and also of this kind". The
whole language is on
[one page](2026-12-26-a-surface-for-the-vocabulary/reference.md).

## The same eight cases in four notations

The domain is the one of the [ontology ladder](../guide/ontology-ladder.md).
Four columns for each case:

- **Today**: what v0.6.0-dev.91.7.2 reads, or "cannot be said" with what was
  run.
- **Fuller TOML**: the best TOML this RFC can design: several declarations
  in a file, inline tables, and rules as named shapes with no formula. Shown
  for comparison; it is not built.
- **Alloy 6**: as an Alloy user would write it. Alloy searches for
  instances within a bound; the note under each says what does not carry
  over.
- **The language**: the vocabulary language, adopted by the owner on 27
  December 2026. Its grammar, its reader and its reasons are in
  [the surface RFC](2026-12-26-a-surface-for-the-vocabulary.md); declarations
  are typed records, rules are Alloy's formulas.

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

The language:

```text
abstract kind workload "Anything that runs" {
  owner: team via owned-by
}

kind service is workload "A deployed process with an API" {
  lifecycle service
  locator: text
  criticality?: "low" | "medium" | "high"
  latency_budget_ms?: int 0..60000
}
```

The reference is one line and one link: `owner: team via owned-by` is the
`ref` field of #1725 that names its relation. A kind may have several
parents, `kind database is workload, audited { … }`, which today's `is_a`
refuses.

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

The language:

```text
lifecycle service {
  planned -> active
  active -> deprecated
  deprecated -> active
  deprecated -> retired needs gate decommission
  active -> retired on record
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

The language:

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

The language:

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

The language:

```text
rule no-live-use-of-retired "Nothing still in service depends on a retired workload" {
  no a: workload, b: a.depends-on | a.state != "retired" and b.state = "retired"
}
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

The language:

```text
rule same-env "A service and a database it depends on share an environment" {
  all s: service, d: s.depends-on & database | s.env = d.env
}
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

The language:

```text
extend kind decision {
  risk?: "low" | "high"
}

rule no-accepted-on-retired "No accepted decision references a retired asset" {
  no d: decision, a: d.references | d.state = "accepted" and a.state = "retired"
}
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

The language:

```text
rule public-through-gateway "A public service reaches a restricted store only through a gateway" {
  no s: service, r: s.^depends-on not through gateway |
    s.exposure = "public" and r in store and r.classification = "restricted"
}
```

"Through" is about the records between the two ends. A service that is
itself a gateway is judged like any other start, so a public gateway that
reads a restricted store directly breaks the rule as written; where that
is meant to be allowed, the rule says so (`s not in gateway and …`, as the
[harbor example](2026-12-26-a-surface-for-the-vocabulary/harbor.vocab)
does). The Alloy text above differs there: it drops every link out of a
gateway, the start's too.

### What the page shows

Lines that are not blank, comments included, for the eight cases together:

| | Today | Fuller TOML | Alloy 6 | The language |
|---|---|---|---|---|
| Lines | 58, for the four cases it says or half says | 56 | 28 | 41 |
| Cases said in full | 2 of 8 (cases 1 and 2), 2 more by a detour (3, and 5 for one record) | 8 | 7 (case 2 without its gated and on-record changes; no descriptions) | 8 |
| Files | 6 | 1 | 1 | 1 |

- **Declarations**: a field is one line that reads as "a key and what it
  takes"; case 1 is 10 lines against 12 in the fuller TOML and 30 today.
- **Rules**: a rule is a sentence with its records named. In TOML the
  same rule is a table whose `from` and `to` are small languages in
  strings, and a rule outside the one shape has no TOML form.
- **Alloy's formulas, not Alloy.** A rule here is what an Alloy user would
  write; `sig`, scopes, integers of a bit width and `check` belong to
  bounded search and are not taken.

## Summary

1. **The theory in the read is wrong in three places, and a smaller notion
   is the right target.** Stratified Datalog is not fixed-point logic and
   neither captures polynomial time on a KB without an order; a Kleene or
   Fitting fixed point is the wrong third value. The target is **law Q**: a
   rule is a formula of Alloy's kernel logic (first-order, every quantifier
   over a set of records, with the closure of a relation), evaluated on one
   finite KB of which parts may be unread. It always ends; a `yes` or a
   `no` holds in every KB that the unread parts could turn out to be; on a
   KB read whole it is the usual answer; hiding a file never flips an
   answer; a broken rule names its records. It is **sound and not
   complete**, and the RFC says when it loses an answer.
2. **Of the six gaps, four are real.** Abstract kinds and the properties
   of a relation (no cycles, a count at the far end) close with three
   keywords. A link judged at both ends, a field compared across a link
   and a path need the core. Writfold's own records are #1725's. Composed
   values are true and nobody has needed them. Several parents had no case
   and are taken at the owner's wish. "No implication" is false.
3. **One core, and the premise it stands on is proved too.** The first
   draft proved the rule over a *view* of the KB and assumed that the
   reader builds such a view. A review showed that the assumption was
   where the law could fail: which record an alias names, and what an
   unread record file may link to, are not settled by the files that read.
   The draft beside this RFC now has a model of the reader, from files to
   view, and proves the premise from it (`interpret_completes`): 53
   theorems, no `sorry`, and 18 planted mistakes that Lean refuses.
4. **A law of what is computed includes how it is computed fast.** A
   quantifier runs over the candidates its guard leaves, a condition is
   judged before the loop it does not depend on, and a path to a set of
   ends is one search back from them. Each is a law. With them the rule of
   case 8 is one pass over the links, and without them it is 24 million
   pairs, which the RFC's own limit would have refused.
5. **N rules cost one read of the KB.** On 15,000 records a query gate run
   is 0.50 s, of which the query is 0.10 s. Ten rules as ten gates are 5 s;
   ten rules in one `vocab check` are one snapshot and about ten
   milliseconds of evaluation (a prototype's figure).
6. **One unreadable file should not turn every answer unknown.** Today one
   broken relationship file leaves 3,668 of 3,668 "has no link" answers
   undecided. A file's name gives its record or its ends; the doubt can be
   one pair, or one record's row.
7. **Rules are written in the language**, adopted on 27 December 2026, and
   in no second notation. Of 58 rules from two public rule libraries the
   language says 50, the core 55; three need counting, which the core
   does not have.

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

**What the core cannot say**, so that nobody finds out by trying:

- *A count that comes from the data, a sum, a majority.* "A service with
  `min_replicas = k` is hosted on at least `k` clusters", "more than half
  of a release's dependencies are verified". First-order logic with
  closure does not count. `lone` and `one` are in; if a real rule needs
  "at least `k`", one counting quantifier is the addition, not Datalog.
- *Reachability where a step needs all of several things* ("a service is
  resilient if it is stateless or every group of its dependencies holds a
  resilient one"). That is a recursion through "every", which the closure
  of a relation is not. No rule found needs it.

### The six gaps, each run on the released binary

| Gap | True? | Who needed it | What closes it |
|---|---|---|---|
| 1. Several parents | True: `is_a = ["a", "b"]` is `key.type` | No guide, RFC or report; the owner asks for it (27 December) | Taken: `kind k is a, b`. A trait is an abstract kind. The laws and the cost are in [the surface RFC](2026-12-26-a-surface-for-the-vocabulary.md#three-decisions-the-owner-asked-for) |
| 2. Abstract kinds | True as a key (`key.unknown`) | The ladder's `workload` | A gate `kind:workload --expect none` does it today (ran); one keyword says it where it belongs |
| 2. Disjoint kinds | Not a gap: a record has one kind of its own | | |
| 3. No cycles | True, and real: a two-cycle conforms (ran) | Every dependency graph; this repository keeps the rule for its modules by other code | One keyword, `acyclic`, and one small kernel |
| 3. A count at the far end | True in that direction | "At most one primary writer" | Turning the relation round works today (ran); one keyword that reuses the proved `counted` |
| 3. Symmetric, inverse, sub-relation | True | Declined once with a reason in [vocabulary from adoption](2026-12-22-vocabulary-from-adoption.md); no new case | In a rule `a.~r` reads a relation from its other end; nothing is declared |
| 4. Implication | False: "every A is B" is `A !B --expect none` (ran) | | |
| 4. "Or" | Half true: for `--expect none` it is two gates, with the witnesses in two listings; for `--expect some` it cannot be said | No case found | The core has it |
| 4. The far end of a link, a field across a link, a path | True (ran). The growth rule sent such questions to SPARQL over an export that was removed on 18 December, so today they can be asked nowhere | The standing decommission rule; "no accepted decision references a retired asset" (#1725); "no service depends on a database another team owns" ([semantic core](2026-12-02-semantic-core.md)) | A rule, over the core |
| 5. Composed values | True as a type (`"object"` is `value.unknown`) | Nobody yet. Flat keys work (`slo_p99_ms`, ran) | Not taken. If a case comes: a dotted key, judged by the present field kernel |
| 6. Writfold's own records | True | #1725 | That RFC |

### Rules people really write

The first draft counted nineteen rule sentences from this project's own
guides and RFCs and found that keywords and one rule shape said eighteen.
That count is **withdrawn as evidence**: eight of the nineteen were said
already, three by a keyword, and the seven that remain are the sentences
the shape was made from. It shows that the shape fits its sample.

A recount on rules nobody here chose: every example rule of two public
rule libraries for dependency graphs, read as rules about records and
links (a module or a class is a record, a kind of dependency is a
relation, a package or a layer is a field or a record).

| | One record and its links (today) | A keyword | One link between two filtered ends | Only a formula | Not the core |
|---|---|---|---|---|---|
| dependency-cruiser's rules reference, 29 rules | 3 | 2 | 15 | 6 | 3 |
| ArchUnit's user guide, sections 4 and 8, 29 rules | 4 | 0 | 15 | 10 | 0 |
| Together, 58 | 7 | 2 | 30 | 16 | 3 |

- **"Only a formula"** (16): the same pair in two relations ("a
  dependency declared under two types", "a module depends only on what its
  list allows"), a cycle with an exception or within one component, reach
  from a named record ("every module is reached from the entry point"),
  an upper folder, a call within one owner, and five rules about cycles
  between *groups* of records (slices).
- **"Not the core"** (3): a number of dependents above a threshold, and a
  metric compared across a link.
- **The language says 50 of the 58.** The eight it does not: the three
  that count, and the five about groups, which need the closure of a
  relation that is itself defined by a formula. The core has that
  (`reach` takes a formula); the first grammar closes a declared relation
  only. It is the first thing a derived relation would be added for.
- The five rules the review offered as realistic and outside the shape
  (ownership by a link on both sides, a requirement that depends on a
  second link, one pair in two relations, an order across a link, two
  hops) are each one rule of the language; three of them are in the
  example vocabularies beside the surface RFC.

The classification is the author's, from the two pages as a summarising
tool relayed them; the lists are in the tracker so that anyone can redo it.

## Law Q: what can be asked, and what an answer means

**The rules.** A rule is a formula over the records: an atom about one
record (its kind, its state, a field against a literal), an atom about two
(a live link of a relation, a field of one equal to a field of the other),
"the same record", `not`, `and`, "some record of this domain", and the
closure of a formula with two free records. `all`, `or`, `implies`, `no`,
`lone`, `acyclic` are written with these. This is the kernel logic of
Alloy, first-order logic with transitive closure, and nothing else of
Alloy. Every quantifier names the domain it ranges over, so a rule always
names its universe (the scope rule of #1725 holds by construction) and no
rule needs a check for safety or for strata.

**The KB as it was read** is a view: for each domain the names that were
listed and whether that list is whole, and three-valued atoms. A domain is
a family of records or a union of families, so one broken ticket does not
take the assets' list down. This is Kodkod's partial instance: what was
read is a lower bound, what the unread files could add is the upper bound.
A **completion** of a view is a KB with nothing unread that agrees with
everything the view decided.

**The theorems** (in the Lean draft beside this RFC; the names are the
draft's):

| Law | Statement | Draft |
|---|---|---|
| The reader gives a view | The view built from the files is completed by every KB that agrees with what was read | `interpret_completes` |
| Sound | A `yes` holds in every completion and a `no` fails in every completion, under negation, under a quantifier and under the closure; with the line above, of every KB the files could be | `eval_sound`, `told_holds` |
| Absence needs the whole | "No record" is said only of a whole list, and "no path" only over a whole list and with no path even through the links in doubt | `someT_no`, `reachT_no`, `acyclic_needs_whole` |
| Exact when whole | On a KB read whole no rule is undecided | `eval_whole` |
| Hiding never flips | A view that knows less answers the same or `unknown` | `hiding_never_flips` |
| A witness | A broken rule over every record names a record that breaks it; a relation said to have a cycle has one over links that are certain | `all_no_witness`, `cycle_is_witness` |
| A name may be no record | A quantifier and a path are told `yes` only through names that certainly are records | `someR_yes`, `reachR_yes` |
| Fast is the same | A guarded quantifier may run over the candidates alone; a condition may be judged before a loop it does not depend on, and then says the same or more | `guarded_some_candidates`, `hoist_refines` |
| A path with an exception | "Reaches with no inner record of a kind" is a path whose inner records are not of the kind, also from a start that is | `avoid_paths`, `avoid_sat` |
| It ends | Structural over the formula; a search bounded by the number of names | the kernel's totality, open |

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

## The view the reader builds

Law Q is about views. Whether it is about the program depends on one
thing: that what the reader hands the kernel is a view some completion of
the files really completes. The first draft listed that as open. It is
where a review found the law could fail, in three ways, and each is now a
line of the reader's model with a theorem:

| What the files can do | What the reader must say | In the draft |
|---|---|---|
| **A second file could claim an alias, or an ID that an alias now stands for.** Which record a token names is settled only by all the record files together | An ID names its record when that record's file read. Anything resolved through an alias is told only on a *settled* KB: every folder of records listed and no record file unread. Otherwise it is `unknown` for every record | `resT`, `alias_needs_settled` |
| **A record file that did not read may make links itself**: a `ref` field under #1727, `references:` in a decision | Every link from that record is in doubt, for every relation and every far end. Not "no link" | `fieldBinT`, `unread_record_never_no` |
| **A listed file may turn out to be no record** (invalid, or gone between the listing and the read) | A name is not yet a record: "is a record" is an atom, in doubt for an unread file. Every quantifier and every hop of a path a rule writes carries it as a guard | `isRecord`, `F.someR`, `F.reachR` |
| A relationship file did not read | That triple is in doubt, and no other | `liveT`, `fileBinT` |
| A folder could not be listed | Its list is not whole: no "none" and no "no path" over it. The other families keep their lists | `View.whole d` |

Two of these rest on a law of the layout, in
[the record format RFC](2026-12-26-record-format-and-layout.md): **a
record's ID is given by its path, and a relationship file's name is its
triple.** This holds for every family of records (ruled on 27 December
2026). What a file says of its own ID must agree with its path; a file
that disagrees is a defect that is named, and it claims nothing. So a
file that does not read is still a name, and the only ID it can be in
doubt about is its own. Aliases are the one way a record claims another
name; they are a family of their own with its own `whole`
([#1789](https://github.com/writfold-dev/writfold/issues/1789)), which is
what "settled" means above.

**The files read are of one state, or the answer says they are not.** A
view is filled beside writers. The reader takes the index's generation
before and after it fills the slots; if the two differ it reads again, at
most three times, and then every rule is `unknown` with `reason=moving`.
A rule judged between two files of another writer's plan is true of that
state; a receipt taken there is stale by that writer's next file, which
its scope digest shows.

**Who owes what.**

| Premise | Owed by |
|---|---|
| The three values are made by small pure functions from slots (`resT`, `liveT`, `fileBinT`, `fieldBinT`, `unT`), not by the SQL that fetches | kernels in `writfold-core`, linked to the draft's definitions (#1757) |
| A slot is what the file is: a listing, a parse, a name that is an ID or a triple | the reader in `writfold-kb`: tested, held by the replay against the calculus |
| The slots are of one state of the files | the reader: the generation compared before and after, as above; tested with a writer beside it |
| The alias index of a settled KB is a function of its records | the law for names under unread files ([#1789](https://github.com/writfold-dev/writfold/issues/1789)); `resT` here and its definition are to be one |
| A `ref` field's link is live while its record reads | #1727. A relationship file does not close a link that a field makes: the field is the one place (decided by default on 27 December 2026; the owner may turn it), so the clause goes from #1727's text and one link depends on one file |

**The atoms and the files each reads.** An atom is told only when all of
them read:

| Atom | Reads |
|---|---|
| `x in K` | `x`'s file; the kind files on a path from `x`'s kind to `K` (one path of read files is enough for `yes`; every kind file for `no`) |
| `x.state = "s"`, `x.f = v`, `some x.f` | `x`'s file |
| `x.f = y.g` | both files |
| `b in a.r`, by a relationship file | that file; the files of the records its two tokens name, and for a token that is an alias every record file; the relation's lifecycle, when its links have states |
| `b in a.r`, by a field of `a` | `a`'s file; the same for its token |
| a quantifier over a domain | the listing of that domain |

**A link whose end names no record** is no link to a rule; `kb lint`
reports it, as today. A walk still shows it with its unresolved end.

**One fact, one way to say it.** In a rule "`a` has no `depends-on` link"
is always `no a.depends-on`, a quantifier over the binary atom. The unary
`out:` and `in:` atoms of `find --where` are not atoms of a rule, so there
are not two pieces of code with two notions of "whole" for one sentence.
That `find --where`'s `out:R` equals `some a.R` is owed as a law
(`out_is_some_bin`) when the core is linked.

**"No rule is evaluated by SQL" is true of the formula and not of the
slots.** Which files exist and which read is fetched by the index's SQL and
the reader, which are tested. The kernel is proved over a view, the
functions that make the view from slots are proved, and the slots are the
tested part. If candidates ever come from the index, as #1726 does for
`find --where`, the law is that a record left out would have been a `no`
and not an `unknown`: the candidate query must return every record and
pair in doubt as well (`anchor_complete`).

## Proof obligations

- **Calculus** (`proofs/Calculus/Rule.lean`, from the draft): `View`,
  `World`, `Completes`, `Hides`, the formula `F`, `eval`, `sat`; the
  reader's model `Files`, `Fills`, `viewOf`, `worldOf`; and the laws
  above. To add when it is linked: the atoms are those of
  `Calculus/Where.lean` (`rule_atom_is_where_atom`); `Hides` for a
  vocabulary is #1660's, reused and not restated.
- **Kernels** (`crates/writfold-core/src/rule.rs` and `rule/`):
  - `rule::eval(plan, view, env) -> Tri`, total, structural over the plan.
  - `rule::reach` and `rule::reach_back`: a search with the number of
    names as fuel, from one start, or back from a set of ends; each once
    over the certain links and once over the links not ruled out.
  - `rule::view::{res, live, file_bin, field_bin, un}`: the reader's
    functions from slots.
  - `rule::plan(formula) -> Plan`: hoists a condition to the outermost
    loop that binds its variables, and gives each quantifier its
    candidates (a kind's records, the far ends of a link, a search).
  - `rule::witness`, `rule::cost(plan, sizes)`.
- **Theorems over the kernels:** `eval_is_calculus`; `reach_computes` and
  `reach_back_computes` (the search's answer is `reachT`'s, and the set
  searched back from the ends is the set of starts that reach one);
  `plan_refines` (the plan's answer is the formula's or more, by
  `guarded_some_candidates` and `hoist_refines`; a rule's answer is
  defined as its plan's); `view_is_model` (the five functions are the
  draft's); `witness_breaks`; `lone_is_counted`; for the keywords
  `each_to_is_counted` and `acyclic_refuses_at_write`; `cost_bounds` (the
  work counted is at most the bound, of the plan and not of the formula).
- **Mutants.** `mutants.py` beside the draft changes one line of a
  definition at a time and Lean must refuse the file; 18 today, each to be
  planted in the Rust as well:
  - in the rule: negation that reads a doubt as a yes; `and` of the left
    operand alone; "none" of a list that is not whole; a doubt among the
    records read as a `no`; a quantifier that ignores its list's flag; "no
    path" from the certain links alone; "no path" over a list that is not
    whole; a closure that walks links backwards; a quantifier without its
    guard; a path with an exception that loses the first hop of a start
    of the kind;
  - in the reader: an alias told while a record file is unread; an unread
    name read as no record; an unread relationship file read as no link;
    "no link" of a listing that is not whole (twice: the file and the
    list); an unread record that makes no link; an unread record with no
    atom; an unlisted name read as no record.
- **Tested and unproved:** listing and parsing into slots, the lines a
  broken rule prints, the cost message. The reader is held to
  `Calculus.Instance` by the replay of `scripts/instance-replay`, extended
  to rules and to hidden files.
- **Referent:** a rule's subject is the snapshot `kb vocab check` reads
  (`kb=` and `identity=` in the trailer); a record in a witness is
  resolved as a link's end is (law R).
- **Universe:** the domains the rule names and the links of the relations
  it names; the remainder is printed as the files not read and the
  bindings not decided. One row per rule in the claims register.
- **Site:** `kb vocab check` and the vocabulary gate. A rule is one more
  member of `conforms`: a broken rule makes the word `misfit`, an
  undecided one `unknown`. No hook evaluates a rule; a hook reads the
  gate's receipt, as today.

**What is open in the draft**, with no `sorry` hidden: the kernels are not
written; the closure is stated with a path and not computed; the reader's
functions are a model and the slots are assumed to be what the files are;
which record an alias names is any function of the records; counting is
not tied to `Counted`; completeness for rules that use each doubt once is
not proved. The file lists these at its end.

**Size, counted.** The read says "about 250 lines". The draft is 929 lines
of Lean: 38 definitions and 53 theorems. The kernel is estimated at 500
lines of Rust (the formula, the plan and the view as slices 60, `eval` 90,
the lookup of a pair 30, `reach` and `reach_back` 110, the reader's five
functions 70, `plan` 60, `witness` 40, `cost` 40), and the proofs over the
extracted kernel at 900 to 1,200 lines, most of them the two searches. So
250 is the right order for the evaluator alone, and the whole is five to
six times that. A general Datalog engine (safety, strata, joins by a fixed
point) would be larger again and is not needed: the closure is the only
fixed point any rule found needs.

## Design

### Keywords first, in today's files

```toml
# .writfold/vocabulary/relations/depends-on.toml
acyclic = true          # no record reaches itself over live links of this relation
each_to = "at-most-one" # as each_from, counted at the other end

# .writfold/vocabulary/kinds/workload.toml
abstract = true         # no record has this kind as its own; a subkind fits
```

Each is a formula of the core and ships before the core, on the kernels
that exist: `abstract` is one more place judged by `placed`; `each_to` is
`counted` over the links read from their far end; `acyclic` is the one new
kernel, `rule::reach`, with `cycle_is_witness` and `acyclic_needs_whole`.
They become `acyclic`, `at most one source per target` and `abstract kind`
when the language arrives, by the one command.

```text
$ writfold kb vocab check
relationship rel:depends-on__web__api [explicit] web depends-on api @inventory/relationships/depends-on__web__api.json:4 !vocab=misfit
  vocab: depends-on is acyclic, and this link closes a cycle: api -> web -> api @.writfold/vocabulary/relations/depends-on.toml:6
$ writfold kb record link depends-on web api
writfold kb: refused: depends-on is acyclic; api already reaches web (api -> web), so linking web to api would close a cycle (.writfold/vocabulary/relations/depends-on.toml:6)
```

The cycle is printed as the path, checked by the proved `chain` before it
is printed. With a relationship file unread the answer is `untyped` and
names the file; a cycle over links that did read is still a misfit,
because it is a witness.

**Where a link is written.** `record link` judges `acyclic` and the counts
before it writes and refuses only on a witness. With #1727 a link is also
made by any write of a record with a `ref` field. One function judges
both: every verb that writes a link calls it. A link that arrives by a
merge or by hand is found by `vocab check`. `acyclic_refuses_at_write` is
stated of that one function.

### Rules

A rule is a declaration of the vocabulary, in the language:

```text
rule no-live-use-of-retired "Nothing still in service depends on a retired workload" {
  no a: workload, b: a.depends-on | a.state != "retired" and b.state = "retired"
}
```

What a broken rule says, and an undecided one:

```text
$ writfold kb vocab check
rule no-live-use-of-retired [violated] Nothing still in service depends on a retired workload @.writfold/vocabulary/harbor.vocab:52
  breaks: a=api [active] b=db [retired] by depends-on @inventory/relationships/depends-on__api__db.json:4
  breaks: 585 more; --rule no-live-use-of-retired lists them
rule same-env [unknown] A service and a database it depends on share an environment @.writfold/vocabulary/harbor.vocab:56
  undecided: s=web d=stg: web's `env` is not told
  not read: inventory/assets/web.json (does not parse, line 3)
# coverage=partial … vocabulary=misfit rules=2 held=0 violated=1 undecided=1 …
```

Each `breaks:` line is a binding: the records by their variables, and the
link that joins them with its file and line. `kb vocab check --rule NAME`
lists every binding, by ID, with a cursor as any listing. The trailer
counts the rules that were read, so a rule that is missing from the count
is seen.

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
2,377 of 2,377 databases. This is sound and far too coarse: under rules,
one conflict marker in one file would turn every rule of the KB `unknown`.

With the reader above, the doubt is what the name allows:

| Unread | In doubt | Stays told |
|---|---|---|
| A relationship file | the pair its name says | every other pair; the list stays whole |
| A record file | whether it is a record; its fields; every link it could make by a field; and every end that is named by an alias, anywhere | links by relationship files between IDs of records that read; the list stays whole |
| A folder | "none" and "no path" over that family | every `yes`; the other families |

The second row is wider than the first draft said ("one record"): a record
file can hold links and can claim an alias. It can be narrowed again, and
the law for names (#1789) is the place: a record that read and does not
claim a name can never be what that name stands for, so an aliased end is
in doubt only towards the records that claim it and those unread (an idea
from the second outside reading; parked there, since `al` here is any
function of the records). A KB whose links name IDs loses
little; one that names its ends by aliases loses every such end while any
record file is unread, and `vocab check` says so in one line. With it, the
case above answers 3,668 again, `coverage=partial`, and names the one file.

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

**The plan is part of the law.** A formula read naively is a nest of loops
over every record: case 5 would be 10,000 × 10,000 lookups and case 8, as
the first draft wrote it, 6,000 × 4,000 searches. The prototype did not do
that, and the first draft did not say what it did instead. It is three
things, each a theorem, and a rule's answer is defined as the answer of
its plan:

1. *Candidates.* A quantifier over `a.depends-on` runs over the links of
   `a` that are not ruled out, and one over `service` over the services
   (`guarded_some_candidates`). An end named by an alias while the KB is
   not settled is a candidate for every record; such links are counted in
   the cost.
2. *Hoisting.* A condition that speaks only of outer variables is judged
   before the inner loop (`hoist_refines`): in case 8, "the service is
   public" before any path is sought.
3. *A search back from the ends.* When the inner set is a closure from
   the outer variable and what remains speaks only of the far end, the
   kernel searches once, back from the ends that match, and marks every
   start that reaches one (`reach_back_computes`, owed). Otherwise it is
   one search for each start that passed its conditions.

The work of each rule, from a prototype that reads the same index and
follows these plans (Python, so each time is an upper bound for a kernel
in Rust):

| Rule | Plan | Work | Time |
|---|---|---|---|
| read records and live links once | | 10,000 rows and 5,000 rows | 23 ms |
| nothing in service depends on a retired workload (case 5) | candidates | 5,000 links, two lookups each | 1.1 ms |
| a field across the link (case 6) | candidates | 5,000 links | 0.8 ms |
| `acyclic` (case 4) | one pass | each link once: 5,000 | 2.3 ms |
| a path with an exception (case 8) | hoist, then one search back | each link at most once: 5,000 | 1.7 ms |
| ten rules of one link on one snapshot | candidates | 50,000 lookups | 4.8 ms |
| two quantifiers with no link between them | none | 24,000,000 pairs | refused |

- **Where it is faster than today.** A rule as a query gate is one gate
  run: 0.50 s, of which the child process that asks the query is 0.10 s and
  the gate run itself 0.40 s (twelve Git processes, the same for
  `argv = ["true"]`). The read's "the subprocess is the cost" is a fifth of
  it. **Ten rules as ten gates are 5.0 s; ten rules in the vocabulary are
  one `vocab check`**, one snapshot and about ten milliseconds more.
- **Budgets on the KB above.** `vocab check` with ten rules: no more than
  0.55 s (0.46 s today). `record link` on an acyclic relation: one search
  from the new link's far end, no more than 5 ms over what it costs now. A
  hook call, `find` without `--where`, a turn's start, a refresh and a
  rebuild: nothing added.
- **The bound.** `rule::cost` counts the plan: for each loop its
  candidates, for each search the links it can cross, times the starts it
  is run from. `kb lint` refuses a rule whose count on the present KB is
  above ten million (`policy.cost`, with the count and the fix: take the
  second variable from the first). At run time the work limit of
  `WRITFOLD_KB_WORK` applies as it does to `path`: a rule cut by it is
  `unknown` with `reason=work-limit`, never `holds`.
- **What `vocab check` costs today, unlooked at.** Its 0.46 s on 15,000
  records is worth a look before rules share its snapshot: the place
  judgement asks the index for each end of each link and parses a
  record's JSON for each key (read in the code, not counted;
  [#1817](https://github.com/writfold-dev/writfold/issues/1817)).
- **In process or as a gate.** Both. A rule is judged in process by
  `vocab check`; what makes its answer evidence is still the receipt of
  the vocabulary gate over the vocabulary and the records. The fixed
  0.40 s of a gate run is its own finding (#1760).

### Built-in kinds: a prelude that shows, and a part that stays closed

#1725 lets a project add fields to the built-in kinds. What a project gains
from seeing them as declarations: `kb vocab` lists `decision`, `ticket`,
`investigation`, `signature`, `correction` and `runbook` beside its own
kinds, each `[built-in]` with its fields, its states and the relations it
is an end of, so that a rule is written against something that can be
read; `kb vocab fmt --stdout` prints them as `kind` declarations.

What must stay closed, because a proved decision or a verb stands on it:

| Closed | Stands on it |
|---|---|
| A decision's states and its table (`draft` to `verified`, `superseded`), and that `superseded` names a successor | `decision::State`, `decision::step`; `why`, `status`, a `kind=proposal` citation's `state=` |
| A ticket's six words; an investigation's `concluded` | `status`, the tracker rows; `investigation::conclude` |
| Run, checkpoint and every create-new sort (`receipt`, `planEvent`, `pin`, `statement`, …) | law L and law T; they are not kinds of the vocabulary and no rule ranges over them |
| The names of the built-in fields and what they index (`references`, `assets`, `tickets`, `superseded_by`) | the edges of `context`, `impact`, `uses`, `timeline` |
| The ten built-in relation types' names | `record link`, the walk |

So a project may **add** a field (`extend kind decision { … }`), **add** a
rule over a built-in kind, and **narrow** a built-in field's values. It may
not rename, remove, retype or re-order a lifecycle of a built-in kind. In
the calculus this is the law the vocabulary already has, said of one more
parent: a declaration only withholds, and the built-in declaration is the
parent every extension is under (`extension_only_narrows`). Mutant: an
extension that widens a built-in field's values. Subkinds of a built-in
kind are #1725's open question and stay there.

### Core or harness

All of it is Core, and all of it works under Claude Code's hooks with no
harness: the kernel in `writfold-core`, the reader and the verbs in
`writfold-kb`, the answer through `kb vocab check` and the vocabulary gate.
The harness evaluates no rule. Where a harness verb depends on the KB it
sees a requirement of a site whose standing is a `Tri` that Core supplied,
folded into the site's `Decision` and carried into the authority as a
`rule` statement, which can only withhold (`project_only_narrows`,
`Calculus/Authority.lean`); a rule of the ontology never makes a call pass.

Two things the harness calculus asks of that seam, written down as
behaviour:

- **What a call pays when it requires the vocabulary gate.** The sentence
  is shared word for word with the harness calculus's table of what is
  compared, by kind:

  > A call that requires the vocabulary gate computes no rule. The gate's
  > receipt is looked up, and its freshness is decided from metadata
  > alone: the receipt, the files and listings of `.writfold/vocabulary/`
  > it covers, and, because its scope is every record, the KB's
  > generation: one number that every writer bumps under the write lock
  > and that stands for all records and their listings. Budget: at most
  > 2 + V stat calls, V the number of vocabulary files, no read of a
  > record and no index query. A hand edit of a record outside Core is not
  > seen until the next index; the calculus says the same of every
  > decision whose scope is every record, and compares the metadata of
  > the files read for every other.

  The KB's generation is defined here, and it is new: a counter in a file
  of its own beside the index, not tracked by Git. Every Core verb that
  writes a record, a relationship or the index bumps it before it lets go
  of the write lock, and a refresh that finds a hand edit bumps it too. A
  receipt whose scope is every record carries the generation it was taken
  at. Where the counter is missing, as after a clone, the receipt is
  compared the long way once (`gate status`, 0.10 s on the KB above) and
  the counter starts. It is not the index's own generation (its pin and
  SQLite's data version), which is what a read compares before and after.
- **A write that breaks a rule.** A model's write to a record in the
  gate's scope makes the receipt stale, as for any gate. Every later call
  that requires it is refused until the gate is run again and passes. The
  write verb says so in its trailer; the gate is run by whoever wrote, and
  at the latest by the stop gate. Only `acyclic` and the counts are judged
  at the write itself.

## The surface

Decided by the owner on 27 December 2026: the vocabulary and its rules are
written in the vocabulary language; the experiment the first draft proposed
is not run; the TOML rule shape of the first draft is not built, so there
is never a second notation for rules. The design, its untested risk and
what watches it are in
[the surface RFC](2026-12-26-a-surface-for-the-vocabulary.md). Nothing in
the core depends on it: a rule reaches the kernel as a formula.

**The growth rule.** The [growth rule](../writfold/vocabulary-grammar.md#the-growth-rule)
closed `find --where` to paths and joins and sent such questions to SPARQL
over the export. The export was removed on 18 December 2026 (#488), so its
second line points at nothing, and its trip-wire counts additions towards
"reading SHACL", which was declined the same day. This RFC replaces it with
one line: *a keyword or a form of the language is added only as a formula
of the core, with the rule sentence that needed it.*

## How it stands to the work beside it

- **[#1727](https://github.com/writfold-dev/writfold/pull/1727), one
  vocabulary, one graph: built on.** It owns the universe (every record
  kind), the scope rule, a `ref` field as an edge with an origin, declared
  fields on built-in kinds, `vocab draft`, #1726 and #1729. Three places
  where the two texts must come to say one thing: the liveness of a
  field's link (decided: the field is the one place); a list of refs, which this RFC and the layout RFC
  take as "one value only" and #1727 leaves open, and until it is settled
  a count over a field's links is defined for single-valued fields only;
  and the filter on the far end that #1727 names as its follow-up, which a
  rule replaces, so that line should go from #1727.
- **Many writers, one KB** (a design beside this one): its measured merges
  decide the [record format](2026-12-26-record-format-and-layout.md); it
  owns `runs/` and the tracked proposals queue. It needs equal arguments to
  give equal bytes, which nothing here changes.
- **The harness's calculus:** the seam above.
- **[#1660](https://github.com/writfold-dev/writfold/issues/1660):** its
  hiding law is for the vocabulary's files, and its companion for records
  under unread files states for `find --where` what `resT` states here.
  The keywords wait for it, since it changes the places of a relation.

## Compatibility and reversibility

Nothing is owed to an older binary. A vocabulary that uses none of the new
keywords reads as it does today, with the same `identity=`. A KB with a
cycle in a relation it then declares `acyclic` becomes a misfit, which is
the point; `kb vocab check --if FILE` (#1729) shows it before the keyword
is written. Reverting drops the keywords and the rules; no record changes.

## Alternatives

- **Stratified Datalog as the core**, as the read proposes. More to prove
  (safety, strata, a fixed point with joins), nothing more that any rule
  found needs except counting, which it would not give either, and a
  three-valued fixed point that needs care the closure does not. Declined.
- **Only the keywords, no core.** It closes three gaps and leaves the
  standing decommission rule unsayable. It is step 1, not the end.
- **Rules as named shapes in TOML** (forbid or require a link between two
  filtered ends), the first draft's step 3. Thirty of the 58 outside rules
  and none of the sixteen that need a formula; and with the language
  adopted it would be a second notation for rules. Not built.
- **A filter on the far end in `find --where`**, the follow-up #1727
  names. It grows the grammar in a string and has no place for a field
  compared across the link or a path. A rule says the same and more.
- **Each rule a query gate, as today.** Ten rules are ten gate runs and
  ten receipts, and a rule about two records cannot be asked.

## Evidence and tests

The eight cases above as fixture vocabularies with a KB each, whole and
with one file broken of each sort in the table of doubts; the example
vocabularies of the surface RFC; the replay against `Calculus.Rule` on
generated KBs with hidden files, checking `hiding_never_flips` and
`told_holds` on the binary; three KBs from the review as fixtures (an
alias with a second claimant in an unread file, an ID behind an alias in
an unlisted folder, an unread record that holds a link), each of which
must answer `unknown`; the budgets as tests on the synthetic KB; the
planted mistakes in `laws/core_mutants.py`.

## Rollout

Each step ships alone. Nothing is accepted here: the owner takes the
studies together and one curation places them.

1. **`acyclic`, `each_to`, `abstract`** in today's files
   ([#1755](https://github.com/writfold-dev/writfold/issues/1755),
   [#1756](https://github.com/writfold-dev/writfold/issues/1756)). Small
   and useful by itself. `acyclic` brings `rule::reach` and waits for a
   proof run; the other two reuse proved kernels. After #1660.
2. **Several parents**
   ([#1814](https://github.com/writfold-dev/writfold/issues/1814)): the
   calculus over a graph of kinds, and `is_a` as a list. A proof run.
   After #1660.
3. **Names are identities, and the reader's kernels**
   ([#1757](https://github.com/writfold-dev/writfold/issues/1757)): the
   doubt of an unread file is what its name allows. A proof run. Useful
   alone: `find --where` and the counts gain from it today.
4. **The core**
   ([#1758](https://github.com/writfold-dev/writfold/issues/1758)):
   `Calculus.Rule` linked, `rule::eval`, the plan. A proof run, with the
   mutants first.
5. **The language, with rules in it**
   ([#1761](https://github.com/writfold-dev/writfold/issues/1761) the
   printer, at any time;
   [#1815](https://github.com/writfold-dev/writfold/issues/1815) the
   reader and the one command from TOML;
   [#1759](https://github.com/writfold-dev/writfold/issues/1759) rules
   judged by `vocab check`;
   [#1816](https://github.com/writfold-dev/writfold/issues/1816) editors;
   [#1762](https://github.com/writfold-dev/writfold/issues/1762) the
   reference page and the count).
6. **The built-in kinds listed**
   ([#1763](https://github.com/writfold-dev/writfold/issues/1763)).

Alone, at any time: [#1760](https://github.com/writfold-dev/writfold/issues/1760),
[#1764](https://github.com/writfold-dev/writfold/issues/1764),
[#1765](https://github.com/writfold-dev/writfold/issues/1765),
[#1817](https://github.com/writfold-dev/writfold/issues/1817).

Issues this makes needless or changes: the far-end filter named as a
follow-up in #1727; the growth rule's second line and trip-wire (#1764);
"counts above one, incoming direction" in the vocabulary guide's list of
what is not built (the incoming direction is `each_to`).

## Unresolved questions

For the owner, each with the default this RFC proceeds on.

1. **Does a broken rule make `vocabulary=misfit`?** Default: yes: one
   word, one gate.
2. **Who runs the vocabulary gate again after a write that made it
   stale?** Default: whoever wrote, at the latest the stop gate; the write
   itself judges only `acyclic` and the counts.
3. **Composed values.** Default: not taken until a project brings a case.

Decided since the first draft: every family's ID is given by its path and
a relationship file's name is its triple; a relationship file does not
close a link that a field makes (by default; the owner may turn it).

## Sources

Checked on the web on 26 and 27 December 2026 through a tool that
summarises pages; quotations are as relayed. Marked *memory* where not
fetched.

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
- Alloy: the language reference at `alloytools.org/spec.html` (precedence,
  comments, reserved words, `=<`) and `alloytools.org/alloy6.html`.
- dependency-cruiser, `doc/rules-reference.md`; ArchUnit, the user guide,
  sections 4 and 8: the 58 rules of the recount.
- Runs: the v0.6.0-dev.91.7.1 and dev.91.7.2 release binaries on throwaway
  KBs; Lean 4 in the proofs image over the calculus of `main`.

## Decision log

- 2026-12-26: Drafted from an outside read of the ontology, with the runs
  and the Lean draft. Left a draft: the owner accepts the studies of this
  day together.
- 2026-12-27: Revised after an outside review and a referee's reading.
  Taken: the premise of law Q is proved from a model of the reader, with
  aliases told only on a settled KB and an unread record's links in doubt;
  a list is whole for each family; names that may be no record; the path
  with an exception from a start of the kind; the plan as part of the law,
  after case 8 was found to break the draft's own cost limit; planted
  mistakes that change the definitions themselves; the count of eighteen
  of nineteen withdrawn and replaced by a recount on 58 outside rules.
  The owner ruled that rules are written in the vocabulary language; the
  TOML rule shape is not built. Several parents are taken at the owner's
  wish.
- 2026-12-27: A second outside reading of the revised drafts. Taken here:
  `Settled` said only that no record file is unread, and left "every
  listing whole" to what counts as a completion; it is now stated of what
  the reader has. Parked: an alias narrowed by what a read record claims
  (#1789); rules judged at the write (the surface RFC's question 4).
- 2026-12-27: Ruled after the referee's second reading: every family of
  records gets its ID from its path, and a file that says another is a
  named defect that claims nothing; the files read are of one state or
  the answer is `unknown`; a call that requires the vocabulary gate looks
  at metadata and computes no rule; a relationship file does not close a
  link that a field makes.
- 2026-12-27: accepted at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards).
  Reason: the referee's verdict is accept; the rule core is small, the
  reader that feeds it is proved with it, and the owner adopted the
  language. First release: v0.6.0-dev.92.1; the order is in
  `docs/writfold/release-plan.md`.
