# Authoring domain knowledge

Draft companion to [project ontology](../2026-11-30-project-ontology.md),
issue #255. This is a proposed user experience, not a supported Writfold
format or command today.

## Recommended first slice

Use existing languages for domain meaning: SKOS for a controlled vocabulary,
RDFS for classes and properties, and SHACL Core for validation. Turtle is the
text syntax for those RDF statements. Keep TOML for Writfold configuration:
which local files form the input, which checker/profile to use, and which
existing gate or plan owes the result. No new ontology language is proposed.

A maintainer defines the domain vocabulary and checks once. Everyday work adds
instances, relationships and evidence using those definitions. A helper can
offer declared fields and produce a reviewable Git patch; it must write the
same files that can be edited by hand. A form/editor is optional, not a new
authority or storage service.

The first worked example has these proposed tracked files:

| File | Author and role |
|---|---|
| .writfold/ontology/build/ontology.ttl | Maintainer: names, concepts, classes and properties |
| .writfold/ontology/build/shapes.ttl | Maintainer: structural validation conditions |
| knowledge/build/package.ttl | User/agent: one particular package |
| knowledge/build/contract.ttl | User/agent: one particular contract |
| knowledge/build/implements.ttl | User/agent: a sourced relationship assertion |
| knowledge/build/README.md | Explanation, scope and ordinary Writfold citations |
| .writfold/ontology/build.toml | Maintainer: explicit file inventory, profile and checker pins; exact keys remain a grooming decision |

A URI identifies a concept or entity; a file path locates its representation.
A moved file does not rename the entity. Prefixes below abbreviate URIs and
do not fetch anything over the network.

## 1. Define terms and classes

Proposed contents of ontology.ttl:

~~~turtle
@prefix b: <urn:writfold:build:> .
@prefix c: <urn:writfold:concept:build:> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .

c:artifact a skos:Concept ;
    skos:prefLabel "Build artifact"@en .
c:package a skos:Concept ;
    skos:prefLabel "Package"@en ;
    skos:altLabel "Build package"@en ;
    skos:broader c:artifact .

b:Artifact a rdfs:Class .
b:Package a rdfs:Class ;
    rdfs:subClassOf b:Artifact ;
    rdfs:label "Package"@en .
b:Contract a rdfs:Class ;
    rdfs:label "Identity contract"@en .
b:version a rdf:Property .
b:implements a rdf:Property ;
    rdfs:label "implements"@en ;
    rdfs:comment "A package is asserted to implement a contract."@en .
~~~

Concepts organize terminology; classes classify instances. A SKOS broader
link does not become a subclass axiom, transitive dependency or permission.
An alternate label does not merge two entity identities. The class hierarchy
is explicitly declared separately.

The small profile must define supported RDFS/SHACL class handling. Start with
explicit types and the standard SHACL handling of declared subclass paths,
without optional OWL/RDFS pre-inference. General ontology consistency checking,
OWL equality reasoning and SWRL derivation are outside this slice. Reject
unsupported operational semantics; retaining an annotation as text is not
implementing it.

## 2. Describe particular things and their relationship

The following three sections together are the example data graph. They are
split into files here to make authorship and changes inspectable.

package.ttl:

~~~turtle
@prefix b: <urn:writfold:build:> .
@prefix e: <urn:writfold:entity:build:> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .

e:example-package a b:Package ;
    rdfs:label "Example package" ;
    b:version "1.0" .
~~~

contract.ttl:

~~~turtle
@prefix b: <urn:writfold:build:> .
@prefix e: <urn:writfold:entity:build:> .

e:identity-contract a b:Contract .
~~~

implements.ttl:

~~~turtle
@prefix b: <urn:writfold:build:> .
@prefix e: <urn:writfold:entity:build:> .
@prefix a: <urn:writfold:assertion:build:> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .

e:example-package b:implements e:identity-contract .

a:package-implements-contract a rdf:Statement ;
    rdf:subject e:example-package ;
    rdf:predicate b:implements ;
    rdf:object e:identity-contract .
~~~

The assertion gets its own stable ID. RDF reification does not assert its
triple by itself, so the direct triple is also explicit in this example.
This is an authored assertion with no evidence attached yet. It may conform
structurally while remaining ineligible as a plan premise.

#256 owns how that assertion ID binds to its exact record revision, evidence,
scope and disposition; this example does not invent a second claim lifecycle.
A useful domain assertion is promoted into that claim contract when a plan or
lesson relies on it. Qualifying an assertion is different from merely writing
a triple.

## 3. Declare what well-formed data requires

Proposed shapes.ttl:

