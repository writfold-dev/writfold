---
rfc: "2026-12-22-vocabulary-from-adoption"
title: "Vocabulary from adoption: a value that may be null, text of a known form, lists, a field that names an asset, and end pairs"
status: accepted
implementation: not-started
authors:
  - tknawara
created: 2026-12-22
updated: 2026-12-23
issue: "https://github.com/writfold-dev/writfold/issues/934"
milestone: "v0.6.0-dev.100"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Vocabulary from adoption

## Summary

A kind's `[field.<key>]` table gains four things: `nullable = true`, a
`format` for text (`date`, `datetime` or `duration`), `type = "list"` with
`items`, and `type = "ref"` with `to`, a field that names another asset and
is judged as a relationship's end is. A relation file gains `pairs`, the
pairs of end kinds it joins, written instead of `from` and `to`.

Three things that were asked for are not taken: a `deprecated` key with a
verdict of its own, a freshness window and validators in the asset kind
file, and a second name for a relation read from its other end. Each is
already expressible, and this RFC says how. A regular expression on a
string is declined.

Law V keeps its four answers. Three small kernels are added (`valued`,
`each`, `paired`); the rest reuses `typed`, `is_a`, `link_end` and `placed`
as they are. A vocabulary that uses none of the new keys reads exactly as
it does today, with the same `identity=`.

## Motivation

Field experience adopting the vocabulary on an existing KB: a taxonomy of
kinds with an `is_a` tree, relations and lifecycles was declared over
records an earlier tool had written. It lints clean. What it could not say
was reproduced on `main` with a synthetic KB (the vocabulary code is that
of v0.6.0-dev.86):

```text
$ writfold kb vocab check          # [field.expires] type = "string"; the record has "expires": null,
                                   # "checked_on": "2026-13-45", "window": "ninety days", "tags": ["a","b"]
asset repo-a [active] Repo A @inventory/assets/repo-a.json:5 !vocab=misfit
  vocab: field "expires" of kind repo takes a string, and this asset has null @.writfold/vocabulary/kinds/repo.toml:5
  vocab: field "tags" of kind repo takes a string, and this asset has ["a","b"] @.writfold/vocabulary/kinds/repo.toml:14
```

- **Null.** A record that says "none, by choice" with `null` misfits any
  declared field. The only way to fit is to delete the key, which loses the
  difference between "none" and "never filled in".
- **Form.** `"2026-13-45"` and `"ninety days"` fit, because a string is a
  string. A date that is not a date passes.
- **Lists.** A team's own list field has no type: every list misfits every
  declared field.
- **A name of another asset.** `owner = "team-nope"` fits a string field
  whether or not such a team exists. The existing way to check it is a
  relation with `each_from`, which means one more record per asset.
- **Pairs.** `from = ["repo", "service"]` and `to = ["repo", "service"]`
  admit four pairs. A `depends-on` link from a service to a repository
  `fits` when the team means only repository to repository and service to
  service:

```text
$ writfold kb record link depends-on svc-a repo-a
relationship rel:depends-on__svc-a__repo-a [explicit] svc-a depends-on repo-a ...
$ writfold kb vocab check
# ... vocabulary=conforms judged=3 fits=3 misfit=0 ...
```

Writing any of the requested keys today is refused by `kb lint`
(`key.unknown`, `value.unknown`), and a nested array is outside the TOML
subset the definition files use (`syntax.subset`).

## Behaviour

### A value that may be null

```toml
# .writfold/vocabulary/kinds/repo.toml
[field.expires]
type = "string"
format = "date"
nullable = true
```

A record whose `expires` is `null` fits that place. Everything else about
the field is unchanged: a value that is not `null` is judged as before.
`nullable = false` is the default and may be written.

