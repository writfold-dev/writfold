---
rfc: "2026-12-14-typed-asset-fields"
title: "Write a declared asset field through the ordinary record writer"
status: accepted
implementation: complete
authors: [Astra]
created: 2026-12-14
updated: 2026-12-14
issue: "https://github.com/writfold-dev/writfold/issues/419"
milestone: "v0.6.0-dev.79"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Write a declared asset field through the ordinary record writer

## Proof obligations first

There are two questions. **May these extra keys be supplied?** is new.
**Does the resulting asset fit?** is not. The entry template is advice, not
an answer to either question.

### Reuse without changing the verdicts

These are existing `writfold-core` operations and `Writfold.Core.Conform`
links in the [register](../../laws/laws.toml). They prove decisions over
supplied facts, not that the writer supplied the right facts.

| Question | Kernel → link and law |
|---|---|
| Which kind and parents? | `vocab::scoped` → `scoped_implements` (R, `scoped_ambiguous_never_one`); `vocab::is_a` → `is_a_implements` (V, `isA_no_needs_whole`, `cycle_never_no`, `unread_never_no`). `Vocabulary::chain` uses an all-false list: only `Unmet` reaches a root. A positive field hit alone does not establish that. |
| Are required keys present, and values of the declared shape? | `vocab::present` → `present_implements` (`Instance.present_bool_iff_typed`); `vocab::typed` → `typed_implements` (`typed_no_coercion`, `typed_range`, `typed_enum`, `unread_value_untyped`). `Vocab.within_spec` covers inclusive i64 bounds. Enum membership is supplied, including the separate membership check for integer enums. |
| May the pending record be written? | `account::search` → `search_implements` (U, `absence_needs_whole`); `vocab::{placed, all, admits}` → `placed_implements`, `fit_all_implements`, `fit_admits_implements` (V, `Fit.all_admits_iff`). Free or fitting passes; `Vocab.misfit_never_admitted` and `Vocab.untyped_never_admitted` still apply. Silence admits ordinary writes, **not** arbitrary new keys through this option. |
| Does the estate conform? | `vocab::{counted, conforms}` → `counted_implements`, `conforms_implements` (`single_needs_whole`, `silent_never_conforms`). These are **not** preconditions for creating one asset. |

`ontology::check` and `well_formed` (`wf_check_implements`,
`well_formed_implements`) concern the normalized declarations, not argv
uniqueness, ownership or every diagnostic. In particular, a declaration
may be readable and have a semantic error outside `WF`.

### New guard, before any wiring

Add one pure operation in `crates/writfold-core/src/ontology/asset_fields.rs`:

```rust
fn field_problem(listed: bool, matches: usize, rooted: bool, errors: Option<usize>,
                 supplied: &[usize], protected: &[usize], declared: &[usize]) -> Option<Problem>
```

All three slices use the **same** injective interning of exact key names.
`supplied` retains every occurrence in argument order, `protected` is the
fixed set below, and `declared` lists every `[field]` key on the selected
chain, repeats included. Reuse the sibling `search::count_id`
(`Writfold.Core.Ontology.count_id_spec`); `count_keys` on a declaration
would not count duplicate arguments.

- Empty `supplied` → `None` (no extra restriction). Otherwise require the
  kinds directory listed in full, exactly one match at the deciding scope,
  and that kind read through to a root. If not, return `Some(Unresolved)`.
  The other faults below likewise return `Some(problem)`.
- Require `Some(0)` errors. `None` → `Unchecked`; a positive count →
  `Invalid`. Count errors, not warnings, from the existing
  [`sema::of_vocabulary`](../../crates/writfold-kb/src/vocab/sema.rs) on
  **the kind files of that chain**. Filter by exact source paths in the
  same session, before display limits. Only a completed pass covering each
  file can supply a count. Do not gate this on unrelated files, a whole-KB
  lint exit, a formatted message or an inventory verdict.
- In argument order, return the first offending index `i`: `Protected(i)`
  if the key is reserved, else `Duplicate(i)` if its supplied count exceeds
  one, else `Undeclared(i)` if its declared count is zero. Otherwise return
  `None`. This permits the merge, **never** a write on its own.

State `Calculus.assetFields` in plain Lean (R, U, V), over names and lists,
not the implementation's loop. Prove `Writfold.Core.AssetFields.field_problem_total`
and `field_problem_spec` over the Charon/Aeneas translation for all inputs, including
empty and inconsistent facts: exact result above, returned indices in range.
Link by `Writfold.Core.Conform.asset_fields_implements` under injective
interning. `Problem` is a local diagnostic witness, not a new record state.
Register the link and local type in `laws/laws.toml` and regenerate the laws
and assurance tables. These are obligations, not proof results.

