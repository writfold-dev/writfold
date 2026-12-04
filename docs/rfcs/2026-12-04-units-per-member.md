---
rfc: "2026-12-04-units-per-member"
title: "One unit per member: `units = \"each\"`, and a change's files as a scope"
status: accepted
implementation: in-progress
authors:
  - tknawara
created: 2026-12-04
updated: 2026-12-04
issue: "https://github.com/writfold-dev/writfold/issues/375"
milestone: "v0.6.0-dev.70"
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
[second slice](2026-11-26-research-contracts-second-slice.md). The law
comes first, then the kernel, then the wiring.

## Summary

The calculus gains a statement of where a universe comes from: the members
a source listed, each owed until someone covers it, whatever the judged
party names. A unit rule is then a thing with a law above it: every unit is
made of listed members, and every listed member is in a unit.

A generated checklist may say `units = "each"`: one unit per member of the
manifest its scope gate kept, named by the member's id. With a scope gate
whose command lists the files a change touches, "every changed file is
reviewed" becomes a universe Writfold makes on every read, not a list the
agent names.

The scope gate, the manifest format, the universe decision, the row format
and the roll-up are unchanged. No language parser is added, and nothing
decides whether a gate is owed.

## Why the proofs missed it

The field case: a design-review gate is per changed unit. Each one needs a
review, or the change touches none. The agent chose the subjects, so a unit
it never named was never owed, and the gate read as met.

1. **Law U takes its universe as given.** `Calculus.universal allowEmpty
   ms` (`proofs/Calculus/Account.lean:64`) is a word over a list of
   members. Who makes the list is not in the law. Where the judged party
   makes it, the law holds, over the wrong universe. Nothing in the
   calculus says a universe is derived from a source.
2. **The step from a listing to units has no law.** A generated checklist's
   listing does come from a source: the manifest that a passing scope gate
   kept. `units.universe` is linked to `Calculus.whole` and
   `units.generated` to `Calculus.universal`. Between them, `units.pairs`
   is declared out as "enumeration, no law of the calculus"
   (`laws/laws.toml:1550`). `pairs_mem` is proved
   (`proofs/Writfold/Units.lean:155`) and linked to nothing, so no law says
   that every listed member is in some unit. For `pairs` it is false at one
   member: `Pairs 1 = []`, and with `empty = "allowed"` a scope of one
   member is covered with no unit. That is right for "every pair is
   consistent" and is stated nowhere.
3. **`complete` is the producer's word.** `units::Scope.complete` is read
   from the manifest's `coverage` field
   (`crates/writfold-kb/src/gate/checklist/generated.rs:178`). It is a
   hypothesis of `universe_implements`. For `kb impact --manifest` the word
   comes from a linked kernel (`walk.complete`). For any other producer it
   is the command's claim, and the guide does not say so.
