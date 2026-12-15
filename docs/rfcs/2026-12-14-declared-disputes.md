---
rfc: "2026-12-14-declared-disputes"
title: "A declared dispute stays with the decision, not the neighbour page"
status: accepted
implementation: complete
authors:
  - codex
created: 2026-12-14
updated: 2026-12-15
issue: "https://github.com/writfold-dev/writfold/issues/139"
milestone: "v0.6.0-dev.78"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A declared dispute stays with the decision, not the neighbour page

## Proof obligations first

Extract four IO-free operations in `crates/writfold-core/src/conflict.rs`.
Prove `Conflict.<function>_spec` (exact output) and `_total` (no premises)
over the translation, including arbitrary incomplete or inconsistent inputs.
Link by `Conform.conflict_<function>_implements` to plain Lean in
`Calculus/Conflict.lean`. Use the existing decision state dictionary (T),
`guard::Fact` and law U's `account::search`. This judges **whether a
dispute was declared here**, not the truth of either decision.

| Kernel | Calculus operation and law | Rust mutant faults that must break its spec |
|---|---|---|
| `live(decision::State) -> Fact` | `decisionLive`, `decision_live_exact`: Met for accepted, landing, applied, verified; Unknown for Other (includes unresolved); Unmet otherwise | count a draft, omit landing, treat unknown as dead |
| `scope(subject: Option<bool>, qualifiers: Option<bool>, unconditional: bool) -> Fact` | `disputeScope`, `dispute_scope_exact`: both comparisons present and unconditional → Met if both equal, Unmet otherwise; any gap → Unknown | accept a missing subject, mixed qualifiers, different version or unevaluated condition |
| `resolve(origin: DisputeOrigin, sourced: bool, left: Fact, right: Fact, scope: Fact) -> Finding` | `dispute`, `dispute_exact`: unsourced or unknown origin → Unknown; sourced retired → Out; otherwise any Unknown → Unknown, then any Unmet → Out; on three Met, authored → Declared, inferred → Inferred | trust no source, promote an inference, trust unknown origin, revive retired, overlook an endpoint or scope |
| `report(notices: &[Notice], cut: bool) -> Report` | `disputeReport`, `dispute_report_exact`: over every `(finding, shown)` in the scan, `found` is `search` with a Declared witness and a whole scan iff no cut and no Unknown. `partial` iff cut, any Unknown, or **any non-Out notice not shown** | forget an earlier witness, count an inference, ignore a gap or cut, drop an omitted warning |

Prove `disputeOriginOf_onto` and `findingOf_onto`; prove on the Rust translation
`declared_iff` (sourced, authored and all three Met), `witness_survives`
(a declaration anywhere means Met, even beside a cut or hidden warning),
`absence_needs_scan` (Unmet excludes a cut, Unknown and any declaration)
and `hidden_partial` (any required notice missing → partial). Calibrate a
**calculus** mutant against each law too: revive a replaced decision,
ignore conditions, promote inferred, hide a witness behind a cut. Neither
rank, age, number of sources, acceptance pin nor evidence verdict is an input.

**Not proved.** Files and Git, exact-ID lookup, source binding, projection of
comparisons, enumeration and cuts, site selection, counts, grouping and
rendering. `shown` means the corresponding notice is actually present, not
just that its endpoint fit. Lean cannot catch missing inputs, a false
`shown`, a stale index reported current, or a forged Git record. Exercise
these boundaries below before claiming the feature. No new write protocol.

## Reproduction and scope

Exercised with published Linux `writfold 0.6.0-dev.75` (`700301580e20`)
in a temporary Git KB with `inventory/assets/`. In each
`proposals/decision/<name>/proposal.md` for `batch` and `single`, put
front matter `id: decision/<name>`, `kind: decision`, `title: <name>`,
`status: accepted`, `target_source: ledger`, and a `## Why` paragraph.
Commit those plus `inventory/relationships/disputes__batch__single.json`:

```json
{"type":"disputes","from":"proposal/decision/batch","to":"proposal/decision/single","status":"explicit","applicability":""}
```

