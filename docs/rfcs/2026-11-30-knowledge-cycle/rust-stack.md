# Rust libraries and semantic integration

Draft companion to #255/#257/#258, reviewed on 30 November 2026. This is a
dependency shortlist and qualification plan, not an installed or compiled stack.
The product snapshot is df4a4629dbf5cedb1092079b4e2898054cc266e6.

## Proof boundary first

Every Writfold-owned decision introduced by an adapter or projection must have
a Calculus law and a Lean link to the actual Rust kernel before wiring. See the
[proof plan](proof-plan.md). Using a Rust crate does not prove its parser,
validator or database implementation in Lean. Keep third-party algorithms and
the source-to-fact boundary in the assurance ledger.

## Recommended components

| Component | Role | Proposed decision |
|---|---|---|
| [oxrdf](https://docs.rs/oxrdf/0.3.5/oxrdf/) | RDF terms, typed literals, triples/quads and in-memory graphs/datasets | First candidate for the external RDF representation; lower to small Writfold-owned facts at the proof boundary |
| [oxttl](https://docs.rs/oxttl/0.2.5/oxttl/) | Turtle-family parsers and serializers | Prefer the narrow Turtle/N-Triples surface initially |
| [oxrdfio](https://docs.rs/oxrdfio/0.2.7/oxrdfio/) | A common API for several RDF formats | Alternative entry point if multiple formats are actually needed; no remote context loading in the first profile |
| [rusqlite](https://github.com/rusqlite/rusqlite) | SQLite access | Already pinned at 0.37.0 with bundled SQLite in Writfold; extend the existing disposable index |
| [shacl](https://docs.rs/shacl/0.3.42/shacl/) from Rudof | Native SHACL validation, AST and RDF mappings | Qualify this focused crate for the declared Core profile; compare its results with the existing pySHACL fixture |
| [spargebra](https://docs.rs/spargebra/0.4.8/spargebra/) + [spareval](https://docs.rs/spareval/0.2.9/spareval/) | SPARQL parsing/algebra and evaluation | Optional later query integration; no new SPARQL interpreter proposed |
| [cedar-policy](https://docs.rs/cedar-policy/4.15.0/cedar_policy/) | Executable authorization policies, with a separate Lean formalization | Evaluate under #257 before choosing a policy runtime; preserve Writfold's evidence/admission boundary |
| [regorus](https://docs.rs/regorus/0.15.0/regorus/) | Embedded Rego interpreter | Alternative if Rego is selected; qualify the supported built-ins and undefined/error behaviour |
| [jsonschema](https://docs.rs/jsonschema/0.63.2/jsonschema/) | JSON Schema validation of structured tool inputs/results | Optional #146 integration when tool contracts are selected; independent of RDF graph shapes |
| [Sophia](https://docs.rs/sophia/0.10.0/sophia/) | Alternative RDF traits, parsing, datasets and optional reasoning | Compare as an alternative RDF foundation; do not install two competing foundations by default |
| [oxigraph](https://docs.rs/oxigraph/0.5.13/oxigraph/) | Integrated graph store and SPARQL engine | Optional disposable query engine if needed; its component crates do not require adoption of its persistent store |

The versioned documentation above records the review targets, not a compatible
Cargo.lock. Resolve and test a single exact dependency closure before selecting
pins. Writfold already targets Rust 1.98, static musl and rustls-only dependencies.

Oxigraph's default persistent store uses RocksDB. Its documented no-default-
features configuration uses an in-memory fallback. Neither arrangement is a
SQLite backend; keeping SQLite authoritative for the derived index and adding
another query projection requires an explicit synchronization contract.

Rudof's current workspace combines SHACL into the shacl crate. Older pages
refer to shacl_validation and related subcrates; do not copy those old package
names into a new lockfile without checking the selected release. The broad
rudof_lib facade enables several subsystems by default, including an optional
native property-graph database. Start with the focused shacl crate or a pinned
one-shot checker and inspect the complete feature graph. Do not infer a small,
static, offline dependency closure from the library's language alone.

Sources: [Rudof workspace](https://github.com/rudof-project/rudof/blob/master/Cargo.toml),
[SHACL manifest](https://github.com/rudof-project/rudof/blob/master/shacl/Cargo.toml),
[facade manifest](https://github.com/rudof-project/rudof/blob/master/rudof_lib/Cargo.toml),
[canonical Sophia repository](https://github.com/pchampin/sophia_rs).
These moving source links were inspected on the review date.

## A graph index with provenance

Keep these concerns distinct in the logical projection; exact SQL schemas are
an implementation decision:

- An RDF term dictionary preserves IRIs, document-scoped blank nodes, literal
  lexical forms, datatypes and language tags. RDF term equality must not be
  replaced by equality of display labels or SQLite's implicit coercions.
- Statement/quads indexes answer subject, predicate, object and graph patterns.
- Assertion/source tables preserve every source record, exact revision, scope,
  disposition and evidence class. The same triple can have several origins;
  graph set semantics must not erase them or count copies as corroboration.
- Operational views expose the existing canonical tools, skills, gates, runs,
  invocations and receipts. They do not create independently editable RDF
  copies of those records.
- Optional inferred statements retain the rule/profile and all premise revisions.
  A rebuild cannot convert inference or an assertion into accepted evidence.

Use explicit stable record-to-IRI mappings. A blank node's label is local to its
input document, not a project-wide entity ID. Source attribution at record/file
granularity is required; exact line attribution needs a parser/source-map
capability check and must not be promised merely because syntax errors have
positions.

Projection equality means equal semantic rows, source links and judgments for
equal retained inputs. SQLite file bytes, insertion order and generated blank
node labels are not the comparison. Incremental refresh must agree with a full
rebuild; publication still follows the existing snapshot/recheck protocol.

## Queries without a second authority

Initially implement the specific indexed reads Writfold needs. Keep bounded
traversal and result coverage explicit. Later, spareval's
[QueryableDataset](https://docs.rs/spareval/0.2.9/spareval/trait.QueryableDataset.html)
is an extension point for a SQLite-backed dataset: term conversion and pattern
iteration are supplied by the adapter. This is a plausible integration, not a
ready-made SQLite adapter or a verified SQL-to-SPARQL compiler.

For a first SPARQL experiment, compare a complete in-memory snapshot against a
SQLite adapter. Preserve default versus named graphs, duplicates in query
solutions, unbound variables, typed terms, errors and graph scope. Collecting a
prefix of a lazy result iterator is not successful completion. Disable remote
SERVICE, update/LOAD paths and unpinned external functions in the initial
read-only profile. Time, random and generated identifiers need explicit treatment
before a query is used as deterministic evidence.

A found row can carry a supporting witness. A claim that no row exists, every
row satisfies a condition, or a result is complete needs the entire declared
universe and no omitted work. Neither SQL nor SPARQL results alone establish a
claim's eligibility for a plan; that is a separate Writfold judgment.

## Executable policies and structured tool contracts

Cedar merits evaluation for this project's formal-methods goal. The
[cedar-spec repository](https://github.com/cedar-policy/cedar-spec) contains a
Lean specification and proofs, plus differential randomized testing against
the Rust production engine. Its [proof inventory](https://github.com/cedar-policy/cedar-spec/blob/main/cedar-lean/README.md)
includes authorization, type checking and policy/entity slicing properties.
This is a proof of the Lean model with a tested correspondence to Rust, not
an Aeneas proof of the Rust engine.

Compare three scoped choices under #257: the narrow ODRL profile lowered to
existing Writfold requirements, native Cedar policies, or native Rego evaluated
by regorus. Cedar and Rego do not directly interpret ODRL. A translation would
need its own semantics-preservation proof, especially for duties, defaults,
conflicts and unknown evidence. Do not ship three policy engines.

Cedar answers an authorization request; it does not run a duty, refresh a gate
or authenticate a fact supplied by Writfold. Its request context must come from
the exact bound Writfold judgments. Pin the policy/schema/runtime and define
how evaluator diagnostics affect admission; an error in one evaluated policy
must not be silently ignored by Writfold's requirement boundary. Inspect
regorus's undefined/error and supported built-in behaviour similarly.

For a future structured tool argument/result contract, JSON Schema is a more
direct fit than translating JSON values into a graph solely to validate them.
Select a draft and keyword/format semantics, resolve references from retained
local inputs, and bind the schema and payload revisions. A schema-valid command
still has no proved postcondition about its filesystem or network effects.
This work remains with the existing tool-contract owner #146.

## Qualification before adoption

#255 owns parser, profile, projection and validator qualification; #257 owns
policy evaluation and its lowering; #258 exercises their composition.

1. Pin versions, features and supported language fragments together. Check the
   actual musl build, native dependencies, network paths and binary size.
2. Exercise W3C/parser conformance cases for the selected syntax and SHACL
   constraints, plus the [worked notions](worked-notions.md). Cross-engine
   comparison is useful evidence, not a proof that either engine is correct.
3. Exercise blank-node scope, typed/language literals, conflicting identities,
   duplicate origins, unsupported constructs and source-map preservation.
4. Exercise rebuild versus incremental refresh and coherent snapshot publication.
5. Prove the Writfold decisions and their links, then integrate one engine.
   Tests and examples must not be relabelled as Lean proofs.

No Rust build was run for this shortlist: this task's environment has no cargo.
The earlier pySHACL example establishes only the selected example's validation
outcomes. Generic SWRL, a general ODRL runtime, persistent Oxigraph and Sophia
reasoning are not dependencies committed by this proposal.
