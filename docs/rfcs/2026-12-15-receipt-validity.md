---
rfc: "2026-12-15-receipt-validity"
title: "A time pin belongs to the receipt, not to the gate name"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-15
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/432"
milestone: "Receipt validity"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A time pin belongs to the receipt, not to the gate name

## Proof obligations

These are obligations, not results. In [the calculus](../../proofs/Calculus/),
compose `Tri.all`, `stand`, `deciding` and `universal false`. Today
`pin.holds` proves every **supplied** pin held. It cannot tell that a caller
omitted a required pin. `ground.of_receipt` cannot tell which timestamp a
caller used. Close both gaps before changing a reader.

- **Kernel.** In `writfold-core::pin`, `receipt_time(required: bool,
  life: Option<Lifetime<i64>>, recorded: Option<i64>, now: Option<i64>)
  -> Pin`. `required` means the definition names `ages_as`, not that the
  catalog read succeeded. `Some(Never)` is a resolved legacy lifetime;
  `None` is a failed read. Reuse `timed` and its overflow-safe expiry rule.
  Give the common gate eligibility function and `ground::of_receipt` the
  clock facts and the **individual** filing's timestamp. Derive the time pin
  inside the decision, not as an optional addition to a vector by each site.
  Keep the other `ReceiptFacts` and `Grounding` result. The symbolic gate
  reference still goes through `ground::of_gate`.
- **`time_pin_exact`, `time_missing_never_holds`, `no_age_identity`.** With
  no requirement the pin holds. With one, missing lifetime, instant or clock
  gives unreadable; complete inputs give exactly `timed`. At `seen + ttl`
  the pin holds; strictly later it ages. Mutate omission, missing-as-never,
  `>` to `≥`, and a blanket rejection. Exercise both ends of `i64`.
- **`handoff_needs_live_receipt`.** Compose the eligible ordered receipts
  with gate selection and handoff: acceptance entails, for every required
  gate, a deciding mechanical pass whose own time pin holds. Include the
  positive singleton case. Mutate the counting predicate to ignore time;
  separately remove clock collection in the adapter and require a red test.
- **`ground_receipt_exact`, `another_pass_cannot_renew`.** A cited valid
  filing grounds iff the existing five conditions and its own time pin hold.
  Quantify over the rest of the inventory: no value of aggregate standing
  makes an expired citation ground. Two unexpired passes can still leave the
  earlier one groundable. Kill borrowing the winner's age, omitting the
  cited time, requiring newest-only and accepting a failed citation.
- **Linkage.** Add plain Lean definitions with documented laws, extracted
  specifications, totality and conformance, `laws/laws.toml` links, generated
  pages, audit and both mutant sets. Keep `pin.timed`'s arithmetic spec;
  prove the link from the required clock facts to the admission decision.
  Pass `scripts/release claims` before wiring. A failed translation is not a kill.

