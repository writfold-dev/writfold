---
rfc: "2026-12-26-one-vocabulary-one-graph"
title: "One vocabulary, one graph: `find --where` over every record kind, and a `ref` field as an edge"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-27
issue: https://github.com/writfold-dev/writfold/issues/1725
milestone: "v0.6.0-dev.92.1"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One vocabulary, one graph

From an outside read of the architecture, tested and measured against
v0.6.0-dev.91.7.1. The read called it two brains: a declared vocabulary and
query gates for an inventory of assets, and fixed schemas for the records an
engineering project lives on (decisions, tickets, investigations,
signatures, corrections, runbooks). It is right about what a user can ask
and wrong about how deep the split goes: the index is one graph already.

## Summary

1. **One universe for a query.** `find --where` ranges over every record
   kind. The expression names the kind (`is:decision`, `is:asset`,
   `is:record` for all); an expression that names none is refused with the
   fix, so no existing query gate changes its meaning in silence.
2. **One graph.** An edge is a triple with its origin: a relationship
   record, or a field of a record. `out:` and `in:` read both. A declared
   `ref` field makes an edge of the relation it names. A relationship record
   remains for an edge that carries its own status, evidence, applicability
   or dispute.
3. **One vocabulary, more places.** `.writfold/vocabulary/kinds/` may
   declare fields for the built-in record kinds. Each built-in kind is a
   place of its own: declaring `decision` closes the fields of decisions and
   nothing else. Their lifecycles stay the built-in ones (law T).
4. **No cliff.** `kb vocab draft` prints the declarations that fit what the
   KB holds now.

Law U and Law V keep their statements. What changes is the universe they
are instantiated over, and that is said in the claims register.

## Motivation

- `kb find --where 'is:decision state:accepted out:references=harbor-api'`
  cannot be asked, and no gate can hold "no accepted decision references a
  retired asset" (`crates/writfold-kb/src/matching/listing.rs:71` reads
  `kind = 'asset'`; `vocab/check.rs:51` reads assets and relationships).
- The [ontology journey](../guide/ontology-journey.md) records an asset
  with `--owner team-harbor` and then the same fact again as
  `record link owned-by harbor-ledger team-harbor`, because a `ref` is
  "checked, not walked"
  ([vocabulary from adoption](2026-12-22-vocabulary-from-adoption.md)).
  That RFC gave no reason beyond keeping the walk on relationship records;
  the cost of the second entry was not weighed there.
- The index already holds what is needed: one `records` table for every
  kind, and one `edges` table with an `origin` (`authored` for a
  relationship record, `field` for a Markdown record's front matter,
  `mention` for an inferred one). `context`, `impact` and `uses` walk it.
  Only the vocabulary's readers stop at assets.

**What the read overstates.** Decisions, tickets and investigations are not
unstructured text under a ranking function: they are typed records with
links, `why`, `timeline`, `uses` and `impact`. What they lack is a declared
field and a query.

## Measured

A synthetic KB of 10,000 assets, 5,000 relationships and 5,000 decisions:

| | Today |
|---|---|
| `index rebuild` | 1.53 s |
| one edited record, then `find` | 0.31 s |
| `find --where 'is:service'` (6,000 rows) | 0.14 s |
| `find --where 'is:service out:depends-on=ID'` (6 rows) | 1.7 s |
| `vocab check` | 0.46 s |
| `index status`, the floor of any verb | 0.11 s |

