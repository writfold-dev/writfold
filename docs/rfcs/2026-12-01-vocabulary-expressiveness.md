---
rfc: "2026-12-01-vocabulary-expressiveness"
title: "Vocabulary expressiveness: subkinds, typed fields, relation constraints and gates on transitions"
status: draft
implementation: not-started
authors:
  - tknawara
created: 2026-12-01
updated: 2026-12-01
issue: "https://github.com/writfold-dev/writfold/issues/280"
milestone: "Later"
supersedes: []
superseded_by: []
blocked_on:
  - "https://github.com/writfold-dev/writfold/issues/282"
  - "https://github.com/writfold-dev/writfold/issues/275"
  - "https://github.com/writfold-dev/writfold/issues/276"
  - "https://github.com/writfold-dev/writfold/issues/277"
  - "https://github.com/writfold-dev/writfold/issues/278"
---

# RFC: Vocabulary expressiveness

## Proof obligations

These are implementation obligations, not proofs supplied by this document.
The existing calculus remains the specification of Writfold's decisions.
The user vocabulary of 30 November remains the first slice. This amendment
records selected capability requirements from #280 without replacing #275–#279.
The domain-authoring syntax is conditional on #282; the examples below
are a candidate, not an adopted format.

### Kernels, laws and links

Interfaces below describe the required inputs and results; use existing
nominal types where possible. A successful read supplies a value; a failed
read supplies an explicit unresolved case, never a default value.

| Operation in `writfold_core::vocab` | Inputs and result | Calculus and link obligation |
|---|---|---|
| `kind_member` | A finite declared single-parent graph, actual and expected kind, and an account of unread declarations; returns `Fact` and a witness path when met | Law V membership extended by finite reachability; law U's `search`. `kind_member_implements` links the Rust operation to the Lean reachability specification. A bounded search that runs out is unknown. |
| `field_fit` | A declared scalar constraint and an observed value: string, boolean, signed integer, null, unsupported value or unresolved; returns `Fit` | Law V, with scalar predicates stated in `Calculus/Vocabulary.lean`; `field_fit_implements`. Inherited constraints are combined through `Fit.all`, not overwritten. |
| `relation_bounds` | Minimum, optional maximum, count of distinct resolved matching targets, and completeness of the declared relation scope; returns `Fact` | Law U for a whole-scope answer; a witnessed excess is a failure even when the scope is partial. `relation_bounds_implements` links to a finite-set specification. Law R resolves identities before counting; resolution ambiguity is not itself a cardinality rule. |

Use the existing law T `Life.ofTable`, law L `passage::pass`, gate requirement
evaluation, law P evidence binding and the existing freshness rules for
transition policies. Do not add a parallel policy evaluator. Any new pure
decision needed to bind or select transition evidence must have its own
calculus statement and implementation link before wiring.

`relation_bounds` is deliberately conservative: a known count above the
maximum is unmet; otherwise an incomplete scope is unknown; in a complete
scope the count must lie within the declared bounds. An invalid declaration
is a definition error, never a relaxed bound. Counting means distinct target
identities, not relationship files. The caller must account for every
potential member of the declared scope; passing an unchecked count is not
the implementation of the finite-set specification.

### Theorems and mutants

| Required theorem | Statement | Mutant it must reject |
|---|---|---|
| `kind_member_sound` | A met answer names an actual path of declared parent edges, or the same resolved kind. | Treat any two known kinds as related. |
| `kind_member_complete_on_valid_graph` | Exhaustive traversal of a valid finite graph finds every ancestor. | Inspect the immediate parent only. |
| `kind_absence_needs_whole` | No path is reported only after the relevant declaration universe is accounted for. | Treat a missing parent or exhausted budget as unrelated. |
| `field_fit_sound` | A fit satisfies the declared primitive, bounds and enumeration; no string-to-number or boolean-to-integer coercion. | Coerce `"250"` or `true` into an integer. |
| `inherited_constraints_conjoin` | A child instance satisfies every applicable ancestor constraint as well as its own. | A child declaration replaces a parent's required field or weaker bound wins. |
| `distinct_targets_count_once` | Repeating a link to the same resolved target does not increase the count. | Count relationship rows. |
| `relation_conforms_needs_whole` | Conformance needs every potential scope member accounted for. | Certify one owner after a truncated scan. |
| `relation_excess_is_witness` | More than the maximum distinct resolved matching targets is unmet, even with a remainder. | Let unknown hide a witnessed second owner. |
| `relation_missing_needs_whole` | Too few targets is unmet only when the scope is whole; otherwise unknown. | Turn an unread directory into zero owners. |
| `transition_clean_requires_current_bound_evidence` | A clean policy-controlled transition has all named requirements met for this subject, edge and input snapshot. | Reuse a passing receipt for another asset, edge or old definition. |
| `transition_requirement_coverage` | Every requirement in every matching policy contributes a fact; a missing result remains unknown. | Omit an unread gate and pass an empty fact list. |
| `transition_exception_never_clean` | Only a declared way past can use a reason, and it remains on-record. | Let any `--note` turn failed requirements into a clean change. |
| `transition_final_stays_final` | A gate pass never permits an edge out of a final state. | Let admission bypass `Life.ofTable`. |

