# Worked examples for Writfold's notions

Draft companion to #255/#256/#257/#258. All RDF mappings and wf terms below
are proposed. The product's existing TOML/JSON/Markdown records remain the
authority for its operational objects. This example is a read-only projection
of their meanings, with additional proposed claim/premise/lesson concepts.

## Proof obligations first

Apply the [proof plan](proof-plan.md): projection must preserve identity, order,
scope, evidence class and the decisions made by existing kernels. Policy
lowering must preserve the declared profile's judgments. A shape pass, a query
row and an admitted operation are separate results.

The source snapshot is main df4a4629dbf5cedb1092079b4e2898054cc266e6.
See the current [agents](../../guide/agents.md), [gates](../../guide/gates.md),
[plans](../../guide/run-graph.md), [research](../../guide/research.md) and
[delivery](../../guide/delivery-modes.md) guides. Their existing proof status is
in [assurance](../../guide/assurance.md); new graph mappings are not proved.

## Files and how to read them

- [notions.ttl](examples/notions.ttl): one synthetic change/review scenario,
  including definitions, historical records and proposed knowledge objects.
- [notion-shapes.ttl](examples/notion-shapes.ttl): a selected structural subset
  for tools, skills, profiles, gates, steps, receipts, invocations and candidates.
- [requirements.rq](examples/requirements.rq): an inspect-only query showing
  which steps name gates.
- [check_notions.py](examples/check_notions.py): exercises the example and
  adverse structural edits using the pinned fixture dependencies.

The fixture namespace urn:writfold:example-vocabulary: is illustrative. Standards
supply RDF, shape, provenance and policy constructs; they do not already define
Writfold's Tool, Skill or Gate. Writfold needs a small documented vocabulary for
those objects and explicit mappings to its existing contracts.

Every suffix V1/V2 is a symbolic revision identity for the example. None is a
real digest, retained Writfold receipt, authenticated assertion or executable
product configuration. The graph includes deliberately ineligible objects:
a proposed claim, an unaccepted waiver and an unreviewed lesson use. Structural
validity does not make those eligible.

For real exports, revision links may be computed from joined canonical records
and their snapshot rather than stored again in every record. The example does
not prescribe adding all its fields to the operational JSON schemas.

## 1. Tools, skills and agent profiles

repoReadV1 and gitDiffV1 name tool definitions. verifyClaimsV1 names an exact
instruction revision, the two tools it needs and a plan template.
reviewerV1 grants those tools and names verifyClaimsV1 then summariseV1 through
an explicit rdf:Seq.

The profile's closure must resolve exactly one definition per reference and
cover each skill's required tools. Removing git.diff from the profile's grants
can leave well-formed RDF while compose::closure refuses the profile. Pointing
requiresTool at a GateDefinition fails the example's shape.

The sequence is significant. An RDF graph is unordered; an explicit numbered
sequence lets the projector preserve the existing instruction order. Its
normalizer must check unique, contiguous membership and correct member types.
The example shapes do not implement that entire check.