The anchored query is slow for a reason that this design removes
([#1726](https://github.com/writfold-dev/writfold/issues/1726)).

## Proof obligations

- **Kernels** (`crates/writfold-core`):
  - `instance::interpret` takes edges with an origin
    (`Edge { src, rel, dst, origin: Link | Field, live }`) where it takes
    relationships now. A field's edge is live while its record reads.
  - `vocab::placed` is called with one more place per built-in record
    kind; its signature does not change.
  - `query::scope(expr) -> Scope` (new): `Kind(k)`, `Every` or `Unscoped`;
    `Unscoped` is refused before anything is read.
  - `vocab::drafted(seen) -> Decl` (new): the least declaration under which
    every record seen fits.
- **Theorems:**
  - `field_edge_is_link_end`: an edge from a `ref` field fits exactly when
    a relationship record with those ends and that relation fits. One judge
    for both origins.
  - `out_is_count` and `in_is_count` restated over edges of either origin;
    `origin_never_decides`: for a live edge, `out:` and `in:` give the same
    fact whichever origin it has.
  - `scoped_listing_sound`: the listing of `is:k` over all records equals
    the listing over the records of kind `k`; so every present asset query,
    written with `is:asset`, lists what it lists today.
  - `unscoped_never_answers`: no verdict is given for an expression with no
    kind atom.
  - `place_per_kind`: declaring one built-in kind leaves the fit of every
    record of another kind as it was (the cliff cannot cross kinds).
  - `drafted_fits`: every record seen fits the drafted declaration, and
    `drafted_is_least`: removing any line of it makes one misfit.
  - Law U as it stands: a record or a field that does not read is counted
    as undecided, and `none` needs every file read.
- **Mutants:** a field's edge judged without its relation's `pairs`
  (`field_edge_is_link_end`); `out:` reading links only
  (`origin_never_decides`); the scope defaulting to assets
  (`unscoped_never_answers`); a declaration of `decision` closing the
  place of asset kinds (`place_per_kind`); a draft that omits a field seen
  once (`drafted_fits`).
- **Model:** `spec/KbWrite` is unchanged: a record's edges are written with
  the record. The refresh's model (`KbHookRead`, `KbSiblingView`) is
  unchanged: field edges are rows of the file that made them and are
  replaced with it.
- **Tested and unproved:** the SQL that lists candidates, the reader of a
  `ref` in asset JSON, `kb vocab draft`'s printing, the lint row for an
  unscoped expression.
- **Referent, universe, site:** a query's universe is the records of the
  kinds its scope names, at the snapshot `kb vocab check` reads; the
  remainder is `undecided=`. The claims register's rows for `find --where`,
  `vocab check` and `delta --where` change their universe column.

## Behaviour

```toml
# .writfold/vocabulary/kinds/service.toml
[field.owner]
type = "ref"
to = ["team"]
relation = "owned-by"        # the edge this field makes; absent: checked only, as today
```

```text
$ writfold kb record asset harbor-ledger --kind service --name "Harbor ledger" --owner team-harbor
$ writfold kb find --where 'is:service out:owned-by=team-harbor'
asset harbor-ledger [active] Harbor ledger @inventory/assets/harbor-ledger.json:5
  via: harbor-ledger owned-by team-harbor @inventory/assets/harbor-ledger.json:8
$ writfold kb find --where 'is:decision state:accepted out:references=harbor-db' --expect none
$ writfold kb find --where '!has:owner'
error[where.unscoped]: the expression names no kind
  = help: write `is:asset` for what this listed before, or `is:record` for every kind
```

A field edge and a relationship record that say the same triple are one
edge to a walk; the record's status decides whether it is live.
`kb vocab check` names the pair once (`!vocab=twice-said`) so that a KB can
drop the record.

**For an existing KB**, one command: `writfold kb vocab migrate` prints a
patch (as `catalog diff` does; nothing is written) that adds `is:asset` to
every unscoped expression in gates, lifecycles and `queries.jsonl`, and
lists each relationship record whose triple a declared `ref` now gives.
`kb lint` refuses an unscoped expression from the same release on. An old
binary reading the new files refuses the `relation` key by name.

## Core, the harness and Claude Code's hooks

1. Every fact here (a record's kind, an edge, a fit, a query's answer)
   holds with no harness. Core's, all of it.
2. The harness knows nothing more; its `kb` tool asks the same verbs
   (#1713).
3. A hook runs the same query gate through the same kernel: nothing is
   weaker there.
4. Which fields a decision should carry in a project is the project's
   vocabulary, shipped as an example (`kb init --example vocabulary`), not
   as code.
5. `writfold-core`: `instance`, `vocab`, `query`. `writfold-kb`: the index,
   the readers, the verbs. `writfold-domain`: nothing.

Another harness that used Core tomorrow gets all of it.

**A placement the present code has wrong:** the fields and the lifecycle of
the six built-in record kinds are constants in `writfold-records` and
`writfold-kb`, beside a vocabulary that can declare the same things for
assets. They become the built-in declarations of those kinds, read by the
one judge.

## Cost on the hot paths, and where it gets faster

| Path | Adds | Budget on the KB above |
|---|---|---|
| A refresh of one record | its field edges, rows of the same file, replaced by `edges_prov` as now | no more than 0.33 s (0.31 s today) |
| A rebuild | one edge row for each `ref` value: 10,000 rows on 25,000 | no more than 1.7 s (1.53 s) |
| `find --where 'is:service'` | the kind and the state in the listing's own statement, so other kinds are not read | no more than 0.14 s (0.14 s) |
| An anchored atom | candidates from the edge index | 0.13 s (1.7 s today) |
| `vocab check` | 5,000 more records judged when decisions are declared | no more than 0.7 s (0.46 s) |
| A hook call with no query gate | nothing | under 10 ms |
| A turn's start | nothing | unchanged |

Where it could be better still: a query gate at a stop is asked again and
again on a KB that has not changed. Its answer may be kept in the derived
index, keyed by the snapshot's identity and the expression, and used only
at that identity (`kept_only_at_identity`, a law of its own, with the
mutant that uses it one commit later). Measured first: it is worth it only
if a second ask is not already at the floor of 0.11 s.

## Compatibility and reversibility

Nothing is owed to an old binary. The index's schema number goes up and the
index is rebuilt, as on any such change. A KB with no vocabulary is free as
before. Reverting drops the `relation` key and the scope rule; records are
untouched.

## Alternatives

- **Leave engineering records out.** The inventory is then the only part of
  a project's memory that a gate can hold to anything.
- **Let a project redefine a decision's lifecycle.** `why` and `status`
  stand on it; declined until a project needs it, and then as subkinds.
- **Every edge a relationship record.** That is today, with the second
  entry.
- **Multi-hop paths and "or" in `--where`.** Not here. `state:a,b` is an
  "or" within one atom and `!` a negation; for a guardrail, "none of A or
  B" is two gates, each with its own witnesses. A filter on the far end
  (`out:R[is:database state:retired]`) is the one extension with a clear
  use, and it is a named follow-up since it must keep law U across the
  hop: a far record that does not read makes the near one undecided.

## Evidence and tests

The fixtures of `Where.lean` and of the vocabulary grammar, each written
with a scope; the journey with one entry; the equality test of #1726; the
budgets as tests on the synthetic KB.

## Rollout

1. #1726, the anchored atom: no design, no kernel.
2. The laws over edges with an origin and the scope, with their mutants: a
   proof run.
3. The scope rule, `vocab migrate`, `find --where` over every kind.
4. `relation` on a `ref` field; the journey's one entry.
5. Declared fields for the built-in kinds; `vocab draft`.

## Unresolved questions

1. **Owner:** may a project declare a subkind of a built-in record kind
   (an `adr` that is a `decision`)? Default: not in this RFC.
2. **Owner:** should a `ref` with no `relation` make an edge named by its
   key? Default: no; an edge is made only where the declaration names one,
   so that no KB gains edges by updating.

## Decision log

- 2026-12-26: Drafted, with the measurements above.
- 2026-12-26: Accepted by the owner as the direction. A study of the ontology
  itself is under way and may extend or supersede parts of this design; nothing
  is built before the two are one.
- 2026-12-27: placed at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards). The
  laws of the instance widen with the ontology's kernels in the second
  proof run (#1763 among them); the anchored atom is #1726 and waits for
  nothing. Its other parts are cut as issues when that proof run's fixed
  part is frozen. First release: v0.6.0-dev.92.1; the order is in
  `docs/writfold/release-plan.md`.