Reuse existing theorems where they imply a row; record that derivation in
the claims and mutant registers. Names are obligations, not a request to
duplicate laws or to declare ordinary data-format code proved.

Every new decision is extracted with Charon/Aeneas and linked in
`proofs/laws.toml`. Register new schema names under the existing definition
sort, regenerate the pages, and run `scripts/release claims` before wiring.
No `sorry`, added axiom or tested-only decision discharges these obligations.

### Tested and unproved; referents, universes and sites

TOML/JSON parsing, directory and Git reads, diagnostics, receipt lookup and
rendering remain tested boundaries. Tests inject missing files, unreadable
declarations, duplicate identities, old snapshots and edits during a write.
Raw JSON value types must survive extraction: a flattened SQLite string is
not evidence that the authored value was a string or an integer.

The referent of a constraint result is `(constraint identity, subject
identity, vocabulary digest, KB snapshot)`. A transition adds the exact
from/to edge, record digest, selected run and evidence bindings. A recorded
result is a receipt; it does not change the underlying facts into truths.

The first relation universe is the KB root's asset and relationship
inventory at one pinned snapshot. Attached stores, external repositories
and unbounded traversal are excluded by the declared profile. The report
names that scope, exclusions, every unresolved input and any truncation.
It never describes absence from this scope as absence from the world.

Reads flag; vocabulary checks report fits, misfits and unknowns; local
record/catalog writers retain the first slice's admission rules. Cross-record
relation requirements are checked over a snapshot by `vocab check` and its
gate, so a person can create an asset and then its ownership link without a
new multi-record transaction. A guarded state transition refuses an unmet,
stale, unbound or unknown required gate. Add rows to `assurance.md` for each
new claim and each enforcement site.

## Summary

Allow a team to express a small taxonomy, typed scalar attributes, required
relationships with bounded cardinality, and evidence required for a
lifecycle transition. Keep Git-authored records authoritative and SQLite
rebuildable. TOML remains the operational configuration surface. The first vocabulary
slice is also TOML. For the additional domain constraints, compare native
TOML with RDFS/SKOS and SHACL before freezing the authoring format. Lean
specifies the meaning of Writfold-owned judgments. These are separate
responsibilities.

This is a selective amendment of the 30 November user-vocabulary RFC and
the dispositions in #274 and #280. It does not supersede either foundation
RFC in full. A finite native constraint model is the baseline for comparison; the domain
authoring language is not selected by this amendment. The comparison must
choose an implementation and assurance boundary explicitly. Neither a new
runtime nor a permanent native-only language is implied by the feature list.
See [the authoring alternatives](2026-12-01-vocabulary-expressiveness/authoring-options.md).

## Motivation

On 1 December the owner reviewed the grooming, agreed that expressive power
had been narrowed too far and asked for comments, issues or RFCs. The
concrete requirements below supply the need previously missing from #280:

1. `postgres-database` is a kind of `database`; a relation expecting a
   database should accept it without enumerating every descendant.
2. A service's `latency_budget_ms` is a non-negative integer, not an
   arbitrary non-empty value; `criticality` is one of a declared set.
3. Every service has exactly one owning team within the declared inventory.
4. Moving a service from deprecated to retired requires current evidence
   from its decommission gate.
5. A plan uses these records, notices their revisions changing, and retains
   a reflection that can propose a reviewed vocabulary or policy change.

These are user-domain requirements. Formalizing Writfold's own tool, skill,
gate and step records does not by itself implement them. Syntax alone is
also insufficient: each declaration below must reach an exercised checker.

## Behaviour

The TOML examples are candidate A for #282, not accepted new schemas
or commands exercised on today's binary. Candidate B expresses domain
classes and constraints with RDFS/SKOS and SHACL; its example is linked
above. The capability and proof obligations apply to either choice.
Existing record envelopes, IDs and citation tokens are retained.

```toml
# .writfold/vocabulary/kinds/postgres-database.toml
schema = "writfold-asset-kind/1"
kind = "postgres-database"
description = "A PostgreSQL database"
is_a = "database"
```

