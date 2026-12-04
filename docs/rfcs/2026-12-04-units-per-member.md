---
rfc: "2026-12-04-units-per-member"
title: "One unit per member: `units = \"each\"`, and a change's files as a scope"
status: accepted
implementation: not-started
authors:
  - tknawara
created: 2026-12-04
updated: 2026-12-04
issue: "https://github.com/writfold-dev/writfold/issues/375"
milestone: "v0.6.0-dev.71"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One unit per member

Ask 2 of the feedback of 4 December 2026
([#370](https://github.com/writfold-dev/writfold/issues/370)), a user
report from a gated agent setup on v0.6.0-dev.65, and the "per document"
rule that [#162](https://github.com/writfold-dev/writfold/issues/162) left
open. It adds one unit rule to the generated checklists of
[research contracts](2026-11-25-kb-research-contracts.md) and their
[second slice](2026-11-26-research-contracts-second-slice.md).

## Summary

A generated checklist may say `units = "each"`: one unit per member of the
manifest its scope gate kept, named by the member's id and owed until it is
covered. With a scope gate whose command lists the files a change touches,
"every changed file is reviewed" becomes a universe Writfold makes on every
read, not a list the agent names.

The scope gate, the manifest format, the universe decision, the row format
and the roll-up are unchanged. No language parser is added, and nothing
decides whether a gate is owed.

## Motivation

The field case: a design-review gate is per changed unit. Each one needs a
review, or the change touches none. The agent chose the subjects, so a unit
it never named was never owed, and the gate read as met.

The report says it found no way to expand a scope into subjects. That is
partly false:

- a generated checklist makes its items from the manifest that a scope
  gate's current passing receipt kept, and a member with no covered unit
  keeps the gate open ([research](../guide/research.md), "Review units");
- the reader takes any `writfold-manifest/1` whose members each have an id,
  a path and a digest (`crates/writfold-kb/src/gate/checklist/generated.rs:156-183`),
  whichever command wrote it.

Two things are missing:

- the only unit rule over a manifest is `pairs` (`generated.rs:110`,
  `:375-379`), and fewer than two members make no unit (`:386-387`), so one
  changed file is owed nothing;
- the only producer shown is `kb impact --manifest`, whose members are KB
  records (`research.md:23`).

## Behaviour

```toml
# .writfold/gates/changed.toml: what this change touches
schema = "writfold-gate/1"
id = "changed"
version = 1
class = "mechanical"
argv = ["sh", "{gate}/changed-scope.sh", "--base", "origin/main", "--out", "{artifacts}/manifest.json"]
timeout_seconds = 60
scope = ["src/**"]
retain = ["manifest.json"]
accept = ["satisfied"]
```

```toml
# .writfold/gates/design-review.toml
schema = "writfold-gate/1"
id = "design-review"
version = 1
class = "checklist"
scope = ["src/**"]
items_from = "changed/manifest.json"
units = "each"
empty = "allowed"      # a change that touches nothing in scope owes no unit
```

- **The units.** One per member, in id order, named by the member's id
  (`src/batch.rs`), with the text `<id> is reviewed`. Each is required and
  takes evidence of its own, as a pair unit does: a report prepared `--for
  design-review.<id>`.
- **`gate status`** shows `3/5 units covered`, each owed unit `[open]`, and
  a `next:` line for the first.
- **A file changed later** is inside the scope gate's `scope`, so that gate
  reads `stale` and the checklist has no units (`why: the scope gate
  changed is stale …`). After `gate run changed`, the new member's unit is
  owed. An earlier row stays current while the checklist's definition, the
  seed if the manifest has one, and its own member are as the row recorded.
- **A change that touches nothing in scope** gives a manifest with no
  members. With `empty = "allowed"` the checklist is covered with no unit;
  without it, it is not. No statement is involved.
- **Over 64 members** there are no units, and the reason names the count,
  as today.
- **`kb lint`** takes `each` as a value of `units`; `items_from =
  "candidate"` still takes only `blocks`.

**The producer recipe**, `docs/guide/recipes/changed-scope.sh`, uses Git
only. It lists the files that differ between the merge base of `--base`
and the work tree, untracked files included, as members (`id` and `path`
the path, `digest` the SHA-256 of the bytes, or the word `absent` for a
deleted file). It writes `coverage` `complete` only when the base resolves
and every Git command answered; otherwise it writes `partial` and exits 2,
and the scope gate fails.

**What an existing setup can notice:** nothing. A definition with `units =
"each"` is refused by an earlier release at the key's line.

## Proof obligations

- **Kernel:** `writfold_core::units::each(n: usize) -> Option<Vec<usize>>`:
  `Some([0, 1, …, n - 1])` when `n` is at most `MAX_MEMBERS`, else `None`.
- **Theorems**, in `proofs/Writfold/Units.lean`:
  - `each_spec`: the result, for every `n`.
  - `each_mem`: `i ∈ Each n ↔ i < n`. No member is without a unit and no
    unit is without a member. This is the property the field case lacked.
  - `each_len`: `n` units, so each member has exactly one.
  - `each_over_cap_refused`: over the cap the answer is `None`, never a
    shorter list.
  - `each_unit_current_iff`: a row is current exactly when the definition,
    the seed and its own member are unchanged. An instance of
    `unit_current_iff` with the second member fixed as unchanged, so no
    other member is an input.
- **Mutants:** `each-skips-first` (breaks `each_mem`, `each_len`);
  `each-twice` (a member pushed twice; breaks `each_len`);
  `each-ignores-cap` (breaks `each_over_cap_refused`).
- **Law and link:** `units.each` is declared out in `laws/laws.toml` with
  the reason `units.pairs` has: an enumeration, not a word of the calculus.
  The universal word is said by `units.generated` (law U:
  `empty_never_yes`, `remainder_never_whole`) and whether there is a
  universe by `units.universe` (`Calculus.whole`). Both are unchanged and
  keep their links; `unit_moved` is unchanged.
- **Tested and unproved:** reading the manifest; unit names and the row's
  file name (`/` written as `_`); `agent prepare --for` and `gate cover`
  with a unit named by a path; the recipe script. A rehearsal,
  `docs/guide/recipes/changed-scope-rehearsal.sh`, run by a test in
  `crates/writfold/tests/`, as the research rehearsals are.
- **Referent:** a unit is one member of the manifest that the scope gate's
  current passing receipt kept. The resolver is `items_from`, never a
  convention about branches.
- **Universe:** the manifest's members. The remainder is printed as `N/M
  units covered` with each owed unit. Whether the manifest lists every
  changed file is the producer's `coverage` word: Writfold checks that the
  word is `complete`, that every member is inside both scopes and that
  names are distinct. It does not compute the diff. The claims register's
  `covered` row gains the rule.
- **Site:** every reader of a checklist's standing (`gate status`, `plan
  advance`, guards), unchanged.

## Design

1. `generated::check` takes `each` for a manifest source and keeps
   `blocks` for `items_from = "candidate"`. The definition digest's line
   becomes `units=each`, so a checklist that changes rule has stale rows.
2. `generated::expand` makes the items from `units::each` when the rule
   is `each`. A unit's row records the definition digest, the seed's
   digest when the manifest has one, and its member's digest; it is judged
   by `unit_moved` with the second member passed as unchanged.
3. Before wiring, a test decides one caller fact: two member ids whose row
   file names would be equal (`a/b` and `a_b`) are reported as not
   distinct, so `units::universe` refuses them as `SameName`.

## What this does not give

- **Units finer than a file, built in.** There is no language parser on the
  product path, and the one there was is removed
  ([#54](https://github.com/writfold-dev/writfold/issues/54)). A team's own
  producer may list symbols as members (`id = "src/batch.rs#flush"`, `path`
  the file). Writfold judges the manifest, never the parse.
- **A base that moves.** The base is named in `argv`, so changing it makes
  receipts stale. The ref moving on the remote is an undeclared input, as
  [receiving work](../guide/receiver.md) says of any command.
- **Correctness of a review.** Coverage is not correctness, as for pairs.
- **A cheap unit.** Each unit costs a prepared worker, a delivered report
  and a cover row. `gate cover --from` writes the rows in one call.

## Compatibility and reversibility

`units = "each"` joins the definition digest only where written. Rows of an
`each` checklist are `writfold-cover/1` files as today. Reverting refuses
the value; rows already written then read under a definition that no longer
loads.

## Alternatives

- **A scope that expands to changed public symbols**, as the report
  proposed. Declined as built in, for the reason above; open to a team's
  producer.
- **Gates owed by what a change touches**
  ([#44](https://github.com/writfold-dev/writfold/issues/44),
  [RFC](2026-11-20-gates-owed-by-diff.md)). Not needed here and still held:
  the gate is always owed, and the change decides its units. A wrong glob
  cannot hide the gate.
- **A "none changed" waiver.** Not needed: an empty manifest is a computed
  fact.
- **A built-in verb that writes the manifest.** Not in this slice. The
  recipe is a script hashed into the gate's digest; a verb follows only if
  the script proves fragile.
- **A higher cap for `each`.** Not in this slice: it changes
  `units::universe` and its proofs. See the unresolved question.

## Evidence and tests

- The rehearsal's cases: a change of three files owes three units;
  covering two leaves the gate open and names the third; a fourth changed
  file makes the scope stale and, after it runs again, is owed alone; a
  change outside the scope owes nothing with `empty = "allowed"` and is not
  covered without it; a base that does not resolve gives `partial` and no
  units; a deleted file is a member.
- Every existing `pairs` and `blocks` golden is byte-identical.
- Gates: proofs, then quality and unit.

## Rollout

1. `units::each`, its theorems, its `[[out]]` row and the three mutants,
   recorded by the claims run. No caller changes. (v0.6.0-dev.71, with
   [read extent](2026-12-04-read-extent.md), so one claims run records
   both.)
2. Wiring, the recipe, its rehearsal and the guides. (v0.6.0-dev.71)

## Unresolved questions

1. **Owner:** the cap. *Default: 64 members, as for pairs, so
   `units::universe` is untouched. A change over the cap narrows the scope
   gate's globs or splits the checklist.*
2. **Owner:** the other rules of #162 (pairs within a group, pairs that
   include the seed). *Default: they stay in Later, each with its own
   theorem.*

## Decision log

- 2026-12-04: drafted from ask 2 of #370 after checking the generated
  checklist on `main`: the manifest reader already takes any producer, and
  only the rule and a producer recipe are missing. Symbol enumeration is
  declined as built in. Accepted under the owner's standing acceptance; not
  yet reviewed by the owner.
