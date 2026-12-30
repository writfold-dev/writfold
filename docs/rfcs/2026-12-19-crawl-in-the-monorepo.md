---
rfc: "2026-12-19-crawl-in-the-monorepo"
title: "The crawler in the monorepo: one snapshot format, one citation, shared laws"
status: accepted
implementation: complete
authors: [Fable]
created: 2026-12-19
updated: 2026-12-30
issue: https://github.com/writfold-dev/writfold/issues/408
milestone: "Crawl"
supersedes:
  - "2026-12-10-fetching-outside-the-binary"
superseded_by: []
blocked_on: []
---

# RFC: The crawler in the monorepo: one snapshot format, one citation, shared laws

## Summary

The crawler is a Writfold application: `apps/writfold-crawl`, its own binary,
in this workspace. It is not a second implementation of an outside `crawl/1`
contract. It writes the snapshot format the KB already reads, with the Rust
types the KB already uses. There is no wire contract between the two, so
there is nothing to keep in sync.

What it writes is a **snapshot**: the fetched bytes and a
`writfold-snapshot/1` provenance record beside them, in the layout
`kb observe --snapshot` uses today. The KB cites a snapshot with the tokens it
has today. No new token, field, store role or schema name.

The shared code lives in `crates/writfold-sources`. The shared decisions live
in `crates/writfold-core` and are proved once in Lean.

The `writfold` binary still never opens a socket.

## Proof obligations before implementation

**Kernel:** a new module `crates/writfold-core/src/crawl.rs`. Pure, no IO, no
clock. It reuses `verdict::{Lifetime, expired}` and `store::{snapshot, pinned}`.

```rust
pub enum Action { Reuse, Fetch, Miss }        // Miss: offline, nothing usable
pub fn action(offline: bool, stored_seen: Option<i64>, life: Lifetime<i64>, now: i64) -> Action;

pub enum Held { Absent, Same, Other }         // what the path holds, against the fetched digest
pub enum Publish { Write, Keep, Conflict }
pub fn publish(held: Held) -> Publish;

pub fn seen(action: Action, stored_seen: Option<i64>, now: i64) -> Option<i64>;
pub fn exit(outcomes: &[Outcome]) -> Exit;    // Whole = 0, Incomplete = 2, Error = 3
```

**Theorems.** Laws in `proofs/Calculus/Crawl.lean`, link theorems in
`proofs/Writfold/Crawl.lean`, rows in `laws/laws.toml`.