`kb index rebuild` reported two decisions, one relationship, one edge,
zero unresolved. `kb why proposal/decision/batch` showed batch alone.
`kb context proposal/decision/single` showed the incoming `via: disputes`
on batch. With `--budget-tokens 35` only single survived, `coverage=complete
shown=1 omitted=1` (counts abbreviated). No warning; both reads exited 0.
Two separate edits showed why neither the resolved graph nor its defaults
suffice: removing `status` still gave `kb status rel:disputes__batch__single`
`[explicit]`. Changing only `to` to `proposal/decision/gone` gave `edges=0`,
`unresolved=1` on rebuild and `coverage=complete` on `kb context
proposal/decision/batch`, with no neighbour or warning.

This is a **read convention for hand-authored relationship JSON**. The
existing parser accepts it; `kb record link` is for assets, not this case.
No writer, validation exemption, vocabulary change, extra index authority,
new schema or new citation. A site's asset vocabulary need not admit such a
link. Only literal `type: disputes` between canonical decision IDs in this
KB has this meaning. `disputed` on an unrelated link, refinements, mentions,
references, shared evidence and text resemblance are not declarations.
Report either direction while retaining direction and provenance. Repeated
records are separate declarations, never votes.

## Adapter contract after the proofs gate

Attach to each live `why` decision after the [#256 walk](2026-12-03-record-revisions.md)
and to a live `context` primary, not suggestions, neighbours, `find` or
lessons. Keep [#422](2026-12-14-decision-drift.md) independent. At `--at`
use only that tree, never today's files or checks.

1. Scan the inventory relationship **files**, once per answer in path order,
   before graph, `--rel`, rank or page filtering. Use a bounded indexed path
   range on `files`, not just `edges` (missing destinations disappear) nor
   `records` alone (duplicates and parse failures disappear). Dispatch by
   either endpoint to the relevant decision IDs. Skip known other relations
   and nonincident links; a malformed incident link is not a nonincident one.
   An unclassifiable file or unreadable family means a gap even if attribution
   is impossible. Do not spend W per candidate: `W = impact::work()`
   (`WRITFOLD_KB_WORK`) relationship files total with one lookahead, at most
   two endpoint file reads per examined relationship and the existing #256
   bound on chain queries. Limit each file read to 4 MiB with one byte of
   lookahead. On a limit, failed enumeration, behind index or incomplete
   snapshot set `cut`, never assume zero unseen.
2. Require a unique relationship claim at the indexed path, source bytes
   matching `files.sha256`, authored raw reference and source location, and
   unambiguous JSON with string type and endpoints. Reject duplicate keys,
   including escaped equivalents; no `serde_json::Value` last-wins proof of
   origin. Read status from **raw JSON**: `explicit` or `confirmed` →
   Authored, `inferred` → Inferred, `retired` → Retired, `disputed`, missing,
   malformed or other → Unknown. The parser's default `explicit` and fixed
   `origin=authored` alone never suffice. Pass `sourced=false` for missing or
   contradictory provenance (including a contrary written `origin`). Preserve
   original status, origin, path and line even when applicability is unknown;
   otherwise label what is missing.
3. Resolve distinct canonical `proposal/decision/…` IDs against exactly one
   decision claim each, in the same snapshot. Bind each to the Git blob of
   its whole file (#256), **not** `accepted_revision`. A missing, duplicate,
   non-decision, unreadable, self or ambiguous end supplies Other; do not
   substitute an alias or a successor. Reuse `revision::chain::walk` for a
   replaced end: an untold chain is unresolved; a told one does not transfer
   the old dispute to a new ID. Preserve #256's history routes and pins.
4. Compare trimmed nonempty `target_source` literally (subject); missing on
   either side gives `None`. Compare the tuple `project`, `target`,
   `target_revision`, `scope`, `environment` literally (qualifiers): both
   absent at a position means no qualifier there, one-sided presence or
   malformed material anywhere gives `None`, otherwise supply tuple equality.
   Treat empty front-matter slots as absent, as the decision writer leaves
   them. Do not compare the concatenation of unframed fields.
   These are opaque identifiers, not ranges or a logic of overlapping prose.
   Only absent or empty relationship `applicability` is unconditional;
   nonempty (even `all`), malformed or unsupported conditions are unresolved.
   A known different scope is out, not an assertion of agreement.
5. Put the warning **in the decision group**, with other ID and blob (or
   explicit unknown), source and line, direction, origin and result. Select
   up to five notices per decision, declarations first then unknown then
   inferred, stable within each by path. Give the kernel all findings,
   not just selected ones; mark omitted warnings not shown. Keep `found`
   separate from `partial`: an inferred diagnostic is not a declaration;
   an omitted one still costs completeness. No claim that no conflict exists
   in prose. Preserve whole-answer nonzero counts in text and JSON before
   paging (`conflicts`, `conflict_unknown`, `conflict_inferred`,
   `conflict_omitted`, `conflict_cut`). Count notices per implicated decision,
   not unique records or votes; count detail omissions separately from page
   rows. Check actual delivery after budgeting: an undelivered group cannot
   set `shown=true` for its warnings. A declared witness flags exit 2;
   partial means incomplete and exit 2. A displayed inference alone does
   neither. If the group cannot fit, explicitly signal incompleteness and
   give a bounded note with the first affected ID/source and recovery. Retry
   by exact ID with larger budget or W; for the detail bound inspect the
   named relationship files in Git, not a promise that a cursor reveals them.
   Do not suppress a warning because the other body is absent.

For the example, the planned continuation on single would read like this
(the blob stands for the exact file revision). It does not require a row
for batch or a fresh citation verdict:

```text
  conflict: declared from proposal/decision/batch blob=<git-blob> origin=authored @inventory/relationships/disputes__batch__single.json:1
```

If batch is missing, retain its ID with unknown revision and a reason;
if a scan stops before reaching this file, report incomplete coverage and
retry with `WRITFOLD_KB_WORK=200000 writfold kb why proposal/decision/single`
(for a cut at the default 100,000).

### Claims register on wiring

| Word | Referent and resolver | Universe and remainder | Site and posture |
|---|---|---|---|
| declared dispute | the two live decisions at one snapshot by canonical ID and blob; source relationship above | incident `disputes` records; unknown origin, applicability or endpoint labelled at source | `why` / primary `context`, diagnostic, never an admission or choice |
| dispute coverage | this answer's inventory scan and delivered notices | files including failures; cuts, unknown and omitted notices on trailer and recovery note | same reads, incomplete on a gap |

## Validation and rollout

First land the kernel, extraction, laws, total claims, audit and both mutant
sets. Require the integrated proofs gate **before wiring**. Then test the
example in text and JSON in both directions: exact-ID only, one body, no
fit, paging, filtered neighbours, six disputes, repeated sources, W and W+1,
a witness before a cut, broken JSON (including duplicate status), missing
status/provenance, inferred/retired/disputed, mixed and distinct scopes,
conditions, missing/duplicate endpoints, changed files and `--at`. Exercise
retry and index rebuild. Regress #256 (replacement gap, branch, cycle, told
successor, pinned old use) and combine a dispute with both #422 warnings on
one body. Update the guide and register with the actual outputs and exits.
Older readers lack the warnings. No automatic resolution, #108 admission,
second knowledge store or adoption of draft #142.

## Decision log

- 2026-12-14: Accepted under the standing owner policy for #139, following
  [dev.78 grooming](https://github.com/writfold-dev/writfold/issues/139).
  Use the exercised JSON shape and require explicit provenance; a generic
  disputed status is not a contradiction. Separate scan from display.
- 2026-12-14: Kernel phase only. Name the status projection `DisputeOrigin`
  to avoid sharing a generated discriminant with `receiver::Origin` (#362).
  `Notice.shown` records warning delivery independently of membership;
  `Report.found` never uses it. The integrated proofs gate and adapter
  acceptance checks are still required before shipping.
- 2026-12-14: The joint gate recorded 404/404 claims (`6e9db6fc`) before
  wiring. `verbs/disputes` accounts for scan and detail gaps; `emit/delivery`
  also checks actual page delivery. All 12 CLI cases in `kb_disputes.py`
  passed with #422, including a single group with design drift, a stale
  citation and a dispute. The guide's no-fit, retry and inference cases ran
  against the integrated binary. This does not admit governing lessons.
- 2026-12-15: Pre-publication review reproduced two Git boundary errors.
  A symlink whose target name contained dispute JSON was read as a file at
  `--at`; retain the tree mode and account for the path as unreadable.
  A clean CRLF checkout under `text eol=crlf` gave a different blob from
  the committed file. Hash verified live bytes with the repository-relative
  path as for #256; historical bytes never use today's path conversions.
