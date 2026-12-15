---
rfc: "2026-12-15-evidence-reuse"
title: "What still holds for this subject, across runs?"
status: accepted
implementation: not-started
authors:
  - tknawara
created: 2026-12-15
updated: 2026-12-15
issue: "https://github.com/writfold-dev/writfold/issues/434"
milestone: "Reuse before run"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: What still holds for this subject, across runs?

## Proof obligations

This decision fixes the **calculus and the read boundary**. The following
laws are required work, not claims about dev.80. No new evidence can meet
an obligation under this RFC. [Receipt parity](2026-12-15-receipt-validity.md)
comes first. File formats, command grammar and active credit have separate
review points.

### Specification first (#435)

Let a question name a subject, a revision to judge against, a gate and,
where relevant, an item. A filing is a particular run, path and pinned
content, not just a gate ID. Given the question and one filing:

1. Resolve the referent (R). Without a unique binding, return unknown, not
   invalid. No predicate about a different project can refute this one.
2. Derive **required keys** from the effective definition and its mandatory
   bindings, independently of the captures actually present. Each key
   includes its type and namespace. Join each to exactly one captured and
   one comparable current value. Reject duplicate, foreign or extra keys
   in the asserted basis; a missing or ill-formed join is unknown. Do not
   silently drop it. An explicit, completely measured absent path is a
   value, unlike an unread path.
3. From that root follow every direct, pinned reference required by the
   source records. Define reachability by the reflexive transitive closure
   of these edges, **not** by the nodes the implementation happened to
   visit. Each reached identity must resolve uniquely and its outgoing list
   must be accounted for. Require a finite acyclic justification: a diamond
   may share a leaf, a cycle cannot support itself. A missing endpoint,
   ambiguous digest, cut or cycle leaves a remainder. Unrelated unreachable
   records are not prerequisites of this filing.
4. Judge comparable facts (A). Combine the resulting members with
   [`universal false`](../../proofs/Calculus/Account.lean) (U): **invalid**
   iff a resolved required comparison has a negative witness; **valid** iff
   the required universe is inhabited, whole and all its comparisons hold;
   **unknown** otherwise. Keep remainders even beside a witnessed invalidity.
   A reason names the required key and a resolved path to it, or the first
   unresolved edge. A bad join cannot itself be evidence that bytes changed.
   The root's mandatory bindings make a leaf nonempty; no extra dependency
   is needed for a leaf.

This is **currency**, not support. A current failed observation is a useful
answer. A passed check with a moved premise is not current. Neither a
current failure nor an unknown can supply affirmative credit. Dependencies
that must *support* an item also have to satisfy its original outcome,
issuer and binding rules; freshness alone never proves that conjunction.

### Kernel and laws to prove

Pure interfaces in `crates/writfold-core` (schematic types, not wire names):

