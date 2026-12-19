---
rfc: "2026-12-10-fetching-outside-the-binary"
title: "A sibling crawler, not a networked KB"
status: rejected
implementation: removed
authors: [fable, Astra]
created: 2026-12-10
updated: 2026-12-19
issue: https://github.com/writfold-dev/writfold/issues/409
milestone: "Crawl tool (crawl/1)"
supersedes: []
superseded_by: []
blocked_on:
  - "https://github.com/writfold-dev/writfold/issues/410"
  - "https://github.com/writfold-dev/writfold/issues/411"
---

# RFC: A sibling crawler, not a networked KB

> **Withdrawn (owner decision on #498, 18 December 2026; #539).** Crawl is not part of Writfold. Its runner, fixture and store recipe were removed from this repository; the text below is kept as history.

## Proof obligations before implementation

This decides placement and the consumer boundary, not a new `crawl/1` standard.
No kernel is wired here. Before [#412](https://github.com/writfold-dev/writfold/issues/412),
specify the agreed tables, types, link theorems, vocabulary and mutants in an
engine RFC. Put pure decisions in `crates/writfold-core`, with one shared
`proofs/Calculus` and `laws/laws.toml`. Minimum obligations:

| Inputs → decision | Required theorem | Mutation that must fail |
| --- | --- | --- |
| Policy, clock, stored metadata, validator facts → action | `reuse_only_when_fresh` for TTL reuse; `offline_never_fetches` | reverse the expiry boundary; fetch on offline miss |
| Item, scope, depth, rules → admission | `rejected_has_first_reason` | skip the first rejection |
| Frontier, priorities, remaining budget → next item or stop | `next_is_ordered`, `stop_defers_every_queued_entry` | reverse tie order; lose the popped entry |
| Required items, outcomes and remaining work → completeness | `exit_zero_iff_whole` linked to law U | treat an unavailable, unexamined or deferred item as a success |

The agreed policy must distinguish an excluded item from required work not done.
Key identity and memoization need round-trip and non-aliasing properties. If
checks remain in the protocol, specify precedence (`violation_wins`) before
claiming that profile. Parsers, canonical byte encodings, hashing, clock reads,
Git/file IO and transport stay tested by cross-language vectors, create-new
collision tests, a fixed world and a bounded local HTTP server, not by theorems.

## Placement

The [toolchain decision](2026-12-13-toolchain-monorepo.md) replaces the
**recommendation** in [#409](https://github.com/writfold-dev/writfold/issues/409).
Build the Rust CLI in this workspace at `apps/crawl` once its inputs are settled.
It will be a separate executable with its own release pin, never `writfold kb crawl`.
There is no second product repository or required companion. The KB neither
fetches nor acquires an HTTP dependency. The [asset boundary](2026-11-27-asset-boundary.md)
still holds. A future rustls adapter is exclusive to the online crawler, absent
from its offline build. Do not enable it through a shared library feature.

One implementation of a shared operation is better than two copies of it. Reuse
`writfold-domain` text tables and the `writfold-sources` span implementation
where vectors establish agreement. Don't equate an acquisition TTL with KB
freshness. Don't grant a crawler access to the KB database or another app's CLI.
The Rust version, contract version and fixture revision are distinct pins.

## What a KB reads

- Attach the store at `freshness = "pinned"`. Keep cited revisions reachable,
  preserve exact blob bytes (disable filters and line-ending conversion, verify
  after staging), and decide storage rights, redaction and retention **before**
  committing. Cite existing Git content directly, not through a fetched copy.
- A stored copy establishes what was read, not what the source says now. Cite
  **both** the copy at its Git revision and the original with explicit aging or
  a checker. The copy cannot revive a stale source (#410 W1). This is guidance
  for ordinary citations, not a new enforcement rule. No new token or store role.
- A mechanical gate binds the config via `inputs`, retains `report.json` and
  sets `unknown_exit = [2]`. Exit 2 (unavailable or budget exhausted) is unknown,
  1 and 3 fail. Exit 0 can establish acquisition completeness, not truth. Put
  content judgments in a separate gate (#410 W6). The requesters have not
  agreed to change their contract; don't silently relabel a different protocol.

## Rollout and open inputs

1. [#414](https://github.com/writfold-dev/writfold/issues/414) rehearses the
   consumer side with a stand-in. `tools/crawl-conformance/` can test the driver
   on synthetic cases. Neither is a second implementation or conformance result.
2. [#410](https://github.com/writfold-dev/writfold/issues/410) needs public,
   self-contained definitions and answers: private references and text bytes
   (B1–2), memo identity (B3), canonical JSON and URLs (B4–5), collision handling
   (B6), unexamined work, scheduling and real fetch behavior (B7–9).
3. [#411](https://github.com/writfold-dev/writfold/issues/411) needs an explicitly
   licensed, agreed, revision-pinned contract, schema, vectors, original five and
   eight missing cases, and a reference run. One authoritative source, no copied
   private text and no new repository by default. Agree stewardship with the
   other implementer before importing anything. Adapt the provisional driver to
   the authoritative suite, not the reverse.
4. Only then build the offline engine and test both implementations. [#413](https://github.com/writfold-dev/writfold/issues/413)
   adds HTTP, local-server tests and static musl assets after that. No stable
   Writfold release depends on this, and #200–202 remain separate decisions.

## Decision log

- 2026-12-10: Draft in #409 proposed separate repositories to isolate fetching,
  dependencies and releases. A single binary was ruled out by the asset boundary.
- 2026-12-13: Owner chose one toolchain repository, distinct binaries, shared
  crates and formalization. Accepted with those changes. No licence or external
  conformance agreement inferred from that decision.