The `is_a` key is optional and names one declared parent. No multiple
inheritance in this slice. Parent chains must be acyclic; missing or unread
parents are unresolved. Instances keep their authored kind; the parent
membership is derived and includes a path explaining it.

```toml
# .writfold/vocabulary/fields/service-latency-budget.toml
schema = "writfold-field-constraint/1"
id = "service-latency-budget"
kind = "service"
field = "latency_budget_ms"
type = "integer"
required = true
minimum = 0
```

```toml
# .writfold/vocabulary/fields/service-criticality.toml
schema = "writfold-field-constraint/1"
id = "service-criticality"
kind = "service"
field = "criticality"
type = "string"
required = true
values = ["low", "medium", "high"]
```

One flat TOML file per named constraint. Fields refer to top-level authored
asset keys; no new asset envelope, arbitrary JSON paths or executable
expressions. First primitives: string, boolean, signed 64-bit integer;
string enumerations and inclusive integer bounds. A present null or value
of the wrong type is a misfit; an absent optional field is allowed; an
unread asset is untyped. Integers outside the supported range are refused,
never rounded. `required` also retains the base vocabulary's non-empty
rule, while `0` and `false` count as present. Duration values use explicitly
named integer units such as milliseconds in this slice; general duration
syntax, floats and nested schemas require a later amendment.

```toml
# .writfold/vocabulary/constraints/service-owner.toml
schema = "writfold-relation-constraint/1"
id = "service-owner"
kind = "service"
relation = "owned-by"
direction = "outgoing"
target_kind = "team"
statuses = ["explicit"]
minimum = 1
maximum = 1
```

The matching relation definition must separately type its endpoints.
This first profile handles outgoing edges and distinct targets. The
required `statuses` list states which authored relation states count;
it is not an assertion that their contents were externally verified.
Two files pointing at the same team still describe one owner. Two distinct
resolved teams violate the maximum. A wrong-type endpoint is also reported
by the base vocabulary checker, never silently accepted as a good relation.
An unresolved endpoint or unread potential relation leaves a remainder.

```toml
# .writfold/vocabulary/transitions/retire-service.toml
schema = "writfold-transition-policy/1"
id = "retire-service"
lifecycle = "service"
from = "deprecated"
to = "retired"
require = ["gate:decommission"]
```

The policy attaches to an already-declared lifecycle edge. V1 accepts
non-empty lists of existing `gate:<id>` requirements only. It does not add
an expression language or a new gate class. Every matching policy applies;
multiple policies conjoin. Missing gates, invalid references or an omitted
fact are unknown/refused, never equivalent to no policy.

Proposed invocation: `writfold kb status harbor-api --set retired --run R`.
`--run` selects an explicit existing run for policy-controlled asset or
relationship transitions. There is no implicit current-session fallback.
The selected gate must be bound to this subject, edge and pinned check
inputs using Writfold's evidence-binding machinery. A pass elsewhere in
the run, or a bare successful command exit, is insufficient. The wiring
must specify the retained binding input and its source scope in the guide
and demonstrate wrong-subject and wrong-edge rejection before release.

Lifecycle `past` rules retain their existing meaning. A note alone does not
create a way past; a declared exceptional edge remains on-record, including
the requirements it passed over. A clean-only edge with failed requirements
is refused even if a note is supplied. Gates never override final states.

`kb vocab check` gains constraint results with subject and declaration
citations. Preserve its existing outcome/exit convention: conforms exits 0;
misfit or unknown exits 2; unread/invalid definitions exit 3. With `--json`,
extend the vocabulary report with constraint identity, subject, snapshot,
result, witness identities and remainder. No vocabulary still behaves as
before; a field or constraint without its referenced kind is an invalid
declaration, not an inert directory.

`vocab check --since REV` distinguishes the transition observed in Git from
the current validity of the resulting snapshot. A before/after diff alone
cannot establish which gates were checked at each intermediate change.
Show unknown where an exact transition binding is absent. Do not claim
that this check prevents hand edits or observes every intermediate event.

## Design

### One normalized constraint model, with an explicit frontend choice

For either frontend, parse definitions to a finite model: kinds and parent links, scalar
constraints, relation bounds and transition requirement lists. Resolve
references, account for unread inputs, then call the pure kernels. No
decision in TOML readers, SQL predicates or rendering substitutes for a
registered kernel decision. SQL may select candidates; selection coverage
must be checked, and rebuilding the index must preserve results and witness
identities for the same snapshot and definitions.

