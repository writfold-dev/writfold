---
rfc: "2026-12-02-execution-vocabulary-view"
title: "Execution vocabulary: sourced definitions, instances and tool contracts"
status: accepted
implementation: removed
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-04
issue: "https://github.com/writfold-dev/writfold/issues/332"
milestone: "v0.6.0-dev.68"
supersedes: []
superseded_by: []
blocked_on:
  - "tool contracts and the failing-payload row: #146"
---

# RFC: Execution vocabulary

## Summary

Expose a coherent derived view of Writfold's own tools, skills, profiles,
plans, steps, gates, guard rules, invocations and evidence. Build it from
the existing definitions and records, using their existing resolvers and
judgment kernels. Keep the built-in semantic register and the user domain
vocabulary connected through references, without copying definitions into
new asset records.

#332 owns the read model and its exercised examples. #146 continues to own
tool schemas and declared effects. The current harness binding files
(shipped through #183) remain the binding authority.

## Proof obligations

First define the read model against `Calculus.Entity` and the existing
agent/plan/gate semantics. Proposed pure operations, only where the current
kernels do not already suffice:

- `edge_fact(reference, expected_sort, resolution) -> Fact`: a semantic
  relation is known only when its source and the required reference resolve.
- `scan_edges(account, edge_facts) -> SearchResult`: reuse law U/query
  accounting for existential answers and absence.
- Tool-contract admission, in #146: a small adapter over the chosen
  validator result plus supported-profile, subject and input-binding facts.
  The exact validator/input grammar must be specified before that kernel
  is implemented.

| Proposed theorem | Meaning |
|---|---|
| `execution_edge_has_source` | Every asserted derived edge has a corresponding authored field or recorded event |
| `execution_reference_unique` | A positive resolved edge identifies one target of the expected sort |
| `execution_absence_needs_whole` | Missing/ambiguous/unread roots prevent a definitive no-edge answer |
| `execution_view_preserves_judgment` | Any standing shown for a step/gate equals the existing kernel's standing on the same captured facts |
| `execution_class_not_promoted` | Declaration, reported observation and checked evidence retain their classes |
| `contract_unsupported_never_met` | Unknown keywords or unsupported contract versions cannot pass validation |
| `contract_binding_required` | A validation result for another payload, schema/profile or subject cannot satisfy this contract |
| `contract_change_invalidates` | A semantically relevant contract change invalidates the old applicable binding |

These are proposed obligations. Existing `compose`, `invoke`, `gate`,
`pin`, `query`, `ground` and `resolve` laws should be reused, with
conformance links rather than a second engine. Add a new law only if an
existing law cannot state the decision.

Mutants: invent an edge from a matching name; select one ambiguous
definition; treat an unread root as empty; turn a profile's grant into
observed tool use; ignore a schema digest; accept a validation error;
reuse a receipt for another invocation. Each must fail its named proof or
the IO/wiring test when the decision is in trusted plumbing.

Tested boundaries include file parsing, graph construction, path/span
rendering, SQLite storage, adapter observations and external validator
execution. A JSON Schema engine is not proved by checking its exit code.

**As proved for the first slice (3 December 2026, v0.6.0-dev.64).**
`proofs/Calculus/Execution.lean` states the three obligations the grooming
of #344 put first, as links to the laws that already exist; no kernel is
added, because the view decides nothing the shipped kernels do not:

| Theorem | Law | Caught by |
|---|---|---|
| `execution_edge_has_source`: every asserted edge is the edge of a field it was given | R (sourced) | `edge-from-name`, `unresolved-edge-dropped` |
| `execution_unresolved_kept`: a reference that does not resolve stays an edge | U | `edge-from-name`, `unresolved-edge-dropped` |
| `execution_reference_unique`: a resolved edge names the one definition of its sort and id | R | `ambiguous-picked` |
| `execution_edge_witness`, `execution_whole_none` | U (`search`) | `edge-witness-ignored`, `edge-never-none` |
| `execution_absence_needs_whole`: "no edge" only over a scope with nothing left over | U (`absence_needs_whole`) | `edge-absence-without-whole`, `edge-never-none` |
| `execution_unread_root_never_none`, `execution_unresolved_never_none` | U | `unread-root-judged`, `unresolved-not-counted` |
| `execution_class_not_promoted`: a shown standing stands on its source's class | P (`class_never_promoted`) | `observation-checked`, `grant-observed` |
| `execution_grant_never_observed`, `execution_observation_never_met`, `execution_satisfied_only_checked` | P, S | `grant-observed`, `observation-checked` |

The Rust says "no edge" through the proved `account::whole` and
`account::search`, resolves the agent closure's references through the
facts `agent inspect` reads (`compose::RefFact`), and copies each standing
from `plan::judge`, the judgment `plan status` shows
(`execution_view_preserves_judgment` holds by construction and is tested,
not proved). `execution_reference_unique`'s resolver over the other
definition kinds is tested. The contract theorems stay with #146.

**Referent:** the identified definition or run record asked about.
**Universe:** the declared definition roots and selected run/record set,
with unresolved references and unread files named in a remainder.
**Site:** passive inspection/query. Contract admission occurs only at an
explicit operation that actually receives the checked bytes; unseen calls
remain unobserved.

## Motivation and evidence

The [sort register](../writfold/entities.md) accounts for schema names.
The [agent vocabulary](2026-11-25-agent-vocabulary.md) already composes
profiles, skills and tool names and binds delivery reports to invocations.
The domain vocabulary, however, judges assets/relationships, and its
`find --where` surface does not expose all those execution relationships.

The owner asked for formal, worked coverage of every Writfold notion.
A common sourced view makes that coverage assessable. It does not require
general-purpose new record kinds or a new ontology engine.

## Behaviour

The first slice adds a documented derived normal form and a fixture that
compares it with `agent inspect`, plan status and gate status. Before a
new public command is wired, amend this RFC with its exact CLI and JSON
schema. Do not silently broaden `find --where` from asset queries to all
record types.

Illustrative inspection questions, not new command syntax:

- Which skills require tool `repo.read`, and which profiles grant it?
- Which gate or delivery obligation does this instantiated step owe?
- Which invocation produced the candidate named by that done event?
- Which receipt currently supports this transition, and what subject and
  inputs does it bind?
- Which KB revision did this step record as a premise?
- Which reflection entries exist, and where were they written?

Each answer names its source or says what could not be resolved.

## Design

### Definitions, instances and evidence

| Notion | Existing authority | Relationship the view may assert |
|---|---|---|
| Tool | `.writfold/tools/` | Named capability; later contract references from #146 |
| Skill | `.writfold/skills/` | Requires listed tools; names its plan/instructions |
| Profile | `.writfold/agents/` | Includes ordered skills and grants named tools |
| Plan/template step | `.writfold/plans/` and snapshots | Declares step order and gate/delivery obligations |
| Instantiated step | Run's splice/done/skip events | Belongs to this run and records its actual outcome |
| Gate | Gate definition and receipts | Judges declared subject/inputs; has a computed standing |
| Guard rule | Existing guard definitions | Matches a declared site and requires named facts |
| Invocation/candidate | Invocation and delivery records | Candidate names an invocation and its binding |
| Receipt | Existing gate/delivery/check records | Reports outcome for identified subject and inputs |
| Premise | Done event, later gate receipt | Names the actual recorded record revision |
| Reflection | Checkpoint/run records | Entry exists and cites sources; quality remains unjudged |

Use typed identities that distinguish at least source root, definition
kind, local identifier and revision where relevant. A template step and
a step instantiated twice in two runs must never collide. Reuse existing
IDs and pins as components; no new opaque global ID service is needed.
Source-root identity comes from the declared repository/root, not its
machine-local absolute path, so a clone keeps the same identities.

A node's source is a file and location plus the existing content identity.
A relation carries its source reference and evidence class. Missing
references remain named unresolved edges; they are not silently deleted
from the universe. A tool declaration has no invocation evidence unless
a separate observed/reported event supplies it.

The view is rebuilt from Git/current captured inputs. If SQLite indexes
it, the index must reproduce the same result from a rebuild. Do not create
a parallel authoritative graph or redefine plan/gate standing in SQL.

### Worked scenario

Reuse `fixtures/kb/agent-review/` for a deterministic fake worker:
a reviewer profile includes a claim-checking skill that requires
`repo.read` and `git.diff`; its plan owes a delivery checked by
`invocation.bound`. Trace each declaration, invocation, candidate and
receipt to its source. Run the same example with a missing tool, duplicate
profile, changed skill instructions, wrong-run candidate and stale receipt.

Add the ontology retirement journey's domain asset and premise links to
show how operational and domain knowledge meet. Record a reflection, but
do not infer that the worker followed the skill or improved from it.

### Tool contracts (#146)

The read model can ship without tool contracts. #146 must subsequently
provide an actual consumer of any schema:

1. Select an offline validator/profile on concrete request/response
   examples. JSON Schema is a candidate; dialect and supported keywords
   are explicit, and unsupported constructs refuse.
2. Reference the contract from the tool definition and include its
   semantically relevant bytes, transitive local dependencies and profile
   identity in the closure/binding. Preserve the existing distinction that
   tool IDs are bound while descriptions were historically not.
3. Validate only requests/responses the relevant adapter or explicit
   checking operation actually sees. `agent prepare` can check definition
   availability; it cannot certify future unseen calls.
4. Retain checked payload/schema identities and the result through the
   existing evidence mechanisms. Missing observations remain reported or
   unknown as appropriate.
5. Treat effects as declared categories with finite containment checks
   where useful. A declared `repository.read` effect is not a sandbox,
   and no arbitrary glob-inclusion solver is implied.
6. Reuse existing harness bindings from #183 and checker-input work from
   #116 when needed. No Gripsack or harness-specific hard dependency.

A full contract implementation needs an RFC amendment containing the
selected grammar, exact consuming operation and retention shape. This
proposal does not freeze an untested JSON Schema subset.

### 17 December amendment: the declaration in the view

Accepted for [the offline read contract](2026-11-25-agent-vocabulary.md#one-offline-read-contract-146).
A tool node may have `contract` with `name`, `definition`, `validator`,
`adapter`, `declared_effect`. The text view prints these as `contract=`,
`definition=`, `validator=`, `adapter=`, `declared-effect=`. Add
`contract <definition>\n` after that node's line in the snapshot digest
input; keep `revision` the file hash and the recorded `used` edge intact.
No field or additional hash input without the declaration. No new judgment,
`called` edge or coverage: `check_read` returns a private comparison, not
a shareable observation. The calls scope remains incomplete.

## 3 December follow-through (proposed amendment)

Stage 1–8 of the journey shipped in dev.58; stage 9 is a concrete consumer, and #344 schedules the first slice of #332 for dev.64. Keep it a draft until groomed. #345 proposes a shared record-interpretation boundary; reuse identity/referent, source, coverage and evidence class abstractions where they exist, without making this read-only slice wait for a wholesale migration.

**First-slice boundary.** A finite internal/fixture normal form, not a new command or schema commitment: a snapshot identity (root(s), definition/content pins and inventory account); typed nodes (definition, template step, instantiated step, run, invocation, receipt, premise, reflection, domain referent); typed edges (source ID, relation, target reference or unresolved/ambiguous outcome, source witness, evidence class); explicit unresolved/unread remainder and per-scope completeness. Keep definition identity distinct from revision, template vs instance and invocation vs receipt. Use the sort register and existing domain IDs rather than reauthoring built-ins as assets. Any queried standing must reuse the existing judgment on the same facts, not a SQL approximation. If a new public schema is later chosen, register it and amend this RFC with exact CLI/JSON first.

**Acceptance extension.** Stage 9 must trace a real deterministic worker through profile → skill → tool declaration → plan step → gate/delivery → invocation/candidate → receipt and domain-premise revision, then reflection. Include a fixture with a grant and no observed call, a reported call without independent evidence, an observed payload that fails its contract (when #146 ships), a wrong-subject receipt, a stale definition/premise, duplicate/missing target and an incomplete root. Positive edges have a source; negative answers require relevant whole coverage; a grant or report never becomes checked evidence. Compare against existing inspect/status outputs and a rebuilt index. No claim that the fake worker proves real model adherence.

**Scheduling recommendation for grooming.** Keep #332's dev.64 first slice. Make #116's checker-resource completeness/currency and #146's actual observed request/response checks explicit near-term successors (coordinate shared bindings rather than two mechanisms). #108 owns reviewed lesson applicability and use; connect lesson/observation sources without a new automatic-learning claim. Neither the deferred contract validator nor new public query syntax blocks the finite view. All new decisions still need the obligations above and gate evidence before wiring.

## As built: the first slice (#332, v0.6.0-dev.64)

The proofs first (above, "As proved for the first slice"), then:

- **The inventory and the normal form.** `crates/writfold-kb/src/execution/`
  builds one `View` from the files and records that already exist, through
  their own readers: `kb lint`'s file reader and the closure table
  `agent inspect` reads (`agents::refs`), `plan::template`, `plan::Loaded`
  and `plan::judge`, `agents::invocation::list` and
  `deliver::candidate::list`. Nothing is written and no record kind is
  added; no built-in definition is copied. The normal form is
  `writfold-execution-view/1` (`json::to_json`), registered in the sort
  register under `index` (derived) and documented in the
  [agents guide](../guide/agents.md#the-execution-view):
  `snapshot` (a digest over the roots and each node's identity and
  revision, the run, each root of the scopes `definitions`, `run` and
  `calls` with `read|unread|missing`), `nodes`, `edges`, `remainder` and
  `scopes` (`whole`, `left`), every list sorted.
- **Identities.** A definition is `<kind>:<root>:<name>`, its root `kb`
  or the subject repository's name (never a machine path); a template step
  `template-step:<root>:<template>/<step>`; an instantiated step
  `step:<run>:<path>`; a run record `<kind>:<KB path>`; a premise
  `record:<ID>`. A revision is the digest of the file's bytes (a premise's
  Git blob), kept apart from the identity; an edge that pins one (a step's
  snapshot, a closure, a used definition's recorded digest, a recorded
  premise) carries it as its own `revision`.
- **Classes.** Authored fields are `declaration`; a run's events,
  invocations and candidates are `observation`; a check receipt is
  `checked`, a statement `attested` or `waived` by its own `kind`. Only a
  `stands-on` edge carries a standing, and it is `plan::judge`'s,
  copied; a profile's closure is `agent inspect`'s, copied. No standing is
  computed by the view.
- **Remainder and scopes.** Each root not read, each edge that did not
  resolve and each file or record that did not read is left over in its
  scope; `View::any` is `account::search` over `account::whole` of the
  scope. The `calls` scope's one root is unread: nothing in this slice
  reads a worker's tool calls (#146).
- **Fixture.** `tests/execution_view.rs` walks the agent example (the
  plan's step also owing a repository gate and relying on `HBR-101`) with
  the fake worker and checks the trace from profile to reflection, the
  agreement with `agent inspect --json`, `plan status --gates --json` and
  `gate status --json` before and after the gate and the advance, the
  classes, and the same normal form after `kb index` is rebuilt.
  `tests/execution_adverse.rs`: a whole scope says none and a witness yes;
  a missing tool (unresolved, kept, left over, unknown, inspect refused
  with the same reason); a tool in both roots (ambiguous, never a witness);
  an unread repository and a missing run (unknown, not none); a stale
  receipt (never `satisfied`, as `gate status` and `plan status` say); a
  candidate naming an invocation the run does not hold (unresolved); a
  skill edited after prepare (the recorded revision beside the present).
- **Not in this slice.** No verb, flag or query atom; no public schema
  commitment (internal until the CLI amendment). A template's `premise=`
  declarations are not drawn (a done step's recorded premises are). The
  contract theorems, the `reported call` and `failing payload` rows of the
  acceptance matrix, and a domain asset beyond a premise record wait for
  #146, the next slice and stage 9 of the journey.

## 4 December amendment: the command and the question (#358, v0.6.0-dev.68)

Stage 9 of the journey (#358) needs the view on the release binary, so the
public surface is fixed here before it is wired.

**Theorems first.** A question adds one queried standing, `out:R` over the
view's edges, and it reuses the existing judgment on the same facts: the
Rust asks `writfold_core::instance::interpret` (#357), the call `find
--where`'s `out:R` and `vocab check`'s count read. No kernel is added.
`proofs/Calculus/Execution.lean` states what a question says
(`Hop`, `askEnds`, `ask`, `askTo`):

| Theorem | Law | Caught by |
|---|---|---|
| `execution_ask_end_has_source`: every end is the target of a resolved edge of that relation from that node | R | `ask-end-from-name` (through `askStep_fold_mem`) |
| `execution_ask_witness`: such an edge answers yes, in any scope, also about its own target | U | `ask-witness-ignored` |
| `execution_ask_none_needs_whole`, `execution_ask_to_none_needs_whole`: "no" only over a scope read whole with every such edge resolved | U | `ask-ignores-whole`, `ask-to-ignores-whole`, `ask-unresolved-whole`, `ask-ambiguous-whole` (through `askStep_fold_whole`) |
| `execution_ask_unread_never_none`, `execution_ask_unresolved_never_none` | U | derived from the two above |
| `execution_ask_whole_none`: a whole scope with no such edge says no | U | `ask-never-none` |

`proofs/Writfold/Conform/Execution.lean` links the shipped call:
`execution_ask_implements` (the ends `instance::interpret` returns are
`askEnds` of the view's edges and its `out:R` is `ask`) and
`execution_ask_to_implements` (a named end is `askTo`), both claims of
`instance::interpret`. The gather they assume (`HopIs`: distinct names are
distinct positions, an edge is a link never closed with its lifecycle told,
a target that did not resolve is `Missing`) is the tested reader
`crates/writfold-kb/src/execution/ask.rs`. Class is not decided by a
question: each end is printed with its edge's class, and a grant is an edge
`grants`, never `called`.

**The command.** One verb under `agent`, read only, exit 0 whatever the
answer, 1 for a usage or IO error:

```text
writfold kb agent view [--run ID] [--repo DIR] [--json]
writfold kb agent view --from NODE --rel REL [--to NODE] [--run ID] [--repo DIR] [--json]
```

Without `--from`, the text form is one line per root, node and edge, then
what is left over and each scope's account:

```text
view sha256:… run=RUN nodes=N edges=M
root SCOPE ROOT [read|unread|missing]
node ID KIND PATH [STATE] KEY=WORD… revision=REV
edge FROM REL TO [resolved|unresolved|ambiguous] CLASS standing=S revision=REV @SOURCE
left SCOPE WHAT: WHY
# scope SCOPE whole=true|false left=N
# note: read only; nothing was recorded
```

and `--json` prints the normal form `writfold-execution-view/1` as built in
the first slice, unchanged. With `--from NODE --rel REL`, REL one of the
view's relations or `called`:

```text
ask NODE REL [TO] scope=definitions|run|calls answer=yes|no|unknown
  end FROM REL TO [resolved] CLASS … @SOURCE        each end found (only TO's, with --to)
  left: WHAT [WHY]                                   what keeps the scope from being whole
# note: read only; nothing was recorded
# coverage=complete|partial answer=yes|no|unknown
```

The scope is the node's: `definitions` for a tool, skill, agent, template,
template step, gate or delivery mode, `run` for any other node, and `calls`
for `called`, whose one root nothing reads, so whether a worker called a
tool is never "no". The scope is told whole when every root of it was read
and nothing in it is left over; an edge of the relation from the node that
did not resolve keeps the ends from being whole. `--json` prints
`writfold-execution-answer/1` (registered under `index`, derived):

```text
{"schema": "writfold-execution-answer/1",
 "snapshot": {"digest", "run"}, "from", "rel", "to": NODE|null,
 "scope", "whole", "out": "yes|no|unknown", "answer": "yes|no|unknown",
 "ends": [{"to", "class", "source", "standing", "revision"}],
 "left": [{"what", "why"}]}
```

`out` is `out:R`; `answer` is the named end's when `--to` is given, else
`out`. Not added: `find --where` atoms over the view, a contract or
adherence claim, or any reading of a worker's tool calls (#146).

## Compatibility and reversibility

Existing definitions and record formats remain the source. A derived view
can be deleted and rebuilt. New schema names or public output shapes must
join the register and JSON guide when they actually ship. Pre-alpha
changes can simplify formats without compatibility scaffolding.

## Alternatives

Keeping concepts only in separate guides preserves current behavior but
does not answer cross-concept questions. Reauthoring built-ins as domain
assets duplicates authority. Introducing a general RDF runtime is
unnecessary for a finite view of relationships the product already reads.
The normalized view can later feed the standards projection or #273's
PROV export without making either a runtime dependency.

## Evidence and tests

Use golden views and semantic comparisons with existing verbs over the
same snapshot; add permutations/rebuilds to test stable identity and
ordering. Exercise positive witnesses, ambiguous targets, absent and
unread roots, stale definitions and wrong subjects. The fake worker remains
a fixture, not evidence about a real model's behavior.

For any new decision kernel run extraction, Lean, axiom audit and mutants
before wiring; run quality/unit for implementation. A rendering-only
portion stays tested with an explicit register exclusion if required.

## Rollout

1. #332 (L, Later): inventory, finite normal form and sourced fixture.
2. #332: exact CLI/schema amendment, proofs for new read decisions, passive
   query wiring and docs.
3. #146 (L, Later): validator/profile experiment, then contract consuming
   path and evidence binding; keep declared effects separate.
4. #286: add the cross-concept scenario to the full journey.
5. #273: reuse these identities if its separately named consumer needs
   provenance export.

## Unresolved questions

Before public query wiring: the smallest CLI extension and stable JSON
normal form. Before tool-contract wiring: dialect/subset, consumer,
validator pin and trust boundary. These are engineering decisions supported
by the fixtures; they do not block the existing native domain vocabulary.

## Decision log

- 2026-12-17: Accepted the optional compiled read declaration on tool nodes (#146), separate from calls and private checks.

- 2026-12-02: drafted after the owner's ontology review. #332 owns the
  derived execution view; #146 retains schemas/effects, and existing
  harness-binding ownership is preserved. No new inspection command or
  tool-validation capability is claimed by this RFC alone.
- 2026-12-02 (triage): kept as a draft in Later; not accepted, so nothing
  is built on it. Reasons: its public surface is not designed yet (the
  first unresolved question), it is the largest of the four follow-ups, and
  it has no consumer until the journey (#286, v0.6.0-dev.58) closes. It is
  next in line after dev.58; its first slice (the inventory, the normal
  form and the fixture against `agent inspect`) can then be accepted on its
  own. #146 stays behind it. See the
  [standards decision](2026-12-02-ontology-standards-decision.md).
- 2026-12-03: proposed owner-review amendment after dev.60; stage 9 is now the named consumer and dev.64 the scheduled first slice. Added internal model constraints and evidence matrix; no acceptance or public API change.
- 2026-12-03 (#332, dev.64): accepted under the standing acceptance of 21
  November 2026, in the text of the owner's amendment (#348), for the first
  slice only: the theorems above, then the inventory, the finite normal form
  and the fixture. Public query wiring and #146 stay out and keep their
  `blocked_on` lines.
- 2026-12-03 (#332, dev.64): first slice built as recorded under "As
  built"; implementation `in-progress`. No kernel and no public surface.
- 2026-12-04 (#358, dev.68): amended with the exact command and JSON of
  `agent view` and its question, and accepted under the standing rule;
  the question's theorems are proved before it is wired and link the
  shipped `instance::interpret`. Stage 9 of the journey replays it. The
  public-query blocks are lifted; #146 keeps the contract rows.
- 2026-12-18 (#492, simplification RFC): the execution view (`kb agent view`),
  its kernels' laws, mutants and claims rows, and stage 9 of the journey were
  removed; `implementation: removed`. The text above stays as the record.
