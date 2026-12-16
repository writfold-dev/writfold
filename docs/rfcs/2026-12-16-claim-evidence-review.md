---
rfc: "2026-12-16-claim-evidence-review"
title: "Review each assertion against the evidence in a specific draft"
status: accepted
implementation: not-started
authors:
  - codex
created: 2026-12-16
updated: 2026-12-16
issue: "https://github.com/writfold-dev/writfold/issues/442"
milestone: "Later"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Review each assertion against the evidence in a specific draft

## Proof obligations

This decision authorises a guide recipe, fixture data and tests. It changes
no Writfold decision, record, protocol, command, hook or exit status. A
reviewer's assessment stays outside the kernel, in line with
[#266](https://github.com/writfold-dev/writfold/issues/266) and
[#274](https://github.com/writfold-dev/writfold/issues/274). No Lean theorem
can establish that a model understood a sentence.

If a later use needs a product decision about coverage, require a new RFC
before wiring it. These are the minimum obligations for that decision.

| Proposed law | Property and mutant to kill |
|---|---|
| `declared_exact` | A nonempty declared set is covered exactly once per occurrence. Drop an ID and repeat another to preserve the count. |
| `binding_exact` | Each row belongs to this subject, source selection, rubric and invocation. Substitute a different draft with an identical paragraph. |
| `missing_never_current` | Missing, ambiguous or unreadable required inputs cannot establish currency. Turn a missing pin into equality. |
| `assessment_never_promotes` | No reviewer label, transport success or complete enumeration creates a passed check on the draft. Map an accepted report to approval. |

First specify a pure `writfold-core` operation over resolved subject
identities, expected and observed occurrence IDs and three-valued pin
comparisons. Its possible outputs concern binding, missing IDs and duplicates
only. Link resolution, currency and universal coverage to R, A and U in the
[calculus](../writfold/laws.md). Name the site, its unknown posture and the
printed remainder in the [claims register](../guide/assurance.md#claims-register).
Require extraction, Lean link theorems, mutant calibration and the proofs
gate before wiring. Test file resolution, hashing, UTF-8 offsets, parsing
and rendering separately. Model any new durable publication protocol and
its crash points in TLA+ first. This exercise adds none.

## Summary

Give an author a bounded set of sources. Let a second reader check specific
assertions against those sources. Keep the resulting review attached to the
exact draft it saw. Show what changed or could not be checked when someone
returns. The [host exercise](2026-12-16-grounding-in-existing-harnesses.md) compares two
ways to carry the same task. All example data below belongs to the exercise.

## Motivation

The [recorded review](../../fixtures/harness/claude-code/agent-example.transcript.txt)
found that a change exposed a setting and also changed the fallback from
5 ms to 50 ms. Its report passed binding. Its freshness check counted
**zero citation tokens**, which the example mode permits. That recording
demonstrates a useful review. It leaves open a different question. Can a
draft pass [block accounting](2026-11-27-claims-in-text.md) with a real
fresh citation even though one of two assertions is wrong?

Keep three independent questions visible. Which sources did we find?
Are those still the bytes we read? Which statements does the reader
believe they support?

## Behaviour

Given the question “Does the change preserve the 5 ms default?”, suppose
a synthetic draft starts with these exact 65 UTF-8 bytes.

> The flush deadline is configurable and the default is still 5 ms.

Append a space and a fresh `kind=code` token made with
[`kb cite make`](../guide/kb-layout.md#a-citation-token) for the current
fallback E2, in the same paragraph. Include the entire suffix in the
draft digest and identify it as citation markup. The draft mode requires
`claims.cited-fresh`, `min_citations = 1` and `claims.accounted`. Removing
the token must fail. Keep E1 as the prior version in the review input.
The reviewer sees both revisions. The caller shows the findings alongside
the actual source locations.

| Occurrence in the draft | Reviewer's finding | Basis |
|---|---|---|
| C1 `[0,34)` | Supported directly | E2 reads `FLUSH_MS` from the environment. |
| C2 `[39,64)` | Contradicted | E1 set the previous value to 5. E2 falls back to 50. |
| Remainder | Not assigned | `[34,39)` and `[64,65)` are the conjunction and full stop. |

A useful correction is “The deadline is configurable. With no override,
the fallback changes from 5 ms to 50 ms.” Present the actual citations
beside the correction. “This is safe for all callers” remains unresolved
without evidence about those callers. Editing the text creates a new
review subject. A person chooses whether to use the correction.

## Design

### 1. Ask a bounded question

Use ordinary lookups. The following command shapes assume the synthetic
KB and its decision ID. The parent handles each exit and JSON envelope.

```sh
writfold kb find "flush deadline" --limit 5 --json
writfold kb find "flush default" --limit 5 --json
writfold kb why "$DECISION" --json
```

The first author uses the ordinary citation workflow as a control. For
the second pass allow one reformulation if the first result is ambiguous,
missing or gives only a name. Follow one relevant decision or relationship
and actively look for contrary evidence. Start with at most five source
excerpts and 8 KiB of excerpt text. These are fixture budgets. Show what
was cut and the next read that would help. Never trim a claim into a
different assertion just to make it fit.

Capture the query and project, KB view, returned IDs and `matched_on`,
selection reasons, `coverage`, `answer`, `reason`, unreadable count,
omissions and any cursor. Keep the limit even if the page reports no
omissions. A limit on ranked hits can omit later tiers. Open the source
behind a hit and pick the relevant lines. A match line may contain only
one query word. A suggested name is a lead. Lack of a record establishes
nothing about the running program.

Exit 2 may carry useful [JSON](../guide/json.md). Preserve uncertainty
alongside usable rows. Surface a refusal or failed lookup separately.
Check [acceptance, evidence and disputes](../guide/validation.md#reading-an-accepted-decision)
individually. Historical `--at` results supply no historical freshness
verdict. A source dated before the change can establish the old default
without establishing today's behaviour.

### 2. Freeze the input before review

Keep one UTF-8 task outside the KB. The caller owns the expected
set. Start with one plain text part, a manually marked draft and Git-backed
sources. Do not register a new KB kind. The fields below define example
data for both host recipes, with no public serialization commitment.

| Input | What the caller preserves |
|---|---|
| Question and draft | Exact question, draft identity, part name and unmodified draft bytes with SHA-256. Use source bytes before display transformations. |
| Assertions | Local ID, part, zero-based half-open UTF-8 byte range and exact slice. The subject digest, part and range distinguish repeated text. Permit an explicit paraphrase alongside the original slice. |
| Evidence | Local ID, repository or KB identity, revision, path, blob, one-based inclusive lines, exact excerpt bytes and digest. Include the existing citation token where available and label each revision's role. |
| Selection | Search limits, material omissions, contrary sources and any gaps. Keep unselected text and unrelated records out of the prompt. |
| Instructions | Reviewed rubric, version and digest, allowed labels and output requirements. Keep expected answers outside the worker's view. |

Resolve paths only inside the permitted fixture source roots. Reject
duplicate keys, bad UTF-8 boundaries, missing parts, invalid ranges and
excerpt mismatches. Recompute digests from actual bytes. A KB trailer or
branch name alone cannot pin a source. Distinguish intentional before and
after revisions from a moving work tree. Recheck the selection if the
underlying view changes during collection.

Freeze the task bytes and compute their SHA-256. For each attempt wrap
them in a fresh input with a random 128-bit attempt ID and the task digest.
For example, use a header line with those two fields followed by a newline
and the exact task bytes. Have the worker echo both fields. The parent
keeps the mapping from this input digest to run, step, invocation, closure
and returned bytes. The same task travels to both hosts, with a different
attempt header. The prepared invocation records digests. It cannot
reconstruct missing input bytes on another clone.

### 3. Review each declared occurrence

Separate the finding from the kind of reasoning. A reader can derive a
fact from two excerpts. A reader can also infer a plausible explanation
and still lack support for presenting it as fact.

| Finding | Required explanation |
|---|---|
| `supported` | Give evidence IDs and the directly stated fact, or the short reproducible derivation and all premises. |
| `contradicted` | Cite a counterexample about the same subject and revision. |
| `conflict` | Give both incompatible accounts and the unresolved scope or authority question. |
| `insufficient` | State the missing fact and a next read. A possible inference may be recorded as tentative. |

Example body of the worker's reply for the synthetic draft. In the actual
exercise the outer object contains `attempt` and `task_sha256` copied from
the header and `body` containing this object. IDs resolve to the prepared
excerpts.

```json
{
  "reviews": [
    {"id":"C1","finding":"supported","basis":"direct","evidence":["E2"],
     "reason":"The code reads FLUSH_MS from the environment."},
    {"id":"C2","finding":"contradicted","basis":"direct","evidence":["E1","E2"],
     "reason":"The fallback changed from 5 to 50."}
  ],
  "unlisted": []
}
```

Allow `direct`, `derived`, `inferred` or `none` for the basis. Require
`direct` or `derived` for support. A missing caller study warrants
`insufficient`, even if the author believes a change is safe. Use
`unlisted` to flag additional assertion spans. Show all unassigned spans
and ask the author to amend the list when a new assertion is identified.
A conjunction or punctuation alone needs no follow-up. An empty
`unlisted` array cannot certify that every assertion was discovered.

Compare the echoed attempt and digest with the caller's original pair
before decoding the findings. Swap two otherwise valid C1/E2 replies
between the 5/5 and 5/50 cases to test this. The echo catches accidental
mix-ups. A malicious worker can copy it. The example reader checks
response shape, IDs, required evidence and any quoted bytes. Unknown
IDs, duplicates, missing rows and invented
quotes are malformed replies. Preserve the distinction between a missing
reply and a valid `insufficient` finding. A plausible but irrelevant
citation can still pass all structural checks. Compare findings with a
separately prepared answer key and let a person adjudicate disagreement.

### 4. Revisit the evidence

Display the original review, the current comparisons and the delivery
status of the report separately. Re-read the draft, source pins, selection
and rubric before showing an old judgement as applicable. Name changed
bytes. For missing inputs show what could not be established. A historical
finding stays readable. Reading it grants no new credit under
[the evidence work](2026-12-15-evidence-reuse.md).

Only a deliberately declared [step premise](../guide/run-graph.md#premises-the-records-a-step-relies-on)
pins a KB record when a step advances. Show a completed step with that
premise moved alongside a control where only an unrelated record changed.
A search, prompt inclusion and a review leave the plan alone.

## Compatibility and reversibility

Use ordinary citations, prepared invocations and report deliveries in a
disposable run. No change to `claims.accounted`, `claims.cited-fresh`,
`invocation.bound` or their defaults. Delete the scratch inputs to stop
the rehearsal. Inability to reload them leaves a historical report with
unknown applicability.

## Alternatives

One assertion per list item is an effective baseline for short drafts.
Keep it when it catches the same errors. Replacing BM25 changes discovery
without testing support. A permanent proposition store would need identity
across rewrites before we know anyone needs it. The existing observed
[model gate](../guide/gates.md#a-gate-whose-command-asks-a-model) suits
a team with a specific rubric. This exercise needs the individual
counterexamples even when the reviewer disagrees with the entire draft.

## Evidence and tests

Use the 5/50 ms example, a clean 5/5 control, a tenfold increase derived
from two numbers and an unsupported safety conclusion. Add duplicate
prose, a UTF-8 prefix, a hidden conjunct, two inconsistent decisions,
an irrelevant but fresh citation and a deliberately wrong, valid reply.
Repeat after an index rebuild and after editing each pinned input.
The oracle must expose the wrong answer even when binding succeeds.

## Rollout

In Later, [#443](https://github.com/writfold-dev/writfold/issues/443)
builds the source selection and
[#444](https://github.com/writfold-dev/writfold/issues/444) the offline
review cases. Run recipe tests and the ordinary unit and quality checks
for their implementation. Keep live models outside qualification. The
[host exercise](2026-12-16-grounding-in-existing-harnesses.md) follows.

## Unresolved questions

None for the exercise. Its results determine whether a durable interface
would save enough repeated work to justify another design.

## Decision log

- 2026-12-16. Accepted under the standing owner policy of 21 November
  for an advisory exercise only. Product decisions, model policy,
  reusable review credit and a native runner remain outside this scope.