Apply every ancestor's field and relation constraints conjunctively.
Children cannot remove parent requirements by reusing a field name.
`kb lint` rejects cycles, unknown references, duplicate constraint IDs,
unsupported keys/types, inverted bounds, empty enum/status/require lists
and incompatible primitive declarations for one field. Constraints with
incompatible bounds or disjoint enum sets are invalid definitions; they
are not silently made permissive. Effective constraints and their source
locations are shown in `kb vocab`.

### Snapshot and write boundary

Each evaluation binds the vocabulary, applicable records, scope definition
and gate/checker definition inputs. An edit to any of those invalidates a
recorded result under the existing pin rules. Rebuilding SQLite cannot
make old evidence current.

For a guarded write, include the subject's expected digest and the inputs
that determined admission in the write preconditions. Extend the existing
`spec/KbWrite.tla` model if its protocol does not yet compare that complete
read set at the write's linearization point. Exercise an intervening change
to a gate definition, relation or vocabulary, not just the asset being
written. Do not assert atomicity against uncontrolled external file edits;
state the writer/locking assumptions and retain the judged snapshot. The
existing concurrency issue #281 remains relevant.

### A worked knowledge-to-improvement journey

Use one fixture through all stages:

1. Declare service, database, postgres-database and team, their fields and
   ownership constraints. Show good data, two owners, an absent owner,
   wrong scalar types, a missing ancestor and a partial relation scan.
2. Query a PostgreSQL asset through database membership and retain the
   authored source and derived witness separately.