| Law | Statement | Who relies on it | State |
| --- | --- | --- | --- |
| `Writfold.Store.snapshot_record_iff` | A snapshot is recorded exactly when the store is declared, pinned and local, the bytes match their record, and `HEAD` is anchored and holds them. | KB | proved today, reused |
| `Writfold.Store.snapshot_record_is_fresh` | The citation of a recorded snapshot reads fresh at its pin. | KB | proved today, reused |
| `Calculus.Crawl.publish_never_replaces` | `publish` writes only to an absent path. The same bytes are kept. Other bytes are a conflict and nothing is written. | both | proved (#629) |
| `Calculus.Crawl.kept_names_fetched` | An item reads `kept` only when the digest in its record is the digest of the body fetched and of the bytes at its path. | both | proved (#629) |
| `Calculus.Crawl.cite_resolves_to_fetched` | If an item reads `kept` and its snapshot is recorded, its citation reads fresh and the digest at the pin is the digest fetched. | both | proved (#629), composing the two rows above with `snapshot_record_iff` |
| `Calculus.Crawl.reuse_iff_unexpired` | A stored copy is reused exactly when a source citation with its `seen` and lifetime has not expired. It is the same `verdict::expired` (`now - seen > ttl`). | both | proved (#629) |
| `Calculus.Crawl.reuse_keeps_seen` | A reused copy reports the time it was fetched, never the run's clock. | both | proved (#629) |
| `Calculus.Crawl.offline_never_fetches` | With `offline`, `action` is never `Fetch`. | crawler | proved (#629) |
| `Calculus.Crawl.exit_zero_iff_whole` | Exit 0 exactly when every required item reads `kept` or `reused`. Linked to law U. | both (the gate reads the exit) | replaced on 30 December 2026 (#1627) by `Calculus.Crawl.derive_whole_iff` and `Calculus.Crawl.pass_iff` (#1619, #1620) |
| `Calculus.Crawl.robots_go_iff`, `robots_stop_unfetched`, `robots_stop_incomplete` | A fetch goes ahead only when robots.txt allows the path or there is none. A seed stopped by robots.txt is denied or unavailable, never kept or reused, and never makes a run whole. | crawler | added by slice 5, proved (#646) |
| `Calculus.Crawl.follow_iff`, `follow_bounded` | A redirect is followed only to a listed origin inside the hop budget, so a chain of them ends. | crawler | added by slice 5, proved (#646) |
| `Calculus.Crawl.within_iff` | A body is kept only up to the cap. | crawler | added by slice 5, proved (#646) |

"Exactly the bytes fetched" is proved over digests. That equal SHA-256
digests mean equal bytes is an assumption. It gets a row in the claims
register. It is never a Lean axiom.

**Mutants that must fail:** reverse the expiry boundary; fetch on an offline
miss; write over other bytes; report a reused copy at the run's clock; count
an unavailable or unexamined item as whole.

**Tested, not proved:**

| Part | Why not proved | Test |
| --- | --- | --- |
| Span digest (`normalize_span`) | Trimming and SHA-256 are not decisions. Both sides call one function, so agreement needs no proof. | The five span vectors |
| Citation tokens | Syntax | `format_cite` then `parse_cite_body` round trip |
| Snapshot record and layout | Syntax | Round trip; a golden file both the KB and the crawler tests read |
| URL keys | Parsing | Round-trip and refusal cases |
| File writes | IO | Create-new collision tests. The writer takes one buffer, hashes it and writes it. |
| HTTP | Transport | A bounded local server and a fixed world. No live site. |

**Referent, universe, site:** the crawler prints item outcomes about the
seeds in its config. The universe is the seed list; the remainder is
`not_examined` in `report.json`. The decision site is the crawler process.
The KB sees it only as a gate's exit and as files in a store. One claims
register row.

## What the earlier RFC got right, and what this replaces

The [earlier RFC](2026-12-10-fetching-outside-the-binary.md) separated
fetching for three reasons. All three still hold.

| Reason | Kept as |
| --- | --- |
| Trust: `writfold` reads Git text and never a network | The `writfold` dependency closure has no HTTP or TLS. A graph test checks it. |
| Effects: fetching is slow, fails and needs budgets | A separate process, run as a gate. Exit 2 means unknown. |
| A copy is not the source | The copy is cited at its pin. The source ages on its own. The copy never revives it. |

Also kept: the crawler is not a KB verb, no application depends on another,
the crawler never reads the KB or its index, and proofs come before wiring.

What this RFC replaces:

| Earlier | Now | Why |
| --- | --- | --- |
| Implement the outside `crawl/1` contract | Writfold's own tool and format | The contract was never public or licensed. Waiting on it blocked everything. |
| A second implementation, checked by shared fixtures | One implementation | Nothing to conform to |
| "Reuse by vector, not by dependency" | Reuse by dependency | One function cannot disagree with itself |
| A separate `crawl-store/1` layout | The existing snapshot layout | The KB already reads and proves it |
| An acquisition TTL with its own boundary | The citation expiry rule | One rule, one grammar. The crawler's lifetime is still its own config value. |
| Tool, contract and fixture version pins | The workspace version | One release |
| `apps/crawl`, blocked on #410 and #411 | `apps/writfold-crawl`, not blocked | |
| Exit 1 for a finding | Not used | The crawler acquires. Content checks are a separate gate. |

When this RFC is accepted, the earlier one becomes `superseded`.

## Where the crawler lives

| Piece | Place | Ring | Imports |
| --- | --- | --- | --- |
| Decisions | `crates/writfold-core/src/crawl.rs` | Kernel | none |
| Format and citations | `crates/writfold-sources` | Adapter | `writfold-domain` |
| The crawler | `apps/writfold-crawl` | Application | `writfold-core`, `writfold-domain`, `writfold-sources`, `ureq` |

The HTTP adapter is a module of the application. It uses the `ureq` pin the
workspace already has for `writfold-agent` (rustls, no new TLS stack). No
library crate names `ureq`, so no feature can pull it into `writfold`.

The crawler does not run Git and does not commit. Like `observe --snapshot`,
it writes files into the store's work tree and the user commits them.

```text
writfold-crawl run --config crawl.toml --store DIR --out DIR [--offline] [--world FILE]
```

| Exit | Meaning | As a gate |
| --- | --- | --- |
| 0 | Every seed kept or reused | `satisfied` | [x] #627 |
| 2 | Something unavailable, denied, gone or not examined | `unknown` (`unknown_exit = [2]`) | [x] #631 |
| 3 | Bad config, a conflict on write, a damaged store | `failed` | [x] #634 |

The first version fetches a declared list of seeds. It does not follow
links. `--world` supplies responses and a clock for tests.

## One shared format

The shared crate is **`writfold-sources`**. It already holds the citation
codec and the span digest, and it already depends only on `writfold-domain`.
A new module `writfold_sources::snapshot` holds the record and the layout.

**Reused where they are:**

| Type or function | Crate |
| --- | --- |
| `citations::{normalize_span, format_cite, parse_cite_body, iter_cite_tokens, CiteFields}` | `writfold-sources` |
| `LineRange`, `LineNumber`, `parse_range` | `writfold-sources` |
| `text::whitespace`, `GitObjectId` | `writfold-domain` |
| `verdict::{Lifetime, expired}`, `pin::{Pin, timed}` | `writfold-core` |
| `store::{snapshot, pinned, SnapshotFacts, AtPin, Commit}` | `writfold-core` |

**Moved from `writfold-kb` into `writfold-sources`:**

| From | What | Becomes |
| --- | --- | --- |
| `store/snapshot.rs` | `SCHEMA`, `SUFFIX`, `slug`, `layout`, `provenance`, `named` | `snapshot::{Snapshot, layout}`: one serde type with `to_bytes` and `parse`. `layout` takes plain fields, not an `Observation`. |
| `write/cite.rs` | `Fields`, `code_token`, `seen` | `citations::{CodeFields, code_token, seen}` |
| `write/span.rs` | `Lines`, `Spanned` and the step from blob bytes to a span | `citations::{Lines, Spanned, span_of}`. The Git reads stay in the KB. |
| `write/atomic.rs` | `digest` (SHA-256 hex) | `snapshot::sha256_hex` |
| `time.rs` | `ttl` (the `<N>d`, `<N>h`, `none` parser) | `citations::ttl` |

`work_tree`, `quote` and everything that touches Git or the session stay in
`writfold-kb`.

**New in `writfold-sources`:**

| Type | Purpose |
| --- | --- |
| `snapshot::Fetch` | Who obtained the bytes and how: `by`, media type, `ETag`, `Last-Modified` |
| `citations::source_token` | The source citation: `kind url seen [ttl]` |
| `snapshot::Report` | `report.json` (`writfold-crawl-report/1`): one outcome per seed, `not_examined`, counts |

### The record

One record, two writers. `observe --snapshot` writes it for bytes a person
handed over. `writfold-crawl` writes it for bytes it fetched.

```json
{
  "schema": "writfold-snapshot/1",
  "file": "body.html", "sha256": "9c41e07a…", "bytes": 18234,
  "source": "web", "locator": "https://example.org/spec/v2",
  "status": "ok", "taken": "2026-12-19T09:14:00Z",
  "by": "writfold-crawl 0.6.0",
  "fetch": { "media_type": "text/html", "etag": "\"a1\"" }
}
```

`by` and `fetch` are new optional keys. An absent `by` means handed over.
`run`, `for` and `note` stay optional and the crawler leaves them out.

### The store

```text
snapshots/<date>-<source>-<slug of locator>-<sha256[..8]>/<file>
snapshots/<date>-<source>-<slug of locator>-<sha256[..8]>/<file>.snapshot.json
```

This is today's layout. Git stores equal bodies once, so the crawler needs
no blob directory of its own. To find a stored copy the crawler reads the
records under `snapshots/`: the newest `taken` for the locator whose bytes
match its record. Nothing else is indexed.

### The citation

A claim about a page still carries the pair. Both tokens exist today.

```text
⟦cite kind=web url=https://example.org/spec/v2 seen=2026-12-19T09:14Z⟧
⟦cite kind=code repo=crawl-store rev=… path=snapshots/…/body.html L=1-1 blob=… span=… seen=… url=…⟧
```

| Token | Built by | From |
| --- | --- | --- |
| Source | `source_token` | The record's `source`, `locator` and `taken` |
| Copy | `code_token` | The committed file at the store's commit |

The crawler puts the source token in its report. The KB builds both with the
same two functions. The copy token needs a commit, so only the KB makes it.
`seen` on the source token is the record's `taken`, by `reuse_keeps_seen`.

### Rules the crawler follows

These were proposals in `tools/crawl-conformance/implementer-response.md`.
They are now this tool's rules.

- **Bytes:** store the body verbatim. Its SHA-256 names it. No text decoding.
- **URLs:** absolute `http` or `https`. Lowercase scheme and host. Drop the
  default port and the fragment. Refuse userinfo and never echo it.
- **Writes:** create-new only. `publish` decides.
- **HTTP:** 200 is a body. 304 is a reuse only for a matching conditional
  request. 401 and 403 are denied. 404 and 410 are gone. 408, 429, 5xx and
  transport errors are unavailable. Anything else, redirects included, is an
  error. No retry. An origin allowlist is required. Robots exclusions are
  honoured. The body cap is the snapshot cap, 5 MiB. Slice 5 refines
  "redirects included": a redirect is followed, at most five times, only to an
  origin the config lists (`crawl::follow`), is judged afresh at each hop and
  by robots.txt, and anything else is denied or an error.
- **Credentials:** a URL carries none, and a `Location` that does is refused,
  never echoed. The crawler sends no credentials of its own and will not
  (amended 2026-12-30 under the [crawl border RFC](2026-12-26-crawl-border.md), #1622: the earlier plan to send credentials from the environment is withdrawn).

## Fate of the existing pieces

| Piece | Fate | Reason |
| --- | --- | --- |
| The `crawl/1` contract | Dropped as a target | Never public. Writfold's format is the snapshot. |
| `tools/crawl-conformance/run.py`, `test_run.py`, `README.md` | Delete, with the `crawl-runner-tests` quality step | They drive a foreign program against a foreign layout |
| `implementer-response.md` | Delete | The answers that survive are the rules above. Git keeps the rest. |
| `span-vectors.json` | Keep. Move to `crates/writfold-sources/tests/data/`. | Regression pins for the one span function |
| `tests/crawl_spans.rs` | Keep. Rename `span_vectors.rs`. | Same |
| `fixtures/crawl/bin/crawl` | Keep as a test double. Rewrite it to emit the snapshot layout. | See open question 4 |
| `docs/guide/recipes/crawl-store.sh`, `kb_crawl_store_recipe.rs` | Keep. Reword: `writfold-crawl`, not `crawl/1`. | The gate and the pair rule are unchanged |
| "A crawl store and a crawl gate" in `stores.md` | Keep. Reword and shorten. | Same |
| `README.md`, `CONTRIBUTING.md`, `status.md`, `design.md`, `AGENTS.md` | Point at this RFC | They name the earlier one |

| Issue | Fate | Reason |
| --- | --- | --- |
| [#408](https://github.com/writfold-dev/writfold/issues/408) | Keep. Reword as the tracker for `writfold-crawl`. Drop `blocked`. | It is the request this answers. See open question 6. |
| [#410](https://github.com/writfold-dev/writfold/issues/410) | Close, not planned | There is no contract to review |
| [#411](https://github.com/writfold-dev/writfold/issues/411) | Close, not planned | No neutral home, fixtures or runner are needed |
| [#412](https://github.com/writfold-dev/writfold/issues/412) | Keep. Reword to slices 1 to 4. Drop `blocked`. | The offline engine is still the first build |
| [#413](https://github.com/writfold-dev/writfold/issues/413) | Keep. Reword to slices 5 and 6. Drop `blocked`. | HTTP and the asset still come last |
| #409, #414, #539 | Stay closed | Done, or reverted by #625 |
| Milestone "Crawl" | Keep. Rename "Crawl". | Same work, no contract |

## Slice plan

Each slice is one PR. Proofs come before any wiring.

| # | Slice | Ships | Done |
| --- | --- | --- | --- |
| 0 | Housekeeping | Accept this RFC. Mark the earlier one superseded. Delete the runner. Move the span vectors. Reword the issues, the milestone and the docs. No behaviour changes. | [x] #627 |
| 1 | Laws | `crawl.rs`, `Calculus/Crawl.lean`, the link theorems, `laws.toml` rows, the mutants. Nothing calls the kernel. | [x] #629 |
| 2 | Format | The moves above. `Snapshot`, `Fetch`, `source_token`. The KB uses them. Its output does not change. Round-trip tests and one golden record. | [x] #631 |
| 3 | Offline crawler | `apps/writfold-crawl` with seeds, `--world`, `--offline`, store writes, `report.json` and exits. A `rings.rs` row. End-to-end tests on a fixed world. | [x] #634 |
| 4 | The KB reads the record | `observe --snapshot` and `cite make` on a file with a record take source, locator and time from it and print the pair. The recipe loses its `awk`. | [x] #635, and #640 for the one TOML reader |
| 5 | HTTP | The `ureq` adapter, the allowlist, robots and caps. Tests against a local server. The closure check for `writfold`. | [x] #646, and #647 for the https tests |
| 6 | Release | A second static asset with its checksum. | [x] #651 |

Not planned: following links or sending credentials. Both are withdrawn
(amended 2026-12-30 under the [crawl border RFC](2026-12-26-crawl-border.md),
#1622): `writfold-crawl` stays a small reference writer for a flat list of
public pages, while logged-in crawls and link-following frontiers belong to a
team's own tool checked by `writfold kb snapshots check`. Revisit at the
first stable release whether to keep `writfold-crawl` as the reference writer
or remove the binary and keep `writfold-fetch`.

## Compatibility and reversibility

Old snapshot records parse into the new type: the new keys are optional. An
older `writfold` reads a crawler's record, because it reads only `schema` and
`sha256`. No token changes. Reverting slice 2 is moving files back. Reverting
the crawler is deleting one application.

## Alternatives

- **Keep `crawl/1`.** It waits on text, a licence and fixtures that have not
  come. It also keeps two layouts and two expiry rules in step for no user.
- **A `writfold kb crawl` verb.** It puts HTTP and TLS in the binary that
  must stay network-free.
- **A new format crate.** See open question 1.
- **A content-addressed `blobs/` layout.** Git already stores a body once.
  A second layout needs a second admission rule and proof.

## Open questions

| # | Question | Recommended default |
| --- | --- | --- |
| 1 | A new crate (`writfold-snapshot`), or a module of `writfold-sources`? | The module. The crate is already shared, pure and in the right ring. Split it out only if a consumer needs the record without the document codecs. | [x] #629 |
| 2 | Add `by` and `fetch` to `writfold-snapshot/1`, or bump to `/2`? | Add them. They are optional and old readers ignore them. | [x] #631 |
| 3 | Does the crawler read lifetimes from the KB's `.writfold/sources/`, or state them in its config? | In its config, in the same grammar. The crawler never reads a KB. Revisit if the two drift in practice. | [x] #634 |
| 4 | Does the recipe test run the real crawler? | No. An application's tests cannot build another application. Keep the stub as a test double and parse its record with the shared type, so it cannot drift. The real crawler has its own end-to-end test. | [x] #635, and #640 for the one TOML reader |
| 5 | One version and tag for both binaries? | Yes. `writfold-crawl` ships as a second asset of the same release. | [x] #646, and #647 for the https tests |
| 6 | What do we tell the people who asked for a `crawl/1` tool (#408)? Owner question. | Writfold ships its own crawler and does not implement `crawl/1`. Any tool's store can still be attached and cited with the recipe. | [x] #651 |

## Decision log

- 2026-12-19: Owner decided the crawler belongs in the monorepo, sharing
  crates, formats, citations and guarantees with the KB (#625 restored the
  crawl pieces). Drafted.
- 2026-12-19: Accepted with every open-question default.
- 2026-12-19: Slice 5 built. HTTP adds three decisions, proved first in
  `writfold_core::crawl`: `robots` (a forbidden path is denied, an unreadable
  `robots.txt` stops the origin as unavailable, neither is ever whole),
  `follow` (a redirect is followed only to a listed origin inside the hop
  budget) and `within` (the size cap). The `ureq` adapter, the `robots.txt`
  parser, the caps and the redirect rules are the application's and are tested
  against local servers only. The xtask graph now refuses a network client in
  any closure but the agent's and the crawler's.
- 2026-12-19: Slice 6 built: `scripts/release build` makes `writfold-crawl` as a
  second static musl asset beside `writfold`, each with its `.sha256`; `publish`
  uploads both and verifies both downloads; the dry-run tests cover it. No
  release was cut. All slices are done.
- 2026-12-30: Amended under [RFC 2026-12-26-crawl-border](2026-12-26-crawl-border.md)
  (#1622): the plans for sending credentials from the environment and for
  following links are withdrawn. `writfold-crawl` stays small as the reference
  writer of `writfold-snapshot/1` (with confirmations) and
  `writfold-crawl-report/2` over a flat list of public pages (`--seeds FILE`).
  Revisit checkpoint: at the first stable release, decide whether to keep the
  binary as the reference writer or remove it while keeping `writfold-fetch`.