| New calculus theorem | Statement | Mutations to calibrate |
|---|---|---|
| `asset_fields_empty` | An empty list always permits the merge | require a kind even on empty input |
| `asset_fields_resolved` | Nonempty success needs listing, one match and a rooted chain | trust a partial listing; accept zero or two matches; stop at a child hit |
| `asset_fields_checked` | Nonempty success requires complete diagnostics and zero errors | default missing to zero; ignore a positive count |
| `asset_fields_once` | Success implies pairwise distinct supplied keys disjoint from protected keys | skip a nonadjacent repeat; allow a reserved key if declared |
| `asset_fields_declared` | Every supplied key must be declared; multiple inherited constraints on one key do not themselves refuse it | accept a typo; require exactly one declaration |
| `asset_fields_exact` | The conditions suffice; first fault and priority as above, success independent of argument order | skip the last input; swap priorities; refuse a legal singleton |

Calibrate the Rust mutations in `proofs/mutants.py` against `field_problem_spec`
(`field_problem_loop_spec` for loop mutations), and independent model
mutations in `laws/core_mutants.py` against the named laws. Retain existing
`string-is-int`, `bool-is-int`, `bound-open`, `own-ambiguous-falls-through`
and `untyped-admits`. Require extraction drift, Lean build, axiom audit and
both mutant suites to pass **before** wiring. Test the unproved boundary
below; in particular Lean cannot detect a dropped argument or `Some(0)`
fabricated by a failed collector.

## Evidence for the change

In a fresh offline Git KB, using the [Harbor journey](../guide/recipes/ontology-journey.sh)'s
vocabulary and published Linux musl dev.75 (`700301580e20`):

- `kb record asset harbor-ledger --kind postgres-database --name 'Harbor ledger' --owner team-harbor --lifecycle active`
  refused missing `pg_version` at `kinds/postgres-database.toml:2` (3).
  Adding `--field pg_version:integer=15` was an unknown argument (1).
  Neither created the file. The [catalog mapping](../../crates/writfold-kb/src/catalog/decl.rs)
  is a fixed list of strings and string lists, not another route for this integer.
- With the team and a hand-written asset, `kb vocab check` reported the
  missing `owned-by` link (2). With that link, integer `15` conformed (0);
  changing only the value to `"15"` or `18` gave `misfit` at line 7 (2).
  The `vocabulary` document did not change across these record edits.
- Negative control: change the field type to `boolean`, leave both integer
  bounds and supply `true`. `kb vocab --json` still said `whole: true`;
  `kb vocab check` reported `vocabulary=conforms` (0) and the JSON trailer
  `well_formed: yes`, **with two `value.conflict` errors**. The new path
  must check the chain diagnostics as well as the value.

## Behaviour and design

### A worksheet, not a new command or file