4. **A hand-written checklist is declared out, visibly.** Its items are
   statements, not paths, so "a path in scope with no item" is not
   computed: the claims register says the universe is declared out
   ([assurance](../guide/assurance.md#claims-register),
   [#219](https://github.com/writfold-dev/writfold/issues/219)). This one
   was not silent.

The report says it found no way to expand a scope into subjects. That is
partly false: the reader takes any `writfold-manifest/1` whose members each
have an id, a path and a digest (`generated.rs:156-183`), whichever command
wrote it. What is missing is the rule (`generated.rs:110`, `:375-379`; one
member makes no unit, `:386-387`) and a producer other than `kb impact
--manifest`, whose members are KB records (`research.md:23`).

Had the law below existed, `units.pairs` could not have been declared out:
it would have needed a link, and the link would have had to say what
happens at one member.

## The law (calculus first)

New, in `proofs/Calculus/Account.lean`, each with a doc comment. Sketches;
the names are fixed here.

```lean
/-- The account of a listing (law U over law R): the members a source
listed, each judged when someone covered it and left over when no one did.
What was covered and not listed adds nothing. -/
def owed {μ : Type} [DecidableEq μ] (listed covered : List μ) : List Member :=
  listed.map fun m => if m ∈ covered then .judged else .remainder

/-- The covered list never changes how many members are accounted for. -/
theorem owed_length {μ : Type} [DecidableEq μ] (listed covered : List μ) :
    (owed listed covered).length = listed.length

/-- A listed member nobody named is left over: it is owed. -/
theorem unnamed_is_owed {μ : Type} [DecidableEq μ] {listed covered : List μ} {m : μ}
    (hl : m ∈ listed) (hc : m ∉ covered) : Member.remainder ∈ owed listed covered

/-- A listing is whole exactly when every listed member was covered. -/
theorem owed_whole_iff {μ : Type} [DecidableEq μ] (listed covered : List μ) :
    whole (owed listed covered) = true ↔ ∀ m ∈ listed, m ∈ covered

/-- Covering what the source did not list covers nothing. -/
theorem strangers_cover_nothing {μ : Type} [DecidableEq μ] (listed covered extra : List μ)
    (h : ∀ m ∈ extra, m ∉ listed) : owed listed (covered ++ extra) = owed listed covered

/-- A unit rule over a listing of `n` members: every unit is made of listed
members, every listed member is in a unit, and no unit is made twice. -/
structure Enumerates (n : Nat) (units : List (List Nat)) : Prop where
  sound : ∀ u ∈ units, ∀ i ∈ u, i < n
  complete : ∀ i, i < n → ∃ u ∈ units, i ∈ u
  distinct : units.Nodup

/-- Under a rule that enumerates, units all covered leave no listed member
owed. -/
theorem enumerated_cover_is_whole {n : Nat} {units : List (List Nat)} (e : Enumerates n units)
    (cov : List Nat → Bool) (h : ∀ u ∈ units, cov u = true) :
    whole (owed (List.range n)
      ((List.range n).filter fun i => units.any fun u => cov u && u.contains i)) = true
```

`unnamed_is_owed` is the property the field case lacked. With
`remainder_never_whole` it gives: a universal word over `owed listed
covered` is never yes while a listed member is unnamed.

## Proof obligations

- **Kernel:** `writfold_core::units::each(n: usize) -> Option<Vec<usize>>`:
  `Some([0, 1, …, n - 1])` when `n` is at most `MAX_MEMBERS`, else `None`.
- **Theorems**, in `proofs/Writfold/Units.lean`:
  - `each_spec`: the result, for every `n`.
  - `each_mem`: `i ∈ Each n ↔ i < n`.
  - `each_len`: `n` units, so each member has exactly one.
  - `each_over_cap_refused`: over the cap the answer is `None`, never a
    shorter list.
  - `each_enumerates (n : Nat) : Calculus.Enumerates n ((Each n).map
    fun i => [i])`.
  - `pairs_enumerates {n : Nat} (h : 2 ≤ n) : Calculus.Enumerates n
    ((Pairs n).map fun p => [p.1, p.2])`, from the shipped `pairs_mem`,
    `pairs_sorted` and `pairs_len`.
  - `pairs_one_owes_nothing : Pairs 1 = []`: stated, so the one-member case
    of `pairs` is a law a reader can find and not a surprise.
  - `each_unit_current_iff`: a row is current exactly when the definition,
    the seed and its own member are unchanged. An instance of
    `unit_current_iff` with the second member fixed as unchanged, so no
    other member is an input.
- **Links**, in `laws/laws.toml`:
  - `units.each` implements `Calculus.Enumerates` (`each_implements`),
    under `unnamed_is_owed`, `owed_whole_iff` and
    `enumerated_cover_is_whole`.
  - `units.pairs` moves from `[[out]]` to a link to `Calculus.Enumerates`
    for two members or more (`pairs_implements`), with
    `pairs_one_owes_nothing` named beside it. Its Rust does not change.
  - `units.generated` and `units.universe` keep their links.
    `units.unit_moved` stays declared out in this slice.
- **Mutants:** `each-skips-first` (breaks `each_mem`, `each_len`,
  `each_enumerates`); `each-twice` (a member pushed twice; breaks
  `each_len` and `distinct`); `each-ignores-cap` (breaks
  `each_over_cap_refused`); and, for the new link of the shipped kernel,
  `pairs-skips-last` (the inner loop stops one short; breaks
  `pairs_enumerates`), if no calibrated mutant of `units.pairs` already
  breaks it.
- **Tested and unproved:** reading the manifest; unit names and the row's
  file name (`/` written as `_`); `agent prepare --for` and `gate cover`
  with a unit named by a path; the recipe script. A rehearsal,
  `docs/guide/recipes/changed-scope-rehearsal.sh`, run by a test in
  `crates/writfold/tests/`, as the research rehearsals are.
- **Referent:** a unit is one member of the manifest that the scope gate's
  current passing receipt kept. The resolver is `items_from`, never a
  convention about branches.
- **Universe:** the manifest's members, as `Calculus.owed` accounts for
  them. The remainder is printed as `N/M units covered` with each owed
  unit. Whether the manifest lists every changed file is the producer's
  `coverage` word: Writfold checks that the word is `complete`, that every
  member is inside both scopes and that names are distinct. It does not
  compute the diff. The claims register's `covered` row gains the rule and
  says whose word `complete` is.
- **Site:** every reader of a checklist's standing (`gate status`, `plan
  advance`, guards), unchanged.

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
- **A listing Writfold made.** The law says the owed set follows the
  listing. It does not say the listing is right: `complete` from a script
  is the script's word.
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
loads. Linking `units.pairs` changes `laws/laws.toml` and the generated
`laws.md`, not the kernel.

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
- **Leaving `units.each` declared out, as `units.pairs` is.** That was the
  first draft of this RFC. It repeats the cause: an enumeration with no law
  above it.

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

1. **The law.** `owed`, `Enumerates` and their theorems in
   `proofs/Calculus/Account.lean`; `laws.md` regenerated. Plain Lean.
   (v0.6.0-dev.71)
2. **The link of the shipped kernel.** `pairs_enumerates`,
   `pairs_one_owes_nothing` and the `[[link]]` for `units.pairs`, with its
   mutant. No Rust changes. (v0.6.0-dev.71)
3. **`units::each`**, its theorems, its link and the three mutants,
   recorded by the claims run. No caller changes. (v0.6.0-dev.71, with
   [read extent](2026-12-04-read-extent.md), so one claims run records
   both.)
4. **Wiring**, the recipe, its rehearsal and the guides. (v0.6.0-dev.71)

## Unresolved questions

1. **Owner:** the cap. *Default: 64 members, as for pairs, so
   `units::universe` is untouched. A change over the cap narrows the scope
   gate's globs or splits the checklist.*
2. **Owner:** the other rules of #162 (pairs within a group, pairs that
   include the seed). *Default: they stay in Later; each now needs an
   `Enumerates` theorem, or a stated reason why it has none.*
3. **Owner:** should a one-member scope under `pairs` with `empty =
   "allowed"` keep reading as covered? *Default: yes; it is now a stated
   law, and `kb lint` may warn when a `pairs` checklist allows empty.*

## Decision log

- 2026-12-04: drafted from ask 2 of #370 after checking the generated
  checklist on `main`: the manifest reader already takes any producer, and
  only the rule and a producer recipe are missing. Symbol enumeration is
  declined as built in. Accepted under the owner's standing acceptance; not
  yet reviewed by the owner.
- 2026-12-04: amended the same day, proofs first (owner request). Added
  "Why the proofs missed it" and the law (`Calculus.owed`,
  `Calculus.Enumerates`, `unnamed_is_owed`) ahead of the kernel.
  `units.each` is linked, not declared out, and `units.pairs` gains a link
  with its one-member case stated. Nothing is implemented yet.
- 2026-12-04: the second report (#391, section 3) confirms the slice and
  changes nothing in it. File-level units cover the field case; the
  reporter writes its own producer for symbols, as the manifest reader
  allows; the cap of 64 is enough for it, so unresolved question 1 keeps
  its default. Its scorecard row "independent review spent on docs-only
  diffs" is the case under Behaviour, "a change that touches nothing in
  scope": with `empty = "allowed"` the review checklist is covered with no
  unit and no statement, and the gate is still owed, so this is no field
  case for #44.
- 2026-12-04: implemented on a branch for v0.6.0-dev.71, law first; the
  claims run on `main` records it. What changed against the text above:
  (a) the law is a new file, `proofs/Calculus/Listing.lean`, not
  `Account.lean` (in 578 of 611 import cones), and its account is named
  `Calculus.owedOf`: `Calculus.owed` is already the gated count of
  `Gated.lean`. (b) The kernel is a new module, `writfold_core::listing::each`,
  not `units::each`, so `Extracted/WritfoldCore/Units.lean` does not move; it
  uses `units::MAX_MEMBERS`. (c) The links `each_implements` and
  `pairs_implements` name `Calculus.enumerated_cover_is_whole` only: a link's
  laws must mention what it implements (`laws/law_coverage.py`), which
  `unnamed_is_owed` and `owed_whole_iff` do not. (d) Mutants as calibrated:
  `each-skips-first` and `each-ignores-cap` break `each_spec`, `each-twice`
  breaks `each_loop_spec` (the other theorems follow from them);
  `pairs-skips-last` is not added, since the shipped `pairs-drops-last` and
  `pairs-keeps-diagonal` break the specs `pairs_implements` follows from;
  5 core mutants over `Listing.lean`. (e) A one-member unit's row records
  the word `none` for a seed the manifest does not have and for its second
  member, so the `writfold-cover/1` row shape is unchanged. (f) Two ids
  whose row files would have one name (`a/b`, `a_b`) are `SameName` under
  either rule. (g) The rehearsal does not cover units (covering needs
  prepared reports); `crates/writfold-kb/tests/agent_units_each.rs` covers
  them: three members owe three units, covering two leaves the third owed,
  one member edited stales only its unit, a member added is owed alone.