The skill's instructions remain prose. Writfold can bind the exact bytes,
declared tools, plans and needs, and judge the resulting evidence. No SHACL
shape or Lean proof here claims that an arbitrary model obeyed the prose.
Tool effects, sandbox grants and argument/result contracts remain separately
groomed work (#146/#159); a tool definition today is a harness name and description.
JSON Schema and the Rust jsonschema crate are candidates for future structured
argument/result validation. That contract remains separate from graph metadata
and from a proof of what the tool's execution does.

## 2. Gates, checklists and grounding

The fixture represents all five existing gate classes:

| Example | Class and question | What can meet it |
|---|---|---|
| unitV1 | Mechanical: did the declared check pass for these bytes? | A current mechanical pass; this example accepts satisfied only |
| ciV1 | Observed: what did an external check observe? | An appropriately bound result, with any configured freshness policy |
| reflectionReviewedV1 | Attested: what review statement was made? | A current accepted attestation |
| backfilledV1 | Run-record: do the required run records exist? | The declared run-record check |
| groundingReviewV1 | Checklist: were the declared review items covered? | Accepted covering rows for every required item; standing remains attested |

The SHACL Gate shape checks class names and basic fields. Existing class/accept
compatibility, exact scope matching, freshness, evidence order and acceptance
remain Writfold decisions. A complete shape suite can also express some
structural combinations, but must not introduce a second acceptance algorithm.

The grounding example uses reviewScopeV1, implementsClaimV1 and claimReviewItem.
A scope must name the actual review universe; citations must resolve and retain
their evidence class; required items must have eligible covering evidence.
This proves traceability and declared coverage. Whether the prose conclusion
follows from the cited source remains an explicitly reviewed claim unless a
separate formal domain checker establishes it.

The bare SHACL file cannot detect an omitted input file. The Writfold adapter
must account for the required inventory before interpreting a checker report.

## 3. Guardrails and policy at a use site

commitGuard illustrates a matched call requiring unit. Its match text is an
explanatory field, not a replacement for the current command parser/guard rules.
The example's ODRL Set describes advancing implement only with a duty to obtain
current gate evidence.

wf:AdvanceStep and wf:ObtainCurrentGateEvidence are custom profile terms.
#257 must define and prove their lowering before they can be executed.
An ODRL document stored in the KB does not become installed policy.

A guard's job is to judge the request at its use site. A gate supplies a standing;
policy determines whether that standing meets the requirement. Existing kernels
then decide prepare, guarded call, advance or handoff. The guard can only judge
calls the harness or receiver presents to it.

| Input change, all other inputs fixed | Expected Writfold judgment |
|---|---|
| Current unit pass, all other required facts hold | unit meets its strict requirement |
| A newer applicable unit failure exists | Earlier pass cannot make unit met |
| Receipt names another subject/run | It cannot discharge this requirement |
| Subject, gate definition or required pin moved | Rejudge; previous receipt is not current evidence |
| Unknown checker, missing required input or truncated report | Requirement remains unknown/unmet; no admission |
| waiverExample names unit | Waiver is retained but not accepted by this strict gate |
| A different gate explicitly accepts waived | An allowed exception remains labelled waived |
| Proposed lesson says to omit unit next time | unit remains owed until a separately adopted policy change |

These rows are decision/proof requirements tied to existing operations, not
results of the SHACL example runner.

## 4. Runs, plans, steps, splices and loops

runA retains a policy revision and a plan snapshot. changeSteps orders research,
implement, review and reflect. A step is identified by its run and full path,
including splice/round identity; an entity label alone is insufficient.

The example query returns the direct gate requirements of research, implement
and reflect. Review instead owes a delivery mode. The query does not compute the
effective obligation closure, inherited requirements, current step or admission.

A plan advance must rejudge the effective requirements and policy against the
current subject. Splices preserve the existing prefix and required work.
Skipping is a recorded exception with a reason; an unskippable step refuses it.
A completed step can later read stale without moving history back.

round1 represents loop history. A selected loop also needs its actual retained
template and min/max bounds; the existing plan::round kernels own admission,
another-round and exhaustion decisions. The fixture does not claim to encode a
complete loop template or to evaluate a loop. Domain relation edges never
implicitly become step-order edges.

The [flow contract](flow-contract.md) gives the composition rules across these
operations. It does not add a stored worker phase machine.

## 5. Invocations, reports, receipts and delivery

invocation1 records preparation under reviewerV1, closureV1, inputV1 and packetV1
for one run and step. It is a prov:Entity, not an observed model execution.
The example's Invocation shape rejects typing this preparation record as a
prov:Activity. An actual separately observed execution may have its own Activity.

candidate1 binds one payload revision to invocation1 and claimsReportV1.
Preparing the candidate does not advance the plan. The existing invocation.bound
check rejects the wrong run/step/profile/closure or conflicting live payloads.
A second report with different bytes must not become ready through graph
deduplication.

checkExecution1 illustrates a directly observed gate process; unitReceipt1 is
its result. PROV-O links their lineage. The gate judgment still uses the newest
applicable receipt and current binding. Serializing prov:wasGeneratedBy alone
does not authenticate the activity.

A delivery mode governs checks over its candidate. Posting is separately
recorded; a statement that a post occurred remains a statement. A strict
receiver independently rejudges required evidence under its policy.

## 6. Knowledge, premises and learning

implementsClaimV1 identifies one assertion, its source revision, citation, scope
and proposed disposition. The direct package/contract triple is also explicit:
RDF reification by itself does not assert that triple.

premise1 references that exact claim. Because the example leaves it proposed,
the reference alone cannot qualify it for a plan. #256/#257 supply the evidence,
scope, conflicts and revision eligibility contracts.

finding1, investigation1, decision1 and checkpoint1 show how a question about
the claim remains attached to an honest work record. Their operational meanings
remain those of the canonical records; the graph helps navigate them.

lessonV1 is a scoped proposal derived from an outcome. lessonReview1 has not
accepted it. lessonUse1 records a later reference but cannot manufacture review,
applicability or improvement. #108 retains ownership of lesson review/use
records. Even an accepted lesson does not rewrite a skill, gate or policy;
that takes a separate reviewed and pinned change.

## 7. Remaining supporting notions

| Notion | Example or existing source | Standard representation and decision boundary |
|---|---|---|
| Taxonomy | workConcept, reviewConcept | SKOS labels/broader; broader is not subclass or execution order |
| Ontology/class | wf:ToolDefinition and other declared classes | RDFS vocabulary; supported profile defines interpretation |
| Asset/source revision | subjectV1, contractDocV1 | RDF identity + PROV Entity; retain locator and exact revision |
| Relationship/assertion | packageA implements identityContract / implementsClaimV1 | Triple plus identified claim; origins and scope remain separate |
| Citation | sourceCitation1 | Pointer to exact source; existing grounding/freshness judgments still apply |
| Scope/review unit | reviewScopeV1, claimReviewItem | Explicit inventory and membership; complete only with accounted inputs |
| Context packet | packetV1 | Retained inputs and source links; emitted does not mean read |
| Catalog/import | sourceCatalogV1 | Provenance of an import; current catalog ownership/no-partial-write contract remains |
| Store/pointer | docsStore, contractPointer | Stable logical identity; local checkout path is not entity identity |
| Policy/definition pin | policyV1, closureV1, scopeBytesV1 | Exact bound revisions; drift judged at use, history retained |
| Attestation/waiver | reviewStatement1, waiverExample | Distinct evidence classes; reported actor is not authenticated |
| Handoff | Existing handoff check over the candidate/required gates | Receiver independently judges complete required evidence |
| Reflection/lesson | reflectionReviewedV1, lessonV1 | Run records and explicit review; no automatic policy adoption |
| Delivery post | Existing posted record | PROV may describe reported activity, preserving its attested class |

This inventory covers the observable notions used by the current guides and this
proposal. CLI flags, UI views and every internal helper type are not separate
ontology concepts. If implementation adds a decision-bearing concept, extend the
inventory, semantic contract, proof ledger and adverse case together.

## Validation and limits

Run in an isolated environment with the versions in
[fixture-requirements.txt](examples/fixture-requirements.txt):

~~~sh
python3 check_notions.py
~~~

The script reads sibling files, validates the base graph and selected edits,
and evaluates the illustrative query with RDFLib. It deliberately includes
structurally valid cases that would not meet Writfold's semantic requirements.

On 30 November 2026, the runner passed 13 expected structural outcomes and the
three-row direct-requirement query using pySHACL 0.40.2 and RDFLib 7.6.0. Nine
malformed variants failed their expected SHACL constraint. The base graph and
three semantically insufficient variants remained structurally conformant.

No Writfold RDF reader, Rust dependency integration, ODRL evaluator, operational
transition or new Lean proof is exercised by that script. The structural
profile is deliberately partial; extending it requires additional examples and
the proof/integration work assigned above.