~~~turtle
@prefix b: <urn:writfold:build:> .
@prefix s: <urn:writfold:shape:build:> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .

s:Package a sh:NodeShape ;
    sh:targetClass b:Package ;
    sh:property s:PackageVersion .

s:PackageVersion a sh:PropertyShape ;
    sh:path b:version ;
    sh:minCount 1 ;
    sh:maxCount 1 ;
    sh:datatype xsd:string .

s:Implements a sh:NodeShape ;
    sh:targetSubjectsOf b:implements ;
    sh:class b:Package ;
    sh:property s:ImplementsTarget .

s:ImplementsTarget a sh:PropertyShape ;
    sh:path b:implements ;
    sh:nodeKind sh:IRI ;
    sh:class b:Contract .
~~~

These shapes check a package's version and both endpoint types of implements.
They do not require every package to implement a contract, nor prove that an
implementation meets the contract. Those would be separately declared
requirements and evidence.

| Edit to this fixture | Structural result |
|---|---|
| The records above | Conforms |
| Delete the package version | Violates a required-property constraint |
| Point implements back at the package | Violates the Contract endpoint constraint |
| Remove the contract's type from a completely read graph | Violates the explicit endpoint-type requirement |
| Fail to read the contract file | Writfold reports Unknown input coverage before claiming conformance |
| Supply no targeted data although the task requires this package | Writfold reports missing coverage; an empty SHACL report cannot meet the task |

The last two rows are Writfold's adapter/admission contract, not promises that
SHACL can discover files omitted from its input.

### Example validation on 30 November 2026

The five Turtle blocks above were parsed with RDFLib 7.6.0 and validated using
pySHACL 0.40.2, with inference disabled and meta-SHACL enabled. The valid graph
conformed. Removing version failed MinCountConstraintComponent; changing the
relationship endpoint to the package and removing the contract's type each
failed ClassConstraintComponent.

Only the standard-language example was exercised. Writfold's proposed input
coverage, result adapter, identity mapping and transition laws are not
implemented or validated by that check. The separate PROV-O and ODRL examples
were parsed as Turtle only, not evaluated as provenance/policy contracts.

## 4. Check, review and use

An explicitly requested ontology check snapshots the declared source files,
validates the supported profile, runs the pinned checker, and maps findings
back to their record IDs, paths and shape definitions. The proposed
knowledge.shacl check is discussed in [semantic tools](semantic-tools.md);
the final Writfold command is not specified here.

Review the Git diff before adopting a schema or record change. The configured
gate can then require a usable conformance result. A plan premise additionally
requires #256/#257's evidence, applicability and revision checks. A helper
must explain these separate results instead of displaying one green "true".

## Existing records and catalogs

Existing assets, relationships, gates, skills and run records keep their
canonical identities. The implementation must register the new Turtle roots
with lint, indexing, citation/source coverage and snapshot inventory; today's
Markdown/JSON readers do not already implement this proposal.

For an existing entity, use an explicit mapping from its Writfold record ID to
an RDF URI. A JSON/Markdown-to-RDF projector can expose existing records without
requiring users to rewrite them. It must preserve types, literal datatypes,
assertion IDs, origins and scope; unsupported or ambiguous mappings are errors.

Choose one editable authority per record: authored RDF, or the existing record
plus its deterministic projection. Do not maintain editable JSON and Turtle
copies of the same fact. Different scoped assertions can coexist and must not
be collapsed into one current value. A triple's reverse map may name several
assertions; that is not independent corroboration.

The existing catalog remains a source-mapping/import workflow. Generalizing
it to relationships or RDF outputs requires an explicit reviewed extension
under #140/#255, with the same ownership and no-partial-patch rules. Ordinary
KB use without semantic files remains available.

## Authoring decisions for grooming

- Confirm standard Turtle as the first semantic format; a simpler front-end
  may compile to it later, but must not become an independently interpreted DSL.
- Fix URI namespaces, prefix resolution, the record-ID mapping and the exact
  supported language/profile versions.
- Fix one authoritative input inventory, including how already-authored assets
  and relationships enter the graph.
- Build useful diagnostics and starter files before a graphical ontology editor.
- Use the [flow contract](flow-contract.md) to decide where a result is required.

## Writfold's own vocabulary

For tools, skills, gates, profiles, steps and run evidence, see the separate
[worked notions](worked-notions.md). Those examples project canonical operational
records; they do not ask users to maintain duplicate TOML and Turtle policies.
The [Rust stack](rust-stack.md) and [proof plan](proof-plan.md) explain the proposed
implementation and verification responsibilities.