3. Pin a plan step to the actual record revisions it relies on (#257).
   Retrieval alone creates no premise. Changing an owner or a vocabulary
   declaration invalidates the relevant check; an unchanged premise record
   does not disguise that policy drift.
4. Run the required gate for a prepared subject/edge binding. Refuse absent,
   failed, stale and wrongly bound evidence; then exercise a valid change.
   Exercise a declared on-record exception separately from a clean change.
5. Record a reflection through existing records. A proposed rule change is
   reviewed Git text; it is not automatically activated or self-certified.
   Recheck the fixture under the changed vocabulary. Keep previous receipts
   pinned to the earlier meanings and show their current status honestly.
6. Rebuild SQLite and replay the same snapshots: answers, witness identities
   and evidence status agree. Record expected versus actual output and
   mark any unavailable stage as planned, never as an exercised pass.

The example also maps Writfold's tool, skill, gate, step, run, evidence and
reflection roles to the actual commands/files used. A tool declaration
does not establish an observed invocation, a skill declaration does not
prove it was followed, and structural conformance does not establish gate
admission. Reuse #279's fixture/guide and #257's premise work rather than
building a second plan or reflection subsystem. Website #113 may describe
the result as built only after the example runs on the release binary.

### Decide domain authoring before extending its syntax

The entity-specification RFC's alternatives need a narrower rationale.
SPARQL supports `ASK` and `NOT EXISTS` over a chosen dataset; SHACL can
require values and bound their count. Neither establishes that the input
dataset is complete knowledge of the world. Writfold must still own the
declared scope, unknown handling, provenance and evidence freshness.

#282 compares two authoring paths on the same structural cases: native
TOML declarations, and standards-authored vocabulary/shapes with a bounded
frontend or a clearly scoped external-checker gate. RDFS class membership
and SKOS concept hierarchy are different notions; show which one is used.
Do not treat an RDFS domain/range axiom as an endpoint-validation constraint.

Evaluate one optional SHACL command-gate recipe over a disposable projection
as an executable reference for the structural subset.
Record the projection mapping, supported subset, pinned checker version,
diagnostics, failure handling and input bindings. If projection cannot
account for the native scope, its result cannot certify that scope.
For each alternative designate exactly one authoritative domain declaration:
TOML in candidate A, standard vocabulary/shapes in candidate B. Existing
asset/relationship instances stay authoritative in their native files; RDF
data projected from them is rebuildable. Do not require users to synchronize
equivalent TOML and SHACL schemas by hand. A generated shape in candidate A
is also derived. No full-language equivalence is claimed or needed.

The comparison must include an incomplete input for which SHACL's result
over the supplied graph can differ from Writfold's whole-scope judgment.
Explain the difference instead of mapping external `conforms` directly to
admission. An external checker remains tested/trusted evidence; a proved
consumer does not prove that checker's implementation.

This is a bounded conformance exercise, not a new benchmark programme.
Choosing a small native TOML language after it is a valid result, but the
decision must acknowledge that Writfold then owns that language and its
evolution. Choosing a bounded standards frontend is also valid if its
supported semantics, parser trust, lowering proof obligations and failure
behavior are explicit. Unsupported constructs must be rejected, not ignored.
Full OWL/SWRL
reasoning, ODRL/Cedar/Rego admission, Omnigraph adoption and a server remain
outside this amendment. Their previous issues need not be reopened.

Primary references:

- [SPARQL 1.1 ASK](https://www.w3.org/TR/sparql11-query/#ask)
- [SPARQL 1.1 absence testing](https://www.w3.org/TR/sparql11-query/#neg-notexists)
- [SHACL data graphs](https://www.w3.org/TR/shacl/#dataGraph)
- [SHACL cardinality constraints](https://www.w3.org/TR/shacl/#core-components-count)

## Compatibility and reversibility

Under candidate A, definitions use flat TOML and new definition schemas;
candidate B must document an equally explicit version/capability contract.
Asset and relationship envelopes do not change. An older binary may reject
`is_a` or ignore new definition directories and cannot enforce this profile.
Deployments relying on these constraints must select a capable binary and
must not treat an old checker exit code as profile conformance. Pin the
binary/checker and profile inputs in receipts. This is a pre-alpha feature,
not a request for compatibility shims.

Removing a constraint changes the vocabulary identity and invalidates
dependent receipts; it does not erase earlier judgments. No new record
kinds or general-purpose reasoning store are introduced.

## Alternatives

- Keep only flat kind lists and non-empty fields: cheapest, but leaves the
  owner's concrete taxonomy and attribute requirements unimplemented.
- Adopt a full semantic-web stack now: unnecessarily couples independent
  capability, storage, authoring and assurance decisions. Evaluate a bounded
  integration first; no blanket incompatibility claim is needed.
- Hand-code every domain gate: possible today, but users cannot inspect or
  reuse one declared model consistently across reads, validation and writes.
- Treat Lean as the user authoring language: it specifies kernel semantics;
  it is not the first interface for a team's inventory declarations.

## Evidence and tests

This PR supplies planning, not runtime implementation or new Lean proofs.
The downstream acceptance suite includes every adverse case in the theorem
table, empty and partial universes, duplicate targets, conflicting inherited
constraints, index rebuild, input drift, wrong-run/subject/edge receipts,
declared exceptions and hand-edited transitions. Each wiring site has a test
that fails when its kernel call or requirement-coverage check is removed.

Run the repository's RFC/frontmatter and documentation checks for the
planning change. Implementation runs claims before wiring, then quality and
unit gates under the repository's normal release process. Do not present
parser tests, external engine tests or a theorem over an unconnected model
as a proof of the runtime decision.

## Rollout

All follow-ups are in **Later** for scheduling; accepted scope is not a
commitment to a new release date or a reason to disrupt dev.42.

0. #282: decide the new domain-authoring frontend and its assurance
   boundary, size M. Does not wait for full runtime implementation. Record
   the decision in this RFC before freezing new authoring schemas or wiring
   them. Pure semantic/proof work may proceed independently.
1. #283: subkinds and typed scalar constraints, size L; after #275–#277.
2. #284: scoped relation requirements and cardinality, size L; after
   the vocabulary base and the taxonomy membership operation.
3. #285: gate requirements on lifecycle edges, size L; after
   #269, #270, #275, #276 and #278, reusing #241 and evidence binding.
4. #286: worked journey and replay of the selected language, size M;
   structural cases can start after the first two slices, while complete
   journey acceptance waits for transitions, #257 and #279.

These are children of #280 and related to #259. Kind aliases remain #24;
tool input/output schema selection remains #146. General duration syntax,
nested attributes, multiple inheritance and open-ended inference are not
silently added to this slice.

## Unresolved questions

1. #282: for the new domain constraints, choose native TOML, a bounded
   standards frontend, or a specifically scoped external gate. Compare
   authoring, interoperability, implementation cost and proof/trust boundary.
2. Record the selected frontend's exact supported grammar, versioning and
   diagnostics before wiring it. The TOML examples are not a shortcut around
   that decision.

These are research/design dependencies, not a request for a further owner
approval before doing the comparison. The RFC stays draft while they are
unresolved. The requested capabilities remain recorded in #280.

## Decision log

- 2026-12-01: drafted following the owner's explicit request to address
  expressive power after the grooming review. The accepted sorts/lifecycle
  and initial vocabulary work remains the base. Implementation has not
  started; the requested capabilities are tracked as follow-ups to #280.
- 2026-12-01: the owner asked which language would express the new notions.
  The initial TOML-first assumption was made explicit as a candidate, not
  accepted silently. #282 now precedes authoring-format commitment;
  this RFC remains draft pending that design evidence. The standing RFC
  process permits the resulting decision to be accepted and recorded
  without stalling for another permission request. No broad inference
  engine or runtime dependency is selected here.
