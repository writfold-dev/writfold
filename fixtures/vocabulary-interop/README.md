# Vocabulary standards fixture

The same vocabulary questions put to a named `writfold` binary and to an independent SHACL validator, case by case, with what each side is expected to say ([#329](https://github.com/writfold-dev/writfold/issues/329); design in the [standards profile RFC](../../docs/rfcs/2026-12-02-vocabulary-standards-profile.md#the-fixture-329-v060-dev53), decision in the [standards decision RFC](../../docs/rfcs/2026-12-02-ontology-standards-decision.md)). Native structural TOML is the only source; the shapes and data graphs here are hand-written test oracles, never a second production schema.

It tests law V's shipped decisions from outside. It proves nothing: the validator is trusted for the result it reports and checked only on these cases, and agreement here says nothing about inputs that are not here. From v0.6.0-dev.54 the binary writes these graphs from a KB (`kb export`, [#330](https://github.com/writfold-dev/writfold/issues/330), [guide](../../docs/guide/export.md)); `run --export` validates those in place of the hand-written ones, which stay the oracle.

**Developer-only.** The validator is not part of the product build, the unit gate or the quality gate. Nothing here enters `Cargo.lock` or the release image, and the replay is never run by `cargo test`.

## Replay

```sh
scripts/vocabulary-interop setup                       # once; the only step that uses the network
scripts/vocabulary-interop run --writfold PATH/TO/writfold [--export] [--out DIR] [CASE ...]
scripts/vocabulary-interop --self-test                 # the result classifier and every case.toml
```

`setup` makes a virtual environment under `$XDG_CACHE_HOME/writfold/vocabulary-interop/` (else `~/.cache/…`; `--cache DIR` to choose) and installs [`lock.txt`](lock.txt) into it with `pip --require-hashes --no-deps --only-binary :all:`. Nothing is installed system-wide. `run` builds each case's KB in a temporary Git repository, runs the binary and the validator, and writes one directory per case under `--out` (a temporary directory if omitted):

| File | What it holds |
|---|---|
| `native.txt` | the exit code and output of `writfold kb vocab check`, or of the case's `native.sh` |
| `validator.txt` | the validator's JSON summary and its standard error |
| `report.ttl` | the raw SHACL validation report, as Turtle |
| `result.json` | expected and actual outcome of each side, the pair, and each unmet expectation |

With `--export` each case directory also holds `shapes.nt`, `data.nt` and `manifest.json`, the output of `writfold kb export --shapes`, `--graph` and `--manifest` on the case's KB, and the validator reads those two graphs instead of `shapes.ttl` and `data.ttl`.

and `summary.md` over all cases: the binary's version and SHA-256, the validator's versions, the SHA-256 of `lock.txt`, and one row per case. `run` exits 0 only when every case met its expectation. Recorded runs are in [`results/`](results/).

## Layout

```text
fixtures/vocabulary-interop/
  lock.txt                 pySHACL 0.40.2, rdflib 7.6.0 and their dependencies, by version and sha256
  profile.txt              the SHACL Core terms the profile names; any other is "unsupported"
  validate.py              runs inside the virtual environment: one shapes graph, one data graph
  base/vocabulary/         the shared native vocabulary (the harbor estate of the journey)
  base/shapes.ttl          its hand-written RDFS and SHACL Core reading
  cases/<case>/case.toml   what each side is expected to say, and why when they differ
               kb/         files laid over the base KB: records, and declarations a case adds or replaces
               data.ttl    the hand-written data graph of those records
               shapes.ttl  optional: replaces base/shapes.ttl for this case
               native.sh   optional: run in the KB in place of `writfold kb vocab check`
  results/                 recorded replays
```

`case.toml` keys: `title`; `matrix` (the row of the profile RFC's matrix it covers); `seed` (the decision RFC's case it reproduces, if any); `native` (`conforms`, `misfit` or `unknown` from the trailer's `vocabulary=`; `refused` or `admitted` from a `native.sh`'s exit 3 or 0); `native_says` (text the native output must hold: a diagnostic, its declaring `file:line`); `shacl` (`conforms`, `violates`, `unsupported`, `engine-error`, `malformed-report`); `components` (the exact set of constraint components reported); `pair`; `why` (required unless the pair is `agree`); `vocabulary = "none"` to start with no vocabulary; `engine` (`missing` or `malformed`, to put a broken validator in place of the real one); `[export]`, a table of what differs under `run --export`: `export` (`whole`, the default, or `partial`, from the manifest), and `shacl`, `components`, `pair` and `why` over the keys above.

## Outcomes

The pair is computed, never declared: `agree` when Writfold says `conforms` and the validator conforms, or Writfold says `misfit` and the validator reports a violation. Any other pair of verdicts is `diverge`. When the validator gives no verdict the pair is the validator's result:

- **`unsupported`**: the shapes graph uses a SHACL term outside [`profile.txt`](profile.txt). The validator is not run on it.
- **`engine-error`**: the validator did not start, or exited non-zero.
- **`malformed-report`**: its output is not the expected document, or `conforms` disagrees with the number of results.

None of the three is ever read as conforming; `--self-test` checks the classifier on each.

Under `run --export` two more: **`incomplete`** when the manifest says the export is `partial` (something was left over, so no equivalence is claimed whatever the validator says), and **`export-error`** when `kb export` did not exit 0 or 2 or its manifest is not the expected document.

## Cases

The first thirteen are the cases the standards decision RFC ran on 2 December 2026 (`c01` to `c11`, `l1`, `l2`; `c05t` is the variant that RFC states in its `c05` row). The rest complete the profile RFC's matrix.

| Case | Matrix row | Expected |
|---|---|---|
| `c01` one owner, `c02` none, `c03` two | zero, one, two distinct owning teams | agree |
| `c04` two owners, one relationship file unreadable | one relationship file unread | **diverge 1/4**: `unknown` against conforms |
| `c05` no record at all | empty target set | **diverge 2/4**: `unknown` against conforms |
| `c05t` one team, no workload | empty target set | agree |
| `c06` a subkind inherits `required` from two levels up | child inherits a required field | agree |
| `c07` `"14"` for an integer, `c08` out of range, `c11` bad enum | text instead of integer; bad enum | agree |
| `c09` a kind nothing declares | (decision RFC) | **diverge 3/4**: `misfit` against conforms |
| `c10` the owner is not a team | relation ends | agree |
| `l1` one live and one closed record | closed link mixed with live links | agree |
| `l2` two relationship records to one team | two links to the same resolved team | **diverge 4/4**: one distinct owner against two records |
| `l2d` the same, with the derived direct edge | two links to the same resolved team | agree: the edge #330 adds closes divergence 4 |
| `m01` a Postgres database where a database is expected | subtype where the supertype is expected | agree |
| `m02` a subkind narrows a bound; `m09` narrows it past the parent's | inherited stronger bound; conflicting inherited constraints | agree; `m09` keeps Writfold's warning `value.unmeetable` |
| `m03` null for a required string; `m04` zero and false; `m05` a negative budget | null, zero, false; negative budget | agree |
| `m06` the parent kind's file does not read | unread parent | diverge: `unknown` against conforms on what did read |
| `m07` an owner that is not an asset | unresolved endpoint | diverge: `unknown` against a `Class` violation |
| `m08` records and no vocabulary | no vocabulary | diverge: `unknown` against conforms |
| `m10` `team` in two namespaces | same short name in two namespaces | agree |
| `m11` a `pattern` constraint | unsupported shape or native key | unsupported: Writfold refuses the key, the profile does not name `sh:pattern` |
| `m12` validator missing, `m13` crashing, `m14` a malformed report | checker missing, crashes or malformed output | engine-error, engine-error, malformed-report |
| `m15` the only pass is about another record; `m16` the pass went stale | stale receipt or a receipt for another service | diverge: `refused` though the estate conforms; structure is not admission |

Under `run --export` (recorded in [`results/kb-export-330.md`](results/kb-export-330.md), a debug build of the branch that added it) the four divergences read: `c04` and `c09` **incomplete** (the manifest leaves the unread file and the undeclared kind over, so the export is partial), `c05` still **diverge** (nothing is left over in an empty KB, and SHACL conforms on it), and `l2` **agree** (the export writes the derived edge). `m06`, `m07`, `m08` and `m11` are incomplete for the same reason; `m03` reports `Datatype` (a `null` is written as `rdf:JSON`); `m13`'s crash comes from its hand-written data, so the generated graph conforms.

Each `why` in `case.toml` says what the difference is. The four expected divergences of the issue are the bold rows; the others are differences of scope (`m06`, `m07`, `m08`) or of admission (`m15`, `m16`), outside the structural profile.

## The translation

The data graph is written from the records as a projection would write them: an asset is a node `urn:writfold:asset:<id>` typed by `urn:writfold:kind:<qualified kind>`, each key a literal on `urn:writfold:field:<key>` (strings `xsd:string`, integers `xsd:integer`, booleans `xsd:boolean`; `null` writes nothing), and a relationship a direct edge `urn:writfold:relation:<type>`, or, in `l1` and `l2`, a node of its own with type, ends and status. Names are minted under `urn:writfold:`, nothing under a web domain (owner question 2 of the decision RFC). The validator gets the shapes graph as its ontology graph too, so `rdfs:subClassOf` is seen by class targets and `sh:class`, with no inference.

## Adding a case

Add a directory under `cases/` with `case.toml`, `data.ttl` and the `kb/` files, run `scripts/vocabulary-interop --self-test`, then `run` on a named binary, and keep the summary in `results/` when it is the record of a release. A case whose expectation fails is a finding to report, not an expectation to edit.