Derive a read-only guide example from [`kb vocab --json`](../writfold/vocabulary-grammar.md#the-normal-form).
Read the envelope's `vocabulary` (`writfold-vocabulary/1`), not the display
rows. Show `identity`, the selected `kinds[]` entry's `name`, `at`, `def`,
`ancestors` and `chain`. Require a whole document for this recipe; on a
missing document or partial input show `no-vocabulary` or `unread[]` and
stop. Select **one** exact `name`, never the first matching `short`. Stop
on a cycle, unread chain, unresolved named lifecycle or unsupported shape;
consult the declaration diagnostics, not `whole` alone. This conservative
worksheet is not a write prerequisite.

Group `required[]` and `fields[]` by `key`, retaining each `from`, type,
minimum, maximum and enum. For an extra field, show `--field KEY:TYPE=`
using the common `fields[].type`, even when inherited. One input must satisfy
**all** its declarations; never pick a winning ancestor. Mark incompatible
constraints, unknown types and required keys without a supported input as
unsupported. Route built-ins to their own options or generated values.
For the journey, `postgres-database → database → workload` gives:

| Source | Prompt | How to supply it |
|---|---|---|
| `workload` | required `owner` | `--owner team-harbor` |
| `postgres-database` | required `pg_version`, integer 12 through 17 | `--field pg_version:integer=15` |
| `workload` | lifecycle `workload`, first state `planned` | explicitly `--lifecycle active` as in the journey |

Proposed example on that vocabulary, starting without the records:

```sh
writfold kb vocab --json
writfold kb record asset team-harbor --kind org/team --name 'Harbor team'
writfold kb record asset harbor-ledger --kind postgres-database \
  --name 'Harbor ledger' --owner team-harbor --lifecycle active \
  --field pg_version:integer=15
writfold kb record link owned-by harbor-ledger team-harbor
writfold kb vocab check
```

The worksheet is never evaluated as shell code, saved as a schema or read
back. The writer uses its own session's declarations, not the worksheet's
possibly stale identity. No new pin or concurrent-edit guarantee.

### One argument per value

`kb record asset` alone gains repeatable `--field KEY:TYPE=VALUE`. Split
at the first `=` and require exactly one `:` in the head. `KEY` is the
existing case-sensitive `[A-Za-z0-9_-]+` field key, no trimming, escapes,
quoted or dotted paths. `TYPE` is exactly:

- `integer`: `0` or `-?[1-9][0-9]*` in signed 64-bit range;
- `boolean`: literal `true` or `false`;
- `string`: the remaining single-line text verbatim, including spaces,
  commas, `:` and `=`; empty is still text, not a missing argument.

Reject CR/LF, missing delimiters, unknown tags, malformed numbers, overflow
and other syntax errors as usage (1). No null, list, object or file input.
Shell quotes group arguments but do not survive as type information:
`pg_version:string=15` is text even if digits; `pg_version:integer=15` is
an integer. A quote reaching the integer parser is invalid. Tags encode the
caller's value, not the field's admissible type. Do not infer from the key,
parse strings a second time or fall back to text on a failed parse.

Keep each occurrence separately through clap and the typed request, not a
map, CSV or the newline join in `checkpoint::put`. Check the raw kind as
one root or qualified name before comma splitting can discard empty segments
on the new path. Keep the existing `--where` comparison grammar separate.
Observe [option ownership](2026-11-21-record-option-ownership.md) before
and after the positional kind, also for `--field=…`. Do not leak it into
`propose` through the shared `kinds::RECORD`/`PROPOSE` tables or help:
[the proposal codec](../../crates/writfold-kb/src/proposal/codec.rs) has no
asset encoding. Wrong verb or kind: usage (1), no proposal.

### One create, through the existing planner

In [`write::asset::plan`](../../crates/writfold-kb/src/write/asset.rs), keep
slug, fresh ID/alias, name and lifecycle handling. For extra inputs use
`Session::vocabulary`, `Group::find("", kind)` and `Vocabulary::chain`;
qualified names are exact, short record names start at root, parent names
resolve from their declaring namespace. Refuse extra keys without a
vocabulary, a unique readable kind, complete ancestry and checked diagnostics.
A `required` name alone is not a typed field.

Protect **even when omitted or declared** `id`, `kind`, `name`, `aliases`,
`owner`, `lifecycle`, `projects`, `schema_version`, `locator`, `notes`,
`owner_source`, `inspect`, `created`, `verified_at`, `ttl`, `writfold_catalog`
and `writfold_change` (the [asset format](../writfold/kb-v1-design.md#12-records),
reader metadata, catalog ownership and change evidence). Run the guard on
all occurrences **before** merging. A repeated key fails even with equal
values or different tags. Append approved keys in byte order to the existing
fields using only `write::json::Json::{Text,Int,Bool}` and `object`.

Pass those exact bytes through `admit::pending` and `admit::admit` →
`places::judge` → `places_kind::of` and the state place. Keep the existing
`Op::Create` at `inventory/assets/harbor-ledger.json`, `schema_version: 1`,
with `"pg_version": 15` at top level. No patch or second write; unchanged
`KbWrite` crash protocol, refresh, asset row, JSON envelope and exits
(0 on ordinary success). Guard or admission refusal: exit 3, name the
problem and key or unresolved kind, cite the file/line where available;
no asset created or replaced. No new success word. Creation does not add
an ownership edge, pass a gate or certify the KB.

For the same fresh ID, replace the example's field argument in each trial:

| Arguments | Expected refusal (3) |
|---|---|
| `--field pg_version:string=15` | text, not an integer |
| `--field pg_version:integer=18` | above 17 |
| `--field pg_version:integer=18 --field pg_version:integer=15` | duplicate, not last value wins |
| `--field pg_version:integer=15 --field owner:string=other` | protected even without `--owner` |

**Claims register at wiring:** `record asset` judges this ID's pending
bytes under the resolved kind in the planning session. Its universe is
every extra occurrence, protected key, contributing kind and pending place;
name the first fault or missing input in the refusal, never certify a
partial merge. Posture: refuse on doubt. The later `vocab check` accounts
for the inventory including counted relationships and unread files.

## Standards decision revisited

Keep [option B and its growth rule](2026-12-02-ontology-standards-decision.md#the-growth-rule).
This adds **zero** structural constraints, vocabulary productions or query
atoms toward the third-addition trigger. The 31 [case descriptions](../../fixtures/vocabulary-interop/README.md)
and [recorded dev.54 comparison](../../fixtures/vocabulary-interop/results/v0.6.0-dev.54.md)
distinguish hand-written graphs (18 agree, 9 diverge, 4 without a verdict)
from generated graphs (20 agree, 3 diverge, 6 incomplete, 2 without a
verdict). On dev.75 offline, all 29 ordinary native cases matched their
expected outcomes and diagnostic fragments (no `vocabulary=` counts as
unknown). All 31 `kb export --manifest` trailers matched (25 whole, 6
partial). No external validator or gate was run here; the two transition
results below are from the recorded comparison.

- `c06`–`c08`, `m01`–`m05`, `m09` support keeping inherited constraints,
  integer identity, bounds, zero and false. `l2` agrees only after projecting
  distinct live targets rather than counting relationship records.
- `c04` unread relationship and `m06` unread parent give native `unknown`;
  a validator can conform on what remains. Both exports are partial, as
  are `c09`, `m07`, `m08`, `m11`. These are **remainders**, not waivers.
  `c05` is whole but empty: SHACL conforms; nothing was judged natively.
- `m15` and `m16` have whole structural exports. The manifest explicitly
  sets `[needs]` out as `gated-edges`. A receipt for billing cannot retire
  api, nor can a stale pass. Both changes were refused despite conforming
  structure. Law U's `account::whole` proves accounting over the supplied
  classes, not admission or agreement with a validator.

Neither a restricted TOML scalar fragment (another quoting and parsing
boundary) nor raw JSON objects (duplicates can disappear into a map)
improve on explicit arguments here. Native TOML stays the sole declaration
source; `kb export --shapes|--graph|--manifest` remains a derived RDFS/SHACL
Core reading. JSON-LD could encode a graph, not supply inference or missing
evidence. A portable [OKF 0.3](https://github.com/open-knowledge-format/open-knowledge-format/blob/dfef2d1572aba0f9a1b7d305f6cf02836b62cce1/SPEC.md)
view of selected records would serve readers, not asset entry. Neither is
added, imported or claimed conformant. No new editable authority.

## Compatibility, tests and rollout

For dev.79, prove and calibrate first, then wire only the option and planner,
then exercise the journey and update help, guide and changes before release
quality and unit checks. No migration: old binaries reject the flag but can
read the same JSON. No-flag bytes and behavior (including no vocabulary),
catalogs, proposals, readers of hand-edited JSON, declaration paths, schema
names, `identity`, `def` and citation tokens stay unchanged. Removing the
option needs no rollback of files.

Test, not prove, argv, interning and protected-set completeness, TOML and
JSON readers, semantic diagnostics and their attribution, enum membership,
rendering, Git, SQLite and file IO:

- Extend `kb_record_options` and `vocab_writes` with real argv and direct
  requests. Check 12, 15, 17; reject the four cases above and missing
  owner/version, bad state, typo, unknown/ambiguous kind, unread parent,
  cycle, absent vocabulary, invalid boolean bounds and missing diagnostics.
  Plant a dropped last occurrence and an unavailable report treated as
  zero. Exercise conflicting and compatible inherited fields, qualified
  names, warning-only and unrelated invalid declarations.
- Try every protected key even when declared, repeat across tags and flag
  positions, inject line breaks, quoted/escaped keys, JSON punctuation in
  strings, floats, exponent notation, overflow and bad booleans. Assert
  exit class and unchanged files and queues on rejection; round-trip
  strings, false, zero, integer enums and i64 limits without conversion.
- Check exact bytes independent of option order, create/alias conflicts,
  and the worksheet against `vocab_normal`. Compare `kb vocab --json`'s
  `vocabulary` and `kind:postgres-database#field:pg_version` citation pin
  before and after. Recheck the linked estate after index rebuild and in
  a clean clone. Keep hand-written negative reader fixtures distinct from
  failed writer attempts.

## Decision log

- 2026-12-14: accepted under the standing owner decision of 21 November
  2026 for [#419](https://github.com/writfold-dev/writfold/issues/419).
  Typed arguments on the ordinary asset writer only; no language growth,
  catalog extension, new export or change to the standards decision.
- 2026-12-14: The integrated proofs gate recorded 404/404 claims in
  `6e9db6fc` before wiring. The 17 `kb_asset_fields` CLI cases and full
  Harbor recipe passed in an isolated build. The recipe checks all four
  refusals on one unused ID, an integer create, the separate ownership
  obligation and the unchanged declaration and citation pin. Dropping the
  last argument or treating unavailable diagnostics as zero each failed a
  focused test. No external conformance claim follows.
