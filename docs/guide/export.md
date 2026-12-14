# Exporting the vocabulary as RDFS and SHACL

> **Status:** built in v0.6.0-dev.54 ([#330](https://github.com/writfold-dev/writfold/issues/330); design in the [standards profile RFC](../rfcs/2026-12-02-vocabulary-standards-profile.md#the-projection-330-v060-dev54), decision in the [standards decision RFC](../rfcs/2026-12-02-ontology-standards-decision.md)). Import, JSON Schema, LinkML and JSON-LD are not built ([#337](https://github.com/writfold-dev/writfold/issues/337)); PROV export is [#273](https://github.com/writfold-dev/writfold/issues/273).

`writfold kb export` writes the structural part of a [vocabulary](vocabulary.md) and the asset and relationship records in standard terms, so a team can run its own SHACL validator or SPARQL tooling on its estate. The TOML under `.writfold/vocabulary/` stays the only source: the export is derived, nothing reads it back, and a KB does not "become" SHACL. What the export does not carry is listed, never dropped.

```text
writfold kb export --shapes   [--base IRI]   the kinds as RDFS classes and SHACL Core node shapes
writfold kb export --graph    [--base IRI]   the asset and relationship records as a data graph
writfold kb export --manifest [--base IRI]   what was carried, what the profile sets out, what is left over (JSON)
```

The two graphs are N-Triples, one triple per line, sorted, each line once, with blank nodes labelled by a digest of what they hold, so two runs on one snapshot print the same bytes and a diff between two snapshots is a diff of facts. The last line is the usual trailer as a `#` comment, with `export=whole|partial carried=N set_out=N left=N identity=…`; a thing left over is also a `# note: left over: …` line above it. Both are legal N-Triples comments. The exit is 0 when the export is whole and 2 when it is partial, or when the KB's coverage is partial as on every verb. Each of the three parts accounts for the same universe (the vocabulary and the records together), so the three trailers agree.

Names are minted under `urn:writfold:` by default: nothing is minted under a web domain unless you pass `--base`, which takes any absolute IRI prefix (`--base https://example.org/estate#`).

## What is carried

| Native | Exported as |
|---|---|
| a kind | `kind:<name>` is an `rdfs:Class` and a `sh:NodeShape` (an implicit class target, which takes the instances of a subclass) |
| `description` | `rdfs:comment` |
| `is_a` | `rdfs:subClassOf`; a subkind is held to its ancestors' shapes through its class |
| `required` | a property shape on `field:<key>` with `sh:minCount 1` and `sh:minLength 1` |
| `[field.<key>]` | a property shape with `sh:maxCount 1` and `sh:datatype` `xsd:string`, `xsd:integer` or `xsd:boolean`; an integer also `sh:minInclusive` and `sh:maxInclusive`, its bounds or the signed 64-bit limits; `enum` is `sh:in` for a string or an integer |
| a kind's lifecycle | its states as `sh:in` on `field:lifecycle`, on the kind that names it |
| a relation | `relation:<name>` is an `rdf:Property` (the direct edge); `relationship:<name>` is the class of its records |
| `from`, `to` | `sh:class` on the record's `record:from` and `record:to` (`sh:or` of several kinds), never `rdfs:domain` or `rdfs:range`, which infer a type and check none |
| a relation's lifecycle | its states as `sh:in` on `record:status`; its final states, `closed` and `retired` are not live |
| `each_from` | `sh:minCount` and `sh:maxCount` on the direct edge, put on each `from` kind (every root kind when `from` is any kind) |
| an asset | `asset:<id>`, typed by its kind; each key a value on `field:<key>` |
| a relationship record | `rel:<stem>`, typed by its relation's record class, with `record:type`, `record:from`, `record:to`, `record:status` (as the index reads it, `explicit` when absent) and each `record:evidence` |
| a counted relation's ends | one direct edge `asset:<from> relation:<name> asset:<to>` per **distinct live** target, as the count reader of `kb vocab check` computes them; each edge is an `rdf:Statement` that every record behind it names with `record:edge` |

A value is written as what it is: a string as a string, a signed 64-bit integer as `xsd:integer`, a boolean as `xsd:boolean`. Anything else (a `null`, a list, an object, a number outside 64 bits) is its JSON text typed `rdf:JSON`, which no `sh:datatype` takes, so a value Writfold calls a misfit is never turned into an absence. A `required` key that no field types is written only when Writfold finds it present (a non-blank string, a number or a non-empty list of strings).

Validate with the shapes graph given as the ontology graph too (pySHACL's `ont_graph`, or the two files merged), so class targets and `sh:class` see `rdfs:subClassOf`; no inference is needed.

## What is set out, and what is left over

The manifest (`--manifest`, schema `writfold-export/1`, profile `writfold-shacl-core/1`) names the vocabulary's identity and lists every construct it met, in three lists:

- **carried**: each kind, field, required key, relation, end, count, lifecycle's states, asset and relationship record, with the file and line it came from;
- **set out**, by a named rule: a lifecycle's changes (`edges`, `past`, `final`: `lifecycle-changes`), its `[needs]` (`gated-edges`), its `[invariants]` (`invariants`), `kind=vocab` citations and `def` digests (`citations`) and `find --where` (`query-surface`). A SHACL graph is one state, with no before and after; none of these is structure;
- **left over**: a declaration or record file that did not read; an `is_a` chain that does not read to a root; a lifecycle, end kind or record kind that does not resolve; an end that is not an asset; a count that cannot be told; a value the profile cannot carry exactly (a blank string for a required typed key, a state word that is not one untrimmed string); a subkind that names a lifecycle over its parent's (SHACL conjoins a parent's shapes); and any construct the profile does not name.

`export=whole` only when nothing is left over. That word is law U's proved `account::whole` over these lists ([assurance](assurance.md)); the classing and the rendering are tested, not proved. A thing left over is never shaped, so a constraint the profile cannot read is not exported as a weaker one, and a partial export claims nothing about what a validator says.

With an unreadable relationship file, from the fixture's case `c04`:

```text
$ writfold kb export --graph
<urn:writfold:asset:api> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <urn:writfold:kind:service> .
<urn:writfold:asset:api> <urn:writfold:field:locator> "https://api.example" .
<urn:writfold:asset:api> <urn:writfold:field:owner> "x" .
<urn:writfold:asset:api> <urn:writfold:relation:owned-by> <urn:writfold:asset:payments> .
…
# note: left over: asset:api asset: its count over owned-by cannot be told: a relationship file did not read or an end does not resolve
# note: left over: file:inventory/relationships/owned-by__api__platform.json relationship: the file did not read
# coverage=partial records=4/5 shown=0 omitted=0 export=partial carried=41 set_out=2 left=2 identity=7d0d109db570 unreadable=1 kb=fc9be104c2f3 index=rebuilt cursor=none q=6d1b8f55e951
```

A validator given that graph conforms: it judges the graph it is given. Writfold says `unknown` of the same KB, and the export says `partial`. The other differences the [standards decision](../rfcs/2026-12-02-ontology-standards-decision.md#the-same-cases-both-ways) measured stay: a KB with no record conforms in SHACL and is `unknown` in Writfold (the export is whole: there is nothing to leave over); an asset of a kind nothing declares conforms in SHACL (the export leaves it over); two records to one team are one owner on both sides now, because the export writes the derived edge.

## Checking it against a validator

The [standards fixture](../../fixtures/vocabulary-interop/README.md) replays its 31 cases with the generated graphs in place of its hand-written ones (`scripts/vocabulary-interop run --writfold BIN --export`), against pySHACL 0.40.2 pinned by hash. It is developer-only: nothing in the binary or `Cargo.lock` reads RDF, and agreement on those cases says nothing about inputs that are not there.

### Does typed entry change the boundary?

No. The [Harbor worksheet](ontology-journey.md#a-worksheet-from-the-declarations) reads the native declarations. `--field pg_version:integer=15` supplies an existing JSON value, not a new constraint. The graph for that value has the same triple whether the record was written by hand or by the asset writer:

```text
<urn:writfold:asset:harbor-ledger> <urn:writfold:field:pg_version> "15"^^<http://www.w3.org/2001/XMLSchema#integer> .
```

The [recorded dev.54 comparison](../../fixtures/vocabulary-interop/results/v0.6.0-dev.54.md) is evidence about **records and graphs**, not a test of the new flag. The [Harbor rehearsal](ontology-journey.md#6d-the-standards-fixtures-cases) runs native cases, not a validator.

| Graphs, 31 cases each | Agree | Diverge | Incomplete export | No validator verdict |
|---|---:|---:|---:|---:|
| Hand-written | 18 | 9 | — | 4 |
| Generated | 20 | 3 | 6 | 2 |

An offline recheck with the dev.76 Linux musl binary (`8015bd415743`) matched all 29 ordinary `kb vocab check` verdicts and diagnostic fragments in `case.toml` (no `vocabulary=` means `unknown`) and all 31 `kb export --manifest` results (25 whole, 6 partial). It ran neither transition script nor external validator. The comparisons below are from the recorded run.

- `c06`–`c08`, `m01`–`m05` and `m09` exercise inheritance, text versus integer, bounds, null, zero and false. `l2` agrees only after projecting distinct live targets rather than counting relationship records.
- `c04` (unread relationship) and `m06` (unread parent) are `unknown` natively, even though a validator conforms on what remains. Their exports and `c09`, `m07`, `m08`, `m11` are **partial**, not waivers. In `c05` the export is whole but empty: SHACL conforms; nothing was judged natively.
- `m15` and `m16` have whole exports and conforming graphs. The manifest sets `[needs]` out as `gated-edges`. A pass for billing cannot retire api, nor can a stale pass. Both changes were refused. `export=whole` accounts for what was supplied, not permission to write or agreement with a validator.

The [decision on typed fields](../rfcs/2026-12-14-typed-asset-fields.md#standards-decision-revisited) keeps native TOML as the only declaration source (option B). JSON-LD could encode a graph, not infer missing evidence. A portable Open Knowledge Format (OKF 0.3) view could serve readers of selected records, not asset entry. Neither is added or imported, and no conformance to either is claimed.