Presence is not changed. `null` is still not a value, so a key that is both
in `required` and `nullable` misfits at `required` when the record has
`null`; `kb lint` warns about the combination (`value.conflict`: "`required`
names a nullable field; `null` never meets `required`"). `has:K` in
`find --where` keeps its reading too.

### Text of a known form

`format` goes with `type = "string"` (and with string items of a list):

| `format` | The text must be | Read by |
|---|---|---|
| `date` | `YYYY-MM-DD`, a month 1 to 12 and a day 1 to 31 | `writfold_sources::instant::parse`, with exactly ten bytes |
| `datetime` | `YYYY-MM-DDTHH:MM:SSZ`, UTC | the same parser, with exactly twenty bytes |
| `duration` | `<N>d` or `<N>h` | `instant::ttl` giving `Seconds`; `none` is not a duration |

These are the forms Writfold itself writes and reads for `seen=`,
`verified_at`, `default_ttl` and `max_age`, so no second grammar is added.
Nothing is converted and no clock is read: the place says whether the text
is well formed, not whether the date has passed.

```text
  vocab: field "checked_on" of kind repo takes a date (YYYY-MM-DD), and this asset has "2026-13-45" @.writfold/vocabulary/kinds/repo.toml:8
  vocab: field "window" of kind repo takes a duration (<N>d or <N>h), and this asset has "ninety days" @.writfold/vocabulary/kinds/repo.toml:11
```

`enum` and `format` may both be given; the text must meet both, and an
`enum` value that is not of the format is a `value.conflict` error at that
value. `format` on a field that is not a string is `value.conflict`; an
unknown format is `value.unknown` with the closest word offered.

### A list

```toml
[field.tags]
type = "list"
items = "string"
enum = ["frontend", "backend", "data"]
```

The value must be a JSON array, and every item must be of `items`
(`string`, `integer`, `boolean` or `ref`). `enum`, `format`, `minimum`,
`maximum` and `to` then speak of each item, with the rules they have on a
scalar field. An empty array fits (whether it is enough is `required`'s
question, and `required` already reads an empty array as absent). A list
inside a list is not a type. One item that does not fit is a misfit, and
the line names the first:

```text
  vocab: field "tags" of kind repo takes a list of strings among "frontend", "backend", "data", and item 2 is "infra" @.writfold/vocabulary/kinds/repo.toml:14
```

`nullable` is about the field, not its items: `[null]` is a misfit.

### A field that names an asset

```toml
[field.owner]
type = "ref"
to = ["team"]
```

The value is text that names an asset, resolved exactly as a relationship's
`from` and `to` are (law R, `vocab::link_end`): an ID first, then another
name of exactly one asset. The place is then judged as an end is:

| The value | Fit |
|---|---|
| names an asset whose kind is `team` or below it (`is_a`) | fits |
| names an asset of another kind | misfit |
| names no asset in this KB, or is another name of two | untyped: its kind cannot be told |
| names an asset whose kind did not read to a root | untyped |
| is not text | misfit, as for a string |

`to` takes kind names as a relation's `to` does (short or qualified,
resolved in the file's namespace then the root). With no `to` any asset is
taken; an empty list is a fault. A `to` kind nothing declares is
`ref.undefined`.

```text
  vocab: field "owner" of kind repo names a team, and platform-api is a service @.writfold/vocabulary/kinds/repo.toml:17
  vocab: field "owner" of kind repo names a team, and team-nope is not an asset in this KB, so its kind cannot be told @.writfold/vocabulary/kinds/repo.toml:17
```

A ref is **checked, not walked**. `context`, `impact`, `path`, `out:` and
`in:` read relationship records only, and a ref field makes no edge. A team
that wants to walk ownership keeps the `owned-by` relation. As with a link's
end, an `untyped` record makes `vocabulary=unknown` (exit 2) until the asset
is recorded: not being able to tell is not a pass.

### Pairs of end kinds

```toml
# .writfold/vocabulary/relations/depends-on.toml
schema = "writfold-relation/1"
relation = "depends-on"
description = "What a repository or a service needs to work"
pairs = ["repo -> repo", "service -> service"]
```

`pairs` is an array of strings in the form a lifecycle's `edges` already
use, `"<kind> -> <kind>"`. A link fits when some pair takes both ends: the
`from` asset's kind is the left kind or below it, and the `to` asset's kind
is the right kind or below it.

- `pairs` is written **instead of** `from` and `to`. A file with `pairs`
  and either of them is refused (`key.not-here`); one way to say it.
- A relationship of such a relation has one place for its ends, `ends`, in
  place of `from` and `to`:

```text
relationship rel:depends-on__svc-a__repo-a [explicit] svc-a depends-on repo-a @inventory/relationships/depends-on__svc-a__repo-a.json:4 !vocab=misfit
  vocab: depends-on takes repo -> repo or service -> service, and svc-a -> repo-a is service -> repo @.writfold/vocabulary/relations/depends-on.toml:5
```

- An end that is not an asset in this KB leaves the place `untyped`, unless
  the other end already fits no pair, which is a witness and a misfit.
- `record link` refuses a link no pair takes, and one whose pair cannot be
  told, with the same words.
- `each_from` asks every asset whose kind is the left kind of a pair, or
  below one.
- An empty `pairs`, a pair twice (`value.twice`), a pair that is not two
  kind names (`value.form`) and a kind nothing declares (`ref.undefined`)
  are faults at their position.

### What every reader sees

- `kb vocab` prints a field as `key:type`, with `?` for nullable, the format
  or item type in brackets and a ref's kinds after `->`:
  `fields=expires:string(date)?,tags:list(string),owner:ref->team`. A
  relation with pairs prints them where `from -> to` is printed today.
- `--json`: a place that does not fit keeps `{"fit", "place", "word",
  "path", "line"}`. `place` gains the value `ends`; a list item, a format
  and a ref are all place `field`. The normal form (`kb vocab --json`)
  gains `nullable`, `format`, `items` and `to` on a field entry and `pairs`
  on a relation; a key is absent when the file did not write it.
- Exit codes do not change.
- `record asset --field KEY:TYPE=VALUE` is unchanged: its tags stay
  `string`, `integer` and `boolean`. A ref or a formatted string is given
  as `KEY:string=VALUE` and judged by the declaration before the write.
  There is still no null or list input.

What an existing setup can notice: nothing, until it writes one of the new
keys. An older binary refuses a file that uses them, so that file is unread
and its places are `untyped`; roll the binary out first.

### Not taken

**A `deprecated` kind with its own verdict.** The need is a migration: some
records carry a catch-all kind that is being phased out; declaring it hides
them, and leaving it undeclared turns `vocab check` red until the last one
is moved. A fifth answer of law V would touch `Fit`, `all`, `admits`,
`conforms` and every reader of a fit, for something two existing pieces
already say. Declare the kind, so the vocabulary gate stays about what is
wrong, and keep the worklist as a query gate of its own:

```toml
# .writfold/gates/no-catch-all.toml
schema = "writfold-gate/1"
id = "no-catch-all"
version = 1
class = "mechanical"
timeout_seconds = 120
argv = ["writfold", "kb", "find", "--where", "is:other", "--expect", "none"]
scope = [".writfold/vocabulary/**", "inventory/**"]
description = "no asset is still of the catch-all kind"
```

```text
$ writfold kb vocab check
# ... vocabulary=conforms judged=4 fits=4 misfit=0 ...          (exit 0)
$ writfold kb find --where 'is:other' --expect none
asset misc-1 [active] Misc @inventory/assets/misc-1.json:5
  via: kind other @.writfold/vocabulary/kinds/other.toml:2
# ... matched=1 undecided=0 expect=violated ...                  (exit 2)
```

Whether that second gate is required is the team's choice in its plan or
guard rules, which is the "allow or refuse" that was asked for. The kind's
`description` says what to use instead. This is in the guide as a recipe.
It comes back as a key only if a team needs a read to flag such a record
where no gate runs.

**Freshness and validators in the asset kind file.** What goes stale at its
own rate, and has its own way of being checked, is a cited source, and that
is declared per citation kind in `.writfold/sources/<kind>.toml`:
`freshness = "ttl"` with `default_ttl = "7d"`, or `freshness = "checked"`
with a `checker` (a `writfold-check-<name>` process that compares whatever
the source offers: a head commit, an update time, a revision) and an
optional `max_age`. A token's own `ttl=` wins over the kind's default
([KB layout](../guide/kb-layout.md#a-citation-token),
[checkers](../guide/checkers.md)). The crawler states lifetimes in its own
config in the same grammar and does not read a KB (decided in the
[crawl RFC](2026-12-19-crawl-in-the-monorepo.md), question 3). An asset
record has `verified_at` and `ttl` of its own. A per-kind default for those
would reuse `verdict::lifetime`, and is left until a KB shows assets, not
their sources, that need it. The vocabulary guide now points to the source
declarations.

**A second name for a relation read backwards (`inverse`).** A relation has
one name. A second one would be a second word for the same edge in every
count, query and citation, with a law needed to keep the two equal. The
other end is already a read: `in:R` and `in:R=T` in `find --where`,
`--direction in` on `impact`, `context --rel` and `path`.

**A regular expression on a string.** It would put a pattern engine and its
dialect inside every verdict, and a pattern is where two readers disagree.
The three formats are forms Writfold already parses. A fourth format is a
one-line amendment when a team names one.

## Proof obligations

- **Kernel** (`crates/writfold-core/src/vocab.rs`):
  - `valued(nullable: bool, shape: &Shape, seen: &Seen, among: bool) -> Fact`:
    `Seen::Null` is `Met` when `nullable`, else `Unmet`; anything else is
    `typed(shape, seen, among)`.
  - `each(list: bool, items: &[Fact]) -> Fact`: not a list is `Unmet`; one
    `Unmet` item is `Unmet`; else one `Unknown` item is `Unknown`; else
    `Met`.
  - `paired(pairs: &[(Fact, Fact)]) -> Fact`: each pair holds whether the
    `from` kind and the `to` kind are under its two kinds (two `is_a`
    facts). `Met` when some pair is `(Met, Met)`; `Unmet` when every pair
    has an `Unmet` side; else `Unknown`.
  - `typed`, `is_a`, `link_end`, `placed`, `all`, `admits`, `conforms` and
    `counted` are not changed. `Shape::OneOf` is read as "text that is one
    of the words the declaration takes"; `among` is that membership, now
    true for an `enum` word and for text of the declared `format`.
- **Theorems** (`proofs/Calculus/Kinds.lean`, law V over a value; a doc
  comment on each, and their rows in `laws/laws.toml`):
  - `valued_null`: `valued n s .null a = .yes ↔ n = true`.
  - `valued_conservative`: `v ≠ .null → valued n s v a = typed s v a`.
  - `valued_false`: `valued false s v a = typed s v a` (a field without the
    key reads as today).
  - `each_yes_iff`: `each l fs = .yes ↔ l = true ∧ ∀ f ∈ fs, f = .yes`.
  - `each_witness`: `l = true → .no ∈ fs → each l fs = .no` (one bad item
    decides, whatever was not read).
  - `each_unread_never_fits`: `.unknown ∈ fs → each l fs ≠ .yes`.
  - `each_scalar`: `each false fs = .no`.
  - `paired_yes_iff`: `paired ps = .yes ↔ ∃ p ∈ ps, p = (.yes, .yes)`.
  - `paired_no_iff`: `paired ps = .no ↔ ∀ p ∈ ps, p.1 = .no ∨ p.2 = .no`.
  - `paired_product`: for the pairs of a product `fs × ts`,
    `paired = (Tri.any fs).and (Tri.any ts)`: a relation written as
    `from` and `to` and the same relation written as every pair agree on
    every link.
  - `paired_unknown_never_fits` and `paired_never_misfit_unread`: follow
    from the two above, stated so the mutants have a named target.
  - The place is still `placed .yes (...)`, so every law V theorem applies
    to it unchanged.
- **Mutants:** `null-fits-always`, `null-fits-never`, `each-ignores-bad-item`,
  `each-empty-misfits`, `each-scalar-fits`, `paired-first-side-only`,
  `paired-unknown-fits`, `paired-any-side-misfits`.
- **Well-formedness.** The new file-level rules (a format on a string only,
  `items` with `list` only, `to` with `ref` only, `pairs` without `from`
  and `to`, a subkind's field against its parent's) go where their
  neighbours are: into `Ontology.WF` and the proved checker with its parity
  cases when the neighbour rule is there, into `sema` otherwise. The laws
  issue lists which.
- **Tested and unproved:** reading the keys, the two parsers (`instant::parse`,
  `instant::ttl`, existing and tested), resolving a ref through the index,
  `kb vocab` and the normal form, the messages. A golden diagnostic per
  new fault; the grammar page gains its blocks and corpus cases with the
  wiring.
- **Referent:** a ref's value is resolved by `vocab::link_end`, the
  resolver of a link's end; a `to` kind and a pair's kinds by
  `vocab::scoped`. No convention chooses either.
- **Universe:** the assets and relationships of the KB root, as for every
  place. A ref whose target is not in the KB is in the remainder
  (`untyped`), printed and counted in the trailer as today.
- **Site:** the read (`vocab check`, `context`, `find --where fit:`) and
  the writes (`record asset`, `record link`, `catalog check`). A write
  refuses what it cannot tell, as now.

## Design

- `FieldDecl` (`crates/writfold-kb/src/vocab/decl_field.rs`) gains
  `nullable`, `format`, `items` and `to`; `KEYS` grows by four. `FieldType`
  gains `List` and `Ref`.
- The value reader in `places_kind.rs` builds the facts and calls the
  kernels: a scalar through `valued`; a list by judging each item with
  `typed` and passing the facts to `each` (and `valued` for the `null`
  case); a ref by the helper a relationship's end already uses
  (`end_kind`, `listed_end` in `places_rel.rs`), moved so both call one
  function.
- `Relation` gains `pairs`. `places_rel.rs` builds one `ends` place from
  `paired` when the relation has pairs, and the two places it builds today
  otherwise. `link_end.rs` (the write) and `counted.rs` (`each_from`) read
  the left kinds of the pairs where they read `from`.
- A subkind that redeclares a field: `format` and `items` must equal the
  parent's; every `to` kind must be the parent's or below one; `nullable =
  true` under a parent that does not allow `null` is a `value.conflict`
  error, since the parent's table still judges the value.
- `kb vocab`'s `identity=` and the `def` digests are over the normal form.
  A key that is not written adds nothing to it, so a vocabulary that does
  not use the new keys keeps both, and no `kind=vocab` citation moves.

### The growth rule

Each addition carries its line, as the
[growth rule](../writfold/vocabulary-grammar.md#the-growth-rule) asks:

| Addition | Line |
|---|---|
| `nullable` | the checked reading of JSON Schema `type: [T, "null"]` |
| `format = "date"`, `"datetime"` | the checked reading of JSON Schema `format: date`, `date-time`, narrowed to UTC with `Z` |
| `format = "duration"` | Writfold only: `<N>d` and `<N>h` are the lifetimes of a citation, not ISO 8601 durations |
| `type = "list"`, `items` | the checked reading of JSON Schema `type: array` with `items` |
| `type = "ref"`, `to` | the checked reading of `sh:class` on a property's value; the resolution through IDs and other names is Writfold only |
| `pairs` | the checked reading of `sh:or` over shapes that put `sh:class` on both ends |

That is more than three "checked reading of" additions, so the trip-wire
fires and option D (read SHACL for kinds and fields) is reopened here. It
is declined again, for reasons that have changed since it was set:

- the standards projection it was to keep in step with was removed on
  18 December 2026 ([#488](https://github.com/writfold-dev/writfold/issues/488)),
  and import was closed until a consumer is named
  ([#337](https://github.com/writfold-dev/writfold/issues/337)). None has
  been;
- the adopter had no shapes graph to bring. Every key above was asked for
  as TOML over JSON records, and each reuses a kernel that is already
  proved;
- the cost of a Turtle reader measured in #337 has not changed.

The rule is amended in the same change: the clause "and its triple in the
projection" is dropped, because there is no projection, and the count
restarts from this RFC. The labelling stays.

## Compatibility and reversibility

No compatibility is owed. An older binary refuses the new keys and leaves
the file's places `untyped`. A KB that uses none of them reads as before,
byte for byte, including `identity=`. Reverting is deleting the keys.

## Alternatives

- **A `null` type, or a union `type = ["string", "null"]`.** A union is a
  second way to write every type and invites `["string", "integer"]`,
  which no place needs. One boolean says the one thing asked.
- **`date` and `duration` as types.** They are text in the record, and
  `enum`, `required` and `--field KEY:string=` already treat them as text.
  A format narrows a string; a type would need its own row in each of
  those.
- **`pairs` as an array of arrays, taking precedence over `from` and `to`.**
  Nested arrays are outside the TOML subset, and "both, but one wins" is a
  rule a reader has to remember. The edge form is already in the lifecycle
  file.
- **Two relations in place of pairs** (`repo-depends-on`, `depends-on`).
  Works today and is the workaround until this is built, but it splits a
  word the team reads as one, and every `--rel` and `out:` names both.
- **A ref as sugar for a link record.** It would make a record nobody
  wrote. The field is judged where it is.
- **Do nothing.** The vocabulary then admits more than the data model
  means in exactly the places a team first declares.

## Evidence and tests

- Lean: the theorems above, the axiom audit, the mutants.
- `crates/writfold-kb/tests/`: `vocab_subkinds.rs` (fields), `vocab_places.rs`
  (the `ends` place, the product law as a property test against the two
  places of today), `vocab_writes.rs` (`record link`, `record asset`),
  `vocab_counted.rs` (`each_from` with pairs), `vocab_decl_tables.rs` and
  `vocab_lint.rs` (each fault, golden), `vocab_normal.rs` (identity
  unchanged for a vocabulary without the keys), `vocab_grammar.rs` (the
  page and the corpus).
- "Removing this check fails a test" for each kernel call site.
- Gates: proofs, quality, unit.

## Rollout

1. Laws: the three kernels, their theorems, mutants and `laws.toml` rows
   (#938). Nothing is wired.
2. Scalars: `nullable` and `format` (#939).
3. `list` and `ref` (#940).
4. `pairs` (#941).

Each of 2 to 4 ships with its guide section, grammar blocks and corpus
cases, and can ship alone. Milestone `v0.6.0-dev.100`.

## Unresolved questions

None before acceptance. For the owner to confirm afterwards: that option D
stays declined and the growth rule loses its projection clause.

## Decision log

- 2026-12-22: accepted under the owner's standing approval of RFCs, from
  the triage of #934. Each request was reproduced on `main` first. Taken:
  `nullable`, `format`, `list`, `ref`, `pairs`. Not taken: a `deprecated`
  verdict (a query gate says it), freshness in the asset kind file (source
  declarations say it), `inverse` (reads from either end exist), a regular
  expression. The trip-wire fired and option D was declined again; the
  growth rule lost its projection clause.
- 2026-12-23 (#938): `valued`, `each` and `paired` are proved before any
  verb reads the keys. `Ontology.WF` and the proved checker do not change.
  The field rules go into `sema`, where their neighbours are
  (`vocab/sema_kind.rs` judges a field's `type`, `enum` and bounds against
  each other and against the parent's): `format` on a non-string, `items`
  without `list`, `to` without `ref`, an empty `to`, `required` naming a
  nullable field, a subkind's field against its parent's, and a field's `to`
  kind that nothing declares (the checker's fields have no ends). An empty
  `pairs`, a pair written twice and a pair that is not two kind names go into
  the reader and `sema`. A pair's kinds that nothing declares need no new
  rule: `wf.rs` gives the checker the left kinds and the right kinds, each
  once, as the relation's ends, and `endUndeclared` covers them, with parity
  cases when the reader lands (#941).
- 2026-12-23 (#940): a `ref` is judged on every row, `find` rows included.
  A row's flags agree with `vocab check` (#382), and a lookup left out would
  have a row say "fits" where the check says misfit. The cost falls only on
  records whose kind declares a `ref`.
- 2026-12-23 (#940): `owner` is a key `--field` does not take, so a ref is
  given there under another key (`--field steward:string=NAME`).
- 2026-12-23 (#941): `#end:from` and `#end:to` do not resolve on a relation
  with `pairs`, and no `#pair:` part is added until asked. Its normal form
  has `pairs` and no `from` or `to`.
