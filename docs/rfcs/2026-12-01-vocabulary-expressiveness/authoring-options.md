# Domain authoring alternatives

Companion to [the capability RFC](../2026-12-01-vocabulary-expressiveness.md).
#282 owns the decision. These are candidate examples, not a claim
that either new frontend is implemented in Writfold.

## What is being selected

| Concern | Native TOML candidate | Standards candidate |
|---|---|---|
| Operational tools, skills, gate wiring, plans and lifecycles | Existing Writfold definitions and proved operations | Same existing definitions and proved operations |
| Domain classes and subkinds | Writfold `kind` / `is_a` declarations | RDFS classes / `rdfs:subClassOf` |
| Concept labels and broader concepts | A separately specified native concept vocabulary, if needed | SKOS concepts, labels and `skos:broader`; not interchangeable with class inheritance |
| Typed attributes and relationship bounds | New Writfold constraint definitions in TOML | A documented SHACL subset in Turtle |
| Instances | Existing authored asset and relationship records | Same records, with a rebuildable RDF projection |
| Judgment | Finite native constraint model, proved kernels | Bounded lowering to that model, or a clearly scoped external-checker gate; the comparison must choose and explain which |
| Admission and freshness | Writfold calculus and evidence binding | Writfold calculus and evidence binding |

TOML is a serialization format. Candidate A defines a Writfold-specific
language and takes responsibility for its semantics, documentation,
diagnostics and evolution. Candidate B reuses external semantics but must
specify its supported profile, reject unsupported constructs, and account
for parser, projection, lowering or external-engine trust.

RDFS domain/range axioms can infer types; they do not have the same meaning
as rejecting an endpoint of the wrong declared type. Use the SHACL shape
for that validation requirement. SKOS's broader concept relationship is
also not a substitute for `rdfs:subClassOf`.

## A: a native language serialized as TOML

The capability RFC supplies the complete candidate layout. For example:

```toml
# .writfold/vocabulary/kinds/postgres-database.toml
schema = "writfold-asset-kind/1"
kind = "postgres-database"
description = "A PostgreSQL database"
is_a = "database"
```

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

The standard candidate below expresses the structural counterparts of
these constraints plus the criticality enum and database endpoint example.
Status selection, source identities and scope completeness still belong
to the projection/observation contract in either candidate.

## B: standard domain vocabulary and shapes

The class declarations are authored vocabulary; the individual records at
the bottom illustrate a derived projection of native instances. Combining
them in one graph here makes this small example independently runnable.
An adopted frontend must preserve the distinction and source mapping.

```turtle
@prefix ex: <https://writfold.dev/examples/vocabulary/> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .

ex:Service a rdfs:Class .
ex:Team a rdfs:Class .
ex:Database a rdfs:Class .
ex:PostgresDatabase a rdfs:Class ; rdfs:subClassOf ex:Database .

# Derived instance data: authored records retain their existing identities.
ex:api a ex:Service ;
    ex:latencyBudgetMs 250 ;
    ex:criticality "high" ;
    ex:ownedBy ex:platform ;
    ex:usesDatabase ex:db .
ex:platform a ex:Team .
ex:db a ex:PostgresDatabase .
```

```turtle
@prefix ex: <https://writfold.dev/examples/vocabulary/> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .

ex:ServiceShape a sh:NodeShape ;
    sh:targetClass ex:Service ;
    sh:property [
        sh:path ex:latencyBudgetMs ;
        sh:datatype xsd:integer ;
        sh:minInclusive 0 ;
        sh:maxInclusive 9223372036854775807 ;
        sh:minCount 1 ; sh:maxCount 1
    ] ;
    sh:property [
        sh:path ex:criticality ;
        sh:datatype xsd:string ;
        sh:in ( "low" "medium" "high" ) ;
        sh:minCount 1 ; sh:maxCount 1
    ] ;
    sh:property [
        sh:path ex:ownedBy ;
        sh:class ex:Team ;
        sh:minCount 1 ; sh:maxCount 1
    ] ;
    sh:property [
        sh:path ex:usesDatabase ;
        sh:class ex:Database ;
        sh:minCount 1
    ] .
```

No OWL reasoner, SWRL rules or remote imports are required for this example.
Do not generalize its behavior to all SHACL, RDFS or SKOS constructs.
The shape's class membership is checked against the supplied subclass
graph. Missing graph data is not the same thing as a proof that no source
declaration exists.

## The operational boundary is shared

Neither a primitive type check nor a SHACL conformance report authorizes
retirement. The existing lifecycle and gate machinery still binds a
decommission result to the asset, requested edge and current inputs.
The candidate operational declaration remains TOML in both alternatives:

```toml
# Proposed extension; not an implemented schema.
schema = "writfold-transition-policy/1"
id = "retire-service"
lifecycle = "service"
from = "deprecated"
to = "retired"
require = ["gate:decommission"]
```

## Structural example checks

The expected native column is the RFC's specification, not an executed
native implementation. The incomplete-scope and missing-ancestor rows
are intentional differences; an integration must preserve them.

| Case | Native expected | SHACL result on supplied graph |
|---|---|---|
| Valid service, PostgreSQL database, one team | fits | conforms |
| Integer field supplied as a string | misfit | does not conform |
| Second distinct owning team | misfit | does not conform |
| No owner in a fully accounted inventory | misfit | does not conform |
| Duplicate link to the same team | fits; one distinct owner | conforms |
| Valid supplied graph, but inventory coverage is incomplete | unknown | conforms |
| Parent declaration cannot be read; subclass triple absent | untyped | does not conform |

Checked on 2026-12-01 using pySHACL 0.40.2 and RDFLib 7.6.0, with `inference="none"` and SHACL advanced features disabled. Seven expected outcomes matched. The partial-scope case intentionally supplies the same graph as the valid case: the missing scope information is outside that graph.

The external engine is an executable reference for this small structural
subset, not a proof oracle. The language issue still needs the actual
Writfold projection contract, diagnostics, supported-profile boundaries,
deployment evaluation and a recorded selection. A passing graph with
unaccounted inputs must never become a clean admission result.

## Sources

- [RDFS class and property vocabulary](https://www.w3.org/TR/rdf-schema/)
- [SKOS broader concepts](https://www.w3.org/TR/skos-reference/#semantic-relations)
- [SHACL validation](https://www.w3.org/TR/shacl/)
- [SPARQL dataset absence](https://www.w3.org/TR/sparql11-query/#neg-notexists)