| Operation | Required calculus law and extracted link | Mutations that must fail |
| --- | --- | --- |
| `reuse::join(required, captured, present) -> Vec<Comparison>` over typed identities and optional measurements | `join_exact`: bijection on the declared keys, with equality only within a domain. Specialize [I](../../proofs/Calculus/Inputs.lean) and the [premise join](../../proofs/Calculus/ExitInputs.lean). | Zip by position, intersect keys, equate a missing pair, drop the last key, accept a duplicate. |
| `reuse::closure(root, records, references, gaps, limit) -> Accounting` over pinned nodes and direct edges | `dependency_complete`: a whole result represents exactly the reachable nodes and all required edges with a well-founded order. `path_independent`: order and sharing leave the verdict unchanged for equal accounted facts. Prove against the closure above, not against a second traversal. | Skip the last child, count a cycle as visited success, reject a shared leaf, use only the first path, mark a cut whole. |
| `reuse::judge(question, root, inventory, observations, now) -> Judgment` (word, witness and remainder) | `valid_exact`, `invalid_has_witness`, `unknown_never_credits` via R/A, U and `Tri.admits`; `legacy_standing_unchanged` for the ordinary reader without opt-in. A positive closed-source example must compute to valid. | Accept empty, erase a known change beside a gap, trust a pass bit, refresh the observation time, reject everything. |
| Subject resolution and `target::reviewed(request, repositories, objects) -> Resolution` (#436) | `subject_resolution_exact`, `alias_order_free`, `review_target_exact`, `wrong_repo_unknown`, `ordinary_target_unchanged` via [resolve and settle](../../proofs/Calculus/Referent.lean). | Same number in another repo, infer identity from a branch, use the checkout or default target after explicit failure. |
| `reuse::lookup(filter, candidates, gaps) -> Search` (#439) | `lookup_witness_exact`, `closed_source_preserved`, and `absence_needs_whole` via `search`. `lookup_agrees_with_status`: project the same **filing facts** under equal inputs, not the same winner or permission. | Drop closed runs, coalesce two runs by key, claim absence on a cut, choose by cross-run sequence number. |

Never take `valid`, `closure_complete` or `authorized` as a trusted Boolean
in place of the computation. The enumerator reports its raw keys, references
and failures. Prove termination and totality including resource limits.
Prove a positive and a counterexample for each decision. Add doc-commented
laws in `proofs/Calculus`, conformance from the Charon/Aeneas extraction,
registrations in `laws/laws.toml`, words, lifecycles and sorts as applicable,
generated pages, audit and both mutant sets. The recorded proofs gate must
pass **before** each new decision is wired. Translation failures do not count.

**Tested, not proved:** parsing, identity interning, canonical bytes, Git
objects, SQLite snapshot and rebuild, completeness of IO reports, checker
transport and actual reads, sampling clocks, limits and rendering. An
extracted theorem about supplied measurements cannot certify that a tool
reported its entire read set or told the truth. Require differential CLI
fixtures and deliberate adapter omissions. Add [claims-register](../guide/assurance.md#claims-register)
rows for the filing and search separately. This reader has no admission site.

## Motivation and vocabulary

The [report triage](https://github.com/writfold-dev/writfold/issues/434)
started from dev.73 guides. On dev.80, `runs --key` can already find closed
runs and `gate status --run` can judge a known run. [Replay](../guide/execution-replay.md)
traces a particular history. [Loop comparison](2026-12-14-recorded-exits.md)
is about two recorded exits, not what can stand today. None proves that a
new session found all the checks for the same review.

| Word | Meaning here |
| --- | --- |
| Subject | The thing under review. Distinct from its current head, a checkout, project nickname, run key or session. |
| Gate / item | A defined obligation / one member of a checklist. Its rubric is what was asked. |
| Filing / origin | Where the evidence is recorded / the original act or observation it reports. Two copies do not establish two acts. |
| Basis / pin | The facts required to remain applicable / one recorded binding compared to its present counterpart. |
| Outcome / validity / standing | What happened then / what still holds / what decides this obligation under this policy now. |
| Lookup / credit | Finding evidence / explicitly allowing that evidence to answer an obligation. Neither is another execution. |

Carry the distinctions into the [generated glossary](../../laws/glossary.toml)
when the words ship. Do not introduce a parallel ontology.

## Behaviour and capture boundaries

**Example, not a shipped command.** A new session on review 17 asks for
`unit` in plan `change`. A closed run has a pass at A; another records a
failure at B. At B, show both original outcomes and their sources. Under a
head basis the first has a witnessed mismatch; the second may be valid and
failed. Under a complete path basis an unrelated edit need not invalidate
the first. Neither result chooses a new winner. If a third run's plan is
unreadable, keep both hits and report the gap. With no hits and that gap,
the answer is unknown, not “nothing has been checked”.

**Subject (#436).** Resolve a review by authority, canonical repository and
review number. URL and qualified aliases must resolve to that same tuple.
Use explicit context for any shorthand. A branch requires a witnessed
binding. Separately bind the reviewed repository and full local commit;
base and head repositories can differ. A code token's `rev=` is not usually
the judgment target. [Existing targeting](../guide/validation.md) already
has declarations, remote selection and a local `ref=` override. Explicit
review mode must never fall back to them on failure. Partition cached
answers by the actual target. “Fresh at this commit” says nothing about the
forge now. Historical KB `--at` is another coordinate.

**Capture (#437).** A proposed `valid_while` declaration can narrow, not
remove, integrity, subject, applicable definition, scope, premises or
provenance checks. In particular it cannot retroactively make an old broad
scope narrower. Require the following distinctions in its format RFC:

| Basis | Required comparison |
| --- | --- |
| `head` | Exact repository and immutable commit, not a moving ref name. |
| `paths` | Bound root and complete measured membership, relevant modes, bytes, absence and enumerated directories. A declared glob, a diff and a tool reporting some paths are not proof of the actual footprint. Without an adequate capture contract, report unknown. |
| `digest` | Same domain, algorithm, representation and value. Equal strings alone do not suffice. |
| `doc-revision` | Same unambiguous record and its specific revision, not a similar title or successor. |
| `ttl` | Original observation instant, applicable lifetime and judgment clock; never date a check from its import. Reuse existing time semantics; wider age changes belong to #45. |
| `none` | Explicitly no additional variable comparison. Never waives mandatory pins or authorizes reuse. Distinct from absent declaration, missing capture and a policy forbidding credit. |

Current [gate definitions](../guide/gates.md) already hash checker inputs
and policy; ordinary checklist edits invalidate the whole definition. Before
allowing narrower item reuse prove `item_change_local` and
`shared_policy_invalidates` over a shared-policy pin plus the item rubric,
including changes of membership and relevant issuer rules. Do not split by
line number. Capture direct dependency edges from structured references as
part of the judgment, never infer them from prose or from a current
[execution view](../guide/agents.md). Prove `capture_exact` and
`edge_projection_exact` against those references. No retroactive reconstruction.

**Validators (#438).** Exercise [existing checkers](../guide/checkers.md)
with an offline opaque-validator fixture first. Distinguish weak from strong,
resource and representation, validator age and age of the cached check.
No network or checker execution on lookup. An undeclared kind's legacy lack
of expiry does not supply a validator. Preserve #33 and #200–202's holds.

**Lookup (#439).** Enumerate open and closed runs in the requested KB view.
An exact gate or plan filter narrows only with demonstrated membership;
uncertain membership remains visible as a gap. Report source run and state,
path and digest, original time, outcome, captured and present values or
stable locators, reason, dependency and policy separately. Count unread,
unresolved and work cut before paging, separately from display omissions.
Complete empty search is an answer (0); incomplete search is partial (2)
even with hits. No attachment, tracked write, gate invocation or selection
of a global winner. A separate [credit draft](2026-12-15-evidence-credit.md)
covers authorization. A possible `saw:lookup` event (#441) is reported
activity only; neither shell text nor a returned page proves attention.

## Alternatives, compatibility and rollout

Using the latest green row conflates order across runs and loses failures.
Using Git HEAD alone discards useful scope evidence. Extending only the
index would make a rebuild change authority. Keep tracked text authoritative
and the index disposable. Neither this decision nor installation changes
legacy standings, strict defaults or run selection.

After #432/#433, prove #435. Before wiring #436 and #437, review concrete
input contracts, compatibility with older readers and bounded costs; model
any new publication protocol with its crash points. Rehearse #438 without a
provider expansion. Specify #439's exact CLI and JSON in an addendum. Test
in two rebuilt clones with a changed last dependency, an unrelated edit,
missing source, conflicting aliases, tiny budgets and counters proving no
checker ran. Qualify with proofs, unit and quality. No release number reserved.

## Decision log

- 2026-12-15: Accepted under standing owner policy for the calculus and
  passive discovery boundary. No decision to enable cross-run credit,
  trust a claimed footprint, add a provider or change a release gate.
