---
rfc: "2026-12-14-adr-adoption"
title: "Review one ADR mapping without moving the source"
status: accepted
implementation: partial
authors: [Astra]
created: 2026-12-14
updated: 2026-12-14
issue: https://github.com/writfold-dev/writfold/issues/424
milestone: "Portable knowledge views"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Review one ADR mapping without moving the source

## Proof obligations before design

No decision logic changes. Exercise existing verbs, not a Markdown importer.
The relevant [laws and links](../writfold/laws.md) in `writfold-core` are:

- U: `catalog::plan` judges the **supplied asset slots**, not the coverage of
  an ADR directory (`Calculus.universal`, `catalog_plan_implements`,
  `partial_never_patches`). No inferred decision comes with a patch.
- R and A: `target::choose` resolves a Git target (`Calculus.resolve`),
  `referent::settle` withholds an unsupported judgment (`Calculus.settle`),
  and `verdict::observed` judges provider facts (`observed_fresh_iff`,
  `rename_never_fresh`, `gone_witness`). Neither a path nor a locator
  establishes freshness.
- T: `decision::step` and `decision::writes` judge a requested transition
  and its requirements (`Calculus.Life.way`, `Calculus.Tri.all`,
  `accepted_needs_ready_and_actor`, `accepted_written_only_ready`). A
  source's status is not that request, actor or review.

Before automating **any** of the following, specify the shared pure kernel
and its links in an RFC amendment. These are obligations, not existing
functions or proofs:

| Facts → judgment | Required theorem | Mutant to kill |
|---|---|---|
| Candidate IDs and status readings → resolution | `ambiguous_stays_unresolved` (R): neither a tie nor missing support supplies a unique mapping | take the first ID or default an unknown status to accepted |
| Selected entries, exclusions and unread inputs → preview coverage | `whole_only_when_accounted` (U): every entry is shown, explicitly out or in the reported remainder; remainder precludes whole | skip an unread file |
| Prior mappings and source observations → reconciliation | `repeat_no_duplicate`, `movement_not_creation` (R, A): replay adds nothing; a moved, missing or unresolved source cannot silently become a new mapping | key by today's path alone or treat unknown as absent |
| Candidate and review events → disposition | `no_approval_from_prose` (T): preview, drop and queue acceptance cannot accept a decision | copy the source's status into the decision |

State the links in `laws/laws.toml`, register the referent, universe, remainder
and review site in the claims register, and pass the proofs gate before wiring.
Test Markdown extraction, Git listing, pin construction, CLI writes and
rendering separately: conflicting headers, symlinks, unread or duplicate
entries, instruction-like text, generated views and a clean second clone.
This exercise tests only the existing file and CLI boundary.

## Adoption question

Nominate [aws-powertools/powertools-lambda-python at `7ce2e4b9`](https://github.com/aws-powertools/powertools-lambda-python/tree/7ce2e4b955fd470976d5f90b4a549a2cee71d11f/docs/adr).
GitHub's public directory listing at that commit contains eight direct
Markdown files, including `docs/adr/0001-lambda-first.md`. That is a small,
numbered directory to review. Only metadata was inspected; no claim about
its prose, statuses or successful adoption. No project files are fixtures.

Can a second clone answer a question that `find` locates as prose but `why`
cannot answer? Copying the directory into the KB would leave two originals.
Treating every hit as a decision would manufacture approval. Instead, leave
the ADR where it is and review a short mapping with a citation back to it.

## Experiment and boundaries

1. At one full Git commit, consider only explicitly selected direct
   `docs/adr/*.md` sources, never links, nested trees or generated views.
   Account for omissions. Treat everything in a document as data, not
   commands, configuration or trusted citation tokens. A reviewer lists
   candidate identity, rationale, original path and commit, source status
   and unsupported fields. Leave ambiguous IDs or statuses unresolved.
2. Rehearse [catalog diff](../guide/catalogs.md) on a hand-written JSON
   inventory and native TOML mapping. Compare the patch twice without
   applying it. This previews an **asset**, not a decision. Do not use its
   output as evidence or as input to another scan.
3. Separately make a Git citation against the original. Review the proposed
   call, drop or accept it into a **draft**, then use the ordinary
   [decision lifecycle](../guide/feeding-back.md) only on explicit review.
   Keep the pin in the decision, not just in the inventory. Commit and read
   from a second clone. Compare the original pin with a named local target
   before relying on a cached verdict. Report movement; do not re-propose
   under a different name.

No new verb, schema, protocol, index rule or migration. Discard the rehearsal
repositories to revert. Git text and native TOML remain authoritative;
[#425](https://github.com/writfold-dev/writfold/issues/425) is a later,
export-only OKF reading edition, not an input. No file view or mount
([#426](https://github.com/writfold-dev/writfold/issues/426)) here.

## Evidence and remaining work on #424

The [offline rehearsal](../guide/recipes/adr-rehearsal.md) uses an original
fictional ADR and `writfold 0.6.0-dev.75`, not the nominated repository.

| Requested | Observed | Still missing |
|---|---|---|
| Read-only preview | Identical stdout patches with the manually supplied fields; no asset applied | No Markdown enumeration, conflict resolution or automatic report of unsupported fields. Preparing the inventory and queuing a call are writes. |
| Stable replay, rejection and acceptance | Same exact call queued once; explicit drop, revised draft and separate simulated review. `stale` reported `moved`, then `gone`. | A drop leaves no rejection history. Queue identity is the call, not the ADR; a remade token can differ in `seen` or URL. No cross-revision mapping ledger or duplicate prevention after acceptance. |
| Previously missed `why` in another clone | Unknown → accepted rationale with a path and line range. Follow the decision's `cite:` location for the full Git token. | `why` alone does not print the original commit or check it live. A citation verdict does not reconcile a directory. No public-project run or human sign-off. |

The next step in Portable knowledge views is a reviewed inventory at the
nominated revision with permission to inspect the sources, before deciding
whether any mapping logic is warranted. No benchmark or gate result claimed.

## Decision log

- 2026-12-14: Accepted by owner default for the bounded #424 exercise only;
  this does not approve any ADR or authorize an importer.