**Tested, not proved:** parsing definitions and timestamps, assigning the
right `recorded` to each filing, clock sampling, catalog source and failures,
reading the ordered inventory and rendering. Exercise the actual entry
points, not just the helper. In the [claims register](../guide/assurance.md#claims-register)
name the referent (individual filing under a gate definition), universe
(required gates and their inventory, or the named references in one row)
and site. Keep handoff's refusal and incomplete counts and the checklist's
item diagnostics. A missing clock never authorizes either site. Distinct
policy, subject or required set can still give different final answers.

## Motivation and evidence

Two disposable repositories, the published dev.80 musl binary and unmodified
writer output reproduced both discrepancies on 15 December. The subject
contained a tracked `src/app`, a mechanical `unit` running `true` over
`src/**`, `ages_as = "probe"`, and handoff requiring only `unit`. The KB's
`probe` source used `freshness = "ttl"`, `default_ttl = "0h"` so the first
second after recording is already past the boundary.

1. [#432](https://github.com/writfold-dev/writfold/issues/432): on unchanged
   `HEAD`, `gate status` reported the pass stale (aged). `handoff check
   --policy HEAD --candidate HEAD` accepted the very same path (exit 0,
   `received=no`). This is **not** an observation that `receive` accepted
   outside evidence. The [handoff call](../../crates/writfold-kb/src/handoff/mod.rs)
   supplies no clock to [receipt pin collection](../../crates/writfold-kb/src/gate/pins.rs).
2. [#433](https://github.com/writfold-dev/writfold/issues/433): a checklist
   refused a reference to that expired receipt (3). A second pass made the
   **same old path** admissible (0, supported) until the second pass aged.
   [Grounding](../../crates/writfold-kb/src/gate/ground.rs) checks the cited
   receipt's premises but uses the gate's aggregate standing without the
   cited receipt's own time constraint.

## Behaviour and design

For equal facts use the same time predicate in ordinary judgment, handoff
and checklist grounding. Resolve lifetime from the judging KB, not a file
supplied by the subject checkout. For `receive` that means the receiver's
private KB and approved definitions. Use the judgment's explicit clock;
for a final judgment after executing commands, sample at judgment, not by
reusing an earlier command-start timestamp. Keep the original recording
instant. Use an injectable clock in tests. Do not use file times.

| Case | Required behaviour |
| --- | --- |
| Only pass aged; operator requires it | `handoff check` refuses (2), never prints a current pass |
| Expired path, fresh second pass | New `gate cover … supported PATH` refused (3), nothing written; existing row relying on it stale |
| Same facts, `gate:unit` instead of PATH | Judge the current gate; the second pass can ground it |
| Required catalog unreadable | No positive judgment from the affected receipt; retain the cause |
| No age declaration | Same judgment as before, including when the catalog is unavailable |

No receipt rewrite, new format, extra command or new clock policy. A
successfully read catalog with an undeclared kind or no lifetime still has
[the documented legacy meaning](../guide/gates.md). A new reuse contract
must not infer that a missing required capture means never expire. Wider
clock semantics stay with #45. No change to waivers, `received`, trust in
Git history or the receiver's obligation to run its own commands.

## Alternatives, compatibility and rollout

A status-only fix leaves both paths open. Requiring only the newest filing
changes the meaning of citing an individual receipt. A separate age check
in each adapter leaves the next caller able to omit it again. Instead, pin
the common eligibility decision and test the two distinct uses.

First freeze red fixtures at T, T + TTL and one tick later. Include a real
approved policy different from candidate policy, two live passes, a newer
failure, a pre-existing cover, catalog failure and a long receiver run.
After the proof gate, update all callers, the guides and assurance rows,
run unit and quality and replay the published-binary counterexamples on the
candidate. Upgrading can turn a previously accepted judgment into a refusal;
older readers can still give the original answers. No new write protocol.

## Implementation boundary

The time-aware entry points live together in
[`writfold_core::receipt`](../../crates/writfold-core/src/receipt.rs):
`receipt_time` uses `pin::timed`, `eligible` refines `gate::premise::evidence`
and `of_receipt` refines the five facts of `ground::of_receipt`. Keeping
the existing predicates as subdecisions lets the readers build unchanged
while the new composition goes through the proofs gate. `ReceiptTime` has
one recording instant, no winner index and no substitute timestamp. The
[handoff composition](../../proofs/Writfold/ReceiptHandoff.lean) takes the
adapter's ordered correspondence as a hypothesis. Picking the wrong
filing or requiring that the cited path be newest is therefore tested at
the reader, not inferred from that theorem.

The regression fixture is now
[`crates/writfold-kb/tests/receipt_validity.rs`](../../crates/writfold-kb/tests/receipt_validity.rs).
Against the unwired readers four of its five cases failed (handoff past
equality, handoff with a broken catalog, cover write and cover reread; the
newer-failure control passed); with the readers wired all pass. The status
gate (`pins::evidence`), handoff, the run-record plan gates, the record
judge and checklist grounding all take a mandatory `Clock` and call
`writfold_core::receipt::{eligible, of_receipt}`, so no site can omit the
time pin again.

## Decision log

- 2026-12-15: Isolate the time-aware composition in its own extraction
  module instead of changing the interfaces of the five-fact and premise
  predicates before their callers can migrate. No change to the rule.

- 2026-12-15: Accepted under standing owner policy. Correct existing readers
  before [cross-run discovery](2026-12-15-evidence-reuse.md). Neither
  reproduction establishes a general failure of the existing Lean proofs.

- 2026-12-18: Wired every reader to the proved entry points (#432, #433). The `Clock` is now a required argument of gate judgment (handoff and run-record plan gates used to pass none). `proofs/claims.json` is refreshed by the next claims run on `main`.
- 2026-12-22: complete. #432 and #433 were replayed on v0.6.0-dev.86 and
  closed.
