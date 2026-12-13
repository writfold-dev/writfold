# What a second crawler would need from `crawl/1`

**Writfold implementer proposal for review, not a standard or an agreement.**
This answers the public [request (#408)](https://github.com/writfold-dev/writfold/issues/408)
and [findings (#410)](https://github.com/writfold-dev/writfold/issues/410).
We have descriptions, not an authoritative specification, schema, fixture bytes
or reference results. Nothing here was imported, sent or tested against another
implementation. The B answers below are choices to accept, amend or decline
*in the shared text*; the W answers describe our consumer, not requirements on
other KBs. The [handoff](#handoff-and-order-of-work) is still outstanding.

## Already decided here

The [placement RFC](../../docs/rfcs/2026-12-10-fetching-outside-the-binary.md)
and [toolchain RFC](../../docs/rfcs/2026-12-13-toolchain-monorepo.md) supersede
the separate-product-repository recommendation in
[#409](https://github.com/writfold-dev/writfold/issues/409). Plan for an optional
`apps/crawl` executable with its own release pin in this workspace. No fetcher
in `writfold`, KB verb, shared database or required installation. Placement
settles neither ownership of the contract nor permission to use it.

## Proposed answers to the blockers

### B1 — Make the inputs public and sufficient

Put the span recipe (B2) and **all** lifetime defaults in the text. Prefer no
implicit lifetimes: require an explicit value for each TTL-controlled kind.
Use nonnegative decimal hours or days (`0h` expires immediately, `1d` = 24h),
or explicit `none` for no expiry. Reject unknown configuration names. Use UTC
seconds from the run clock; TTL reuse requires a nonfuture observation and
`now < fetched_at + ttl`. Do not import a KB's clock or defaults.

Let `--store` alone select the local directory. If kept, `store.root` is a
logical `<alias>:<relative-directory>` copied to `store_root`, never a second
path to open. The caller maps its declared repository name to a checkout.
Keep status/tracker annotations and citation rendering out of compared bytes:
report source locator, read time, store-relative blob path, SHA-256 and cited
line range. Only **after** a Git commit can a consumer make a token (W1).
No command, hidden lookup table or tracker is required to reproduce the run.

### B2 — Separate bytes, text and spans

Hash stored bodies verbatim. For text extraction propose strict UTF-8, keep a
leading U+FEFF, split at LF (CRLF is one terminator), no extra line after a
final LF. Bare CR and U+2028 are not separators. Number lines from 1, select
inclusive ranges. Let a fact's `text` be the selected untrimmed lines joined
by LF. Invalid UTF-8 yields no text facts or spans and leaves required text
work unexamined, not a successful empty extraction.

For a **span only**, trim both ends of each selected line using exactly these
hexadecimal scalar values (inclusive ranges):

```text
0009–000D  001C–0020  0085  00A0  1680  2000–200A
2028–2029  202F       205F  3000
```

Discard empty results, join with one LF between survivors, no Unicode
normalization, encode UTF-8, take the first 16 lowercase hex digits of SHA-256.
This is [normalize_span](../../crates/writfold-sources/src/citations.rs) with
[the pinned whitespace set](../../crates/writfold-domain/src/text.rs).
The [local examples](span-vectors.json) start with lines, not bytes. The
[KB citation reader](../../crates/writfold-kb/src/write/span.rs) uses lossy
UTF-8 decoding upstream; strict refusal above is a crawler proposal, **not**
a claim of identical decoding. A short span is not a blob identity.

### B3 — Do not cache a resolved destination under a body alone

Cache only item-independent facts and raw reference occurrences (target,
edge kind, line range, exactness) in source order. Hash a B4 array of body
SHA-256, media type, extractor name, version and effective parameters as the
memo key. Restrict extraction to those inputs and body bytes. Resolve relative
links against the current item's URL and classify using the current scope at
fan-out, even on a memo hit. A mirrored page shares extraction, not children.
If the extractor needs item context, add every such input to the identity
before allowing reuse. Apply storage restrictions to memos too (W2).

### B4 — Pick one encoding, including what it refuses

Propose UTF-8 JSON without BOM, whitespace outside strings or final newline. Sort
object names recursively by Unicode scalar sequence, **not** UTF-16/JCS; keep
array order. No normalization. Reject duplicate decoded names before building
maps, lone surrogates, non-integer numbers and integers outside signed 64-bit.
Use shortest decimal (`-0` becomes `0`), lowercase `true`, `false`, `null`.
Escape quote and backslash as `\"` and `\\`; use `\b`, `\t`, `\n`, `\f`, `\r`
for those controls; all other U+0000–001F as `\u00xx` with lowercase hex.
Emit everything else literally, including `/`, U+007F and U+2028. Hash the
same bytes that are written. For config, validate parsed TOML, reject types
outside that value model, expand defaults, then encode. Pin both positive
bytes and rejection cases, including U+E000 vs U+10000 as sibling keys.

### B5 — Name only what can be fetched back

For `web` and `doc` propose `<kind>:<absolute-URL>`. Resolve relatives per
RFC 3986. Keep HTTP vs HTTPS, lowercase scheme and ASCII DNS host, omit only
the scheme's default port, keep other ports in decimal, make empty path `/`.
Reject non-ASCII hosts until an IDNA profile is pinned. Reject malformed
percent escapes; decode unreserved bytes, uppercase remaining escapes (`%2f`
becomes `%2F`, never `/`), remove dot segments, preserve path case and repeated
slashes. Drop fragments. **Reject query-bearing targets** in this narrow
profile rather than dropping a query and fetching another page. Reject
userinfo before recording any target, including raw memo entries and errors;
never echo it. Withhold bodies or derivatives that would leak credentials.
Invalid seeds are configuration errors; required references that cannot
resolve stay visible by parent and position (B7).

Fetch from the URL in the key, not a reconstructed HTTPS guess. Defer forge,
tracker and Git locators until provider-specific round trips cover nested
groups, immutable revisions vs slash-containing refs, repository/file paths
and case-sensitive ticket IDs. Never silently uppercase or discard a revision.

### B6 — Make equality a byte check

Propose full SHA-256 names for bodies, run reports and snapshot records; hash
the entire canonical record including validators and fetcher, not just the
body or clock. Keep a fixed-width UTC timestamp prefix for snapshots per key.
Derive the run name externally from the report bytes (no self-hash). Always
write acquired snapshots subject to storage policy; a separate opt-in archives
the report in the store. Publish complete files create-new: identical bytes
at an existing name are a no-op; different bytes are a hard error (3), never
replace or silently merge. Include memos in this rule. Choose the greatest
snapshot filename, digest breaking same-second ties; this is a deterministic
choice, not proof of chronology. Do not reuse a future-dated winner.

### B7 — Account for required work separately from acquisition

Treat seeds and admitted children as required, including their configured
extraction and checks. Propose one acquisition outcome per processed key plus
`not_examined` entries `(key, required operation, reason)` in processing order
and a count. Reuse can still leave extraction incomplete. A digest-only
record can support extraction only with a matching memo; it cannot support a
body check. Refetch if permitted and needed, otherwise record the gap. Record
unresolved required edges by parent and occurrence, exclusions with reasons,
and pending work as a frontier. Never turn a missing world entry into a 404:
it is an invalid test input (3); simulate a 404 explicitly.

Proposed exit order: invalid input or integrity error **3**; if checks remain,
a failing finding **1** even with gaps; any required `gone`, denied, unavailable,
fetch error, unresolved, unexamined or deferred work **2**; only complete work
**0**. A policy exclusion is not a missing required item. Do not let a config
waive missing required sources. Keep the gaps even when exit 1 wins (W6).

### B8 — Select, charge and commit one item at a time

Propose serial execution; reject concurrency other than 1. Process highest
priority first, then ascending canonical key bytes. Admit seeds at depth 0;
first admission fixes parent and depth, not shortest path. Inspect edges in
source order; record the first exclusion **per occurrence** (no matching rule,
out of scope, depth, duplicate, external limit, in that proposed order).
Do not suppress a later admissible occurrence. Use URL origin (scheme, host,
effective port) as the system for interval and timeout settings. Count each
new child admitted across origins from its parent once against `max_external`.

Count each processed key once toward `max_items`, including reuse. Charge
one fetch attempt even on failure or conditional match, zero body bytes on
304, actual body bytes read otherwise. Limit reads to the smaller of remaining
transfer budget and the per-response cap, independent of storage limits.
Never treat a truncated response as complete. Check applicable budgets before
dispatch; at a stop preserve the next item and the entire ordered queue, no
`seq` for unstarted items. Assign consecutive sequence numbers starting at 1
on commit. For resume, bind the original config digest and contract version;
restore frontier, admissions, prior outcomes and next sequence number with
fresh per-invocation budgets. Refuse mismatched state rather than reseeding.

### B9 — Separate offline coverage from real acquisition

For the first offline profile propose explicit seeds, a fixed clock and
scripted responses, no network fallback. Select extractors by declared media
type as well as kind. Pin Markdown behavior with examples for mixed fence
markers, inline and indented code, parentheses and reference links. HTML is
not Markdown; without an agreed extractor, required HTML work is unexamined.
No implied support for forge APIs, tracker adapters or seed providers.

For a later HTTP profile propose 200 = body, 304 = reuse only with a matching
conditional request and usable stored representation, 401/403 = denied,
404/410 = gone, 408/429/5xx and transport failures = unavailable, other
responses (including redirects or an unusable 304) = error. On network loss
return 2 with the remaining frontier (subject to B7 precedence). No automatic
redirects or retry; never forward credentials. Require an explicit origin
allowlist, honor robots exclusions, and don't proceed if permission cannot
be determined. Specify robots requests, timeouts, rate limits, encoding and
cap accounting in the online profile before implementing it. Credentials
belong outside config, reports and stores. Test against a bounded local
server, not live sites.

## Writfold consumer boundaries

These follow the [store and gate recipe](../../docs/guide/stores.md#a-crawl-store-and-a-crawl-gate),
which exercises a stand-in, not this proposal.

- **W1 — Evidence pair.** Cite the original with actual read time and explicit
  aging or a checker, and the copy at its pin. The copy cannot refresh the
  original. This is author guidance, not a new check on ordinary tokens.
  `writfold kb cite make <alias> <blob-path> <first>-<last>` renders the
  [code citation](../../docs/guide/kb-layout.md) in [this order](../../crates/writfold-kb/src/write/cite.rs):
  `kind=code repo rev path L blob span [sym] seen [ttl] url [dirty]` (brackets
  mark optional fields). `blob` is a Git object ID, not the body SHA-256.
- **W2 — Retention.** Attach as `pinned`; keep each cited commit reachable
  from a branch or tag, no history rewrite. Before acquisition decide rights,
  sensitivity, redaction, growth and retention for bodies **and derivatives**.
  If durable retention is forbidden, don't put the material into Git.
- **W3 — Bytes.** Disable conversions and filters (`* -text -filter`) before
  staging. Verify the staged and committed bytes against the body SHA-256.
- **W4 — Independent clocks.** No built-in KB kind TTL. A TTL citation expires
  when `now - seen > ttl` (minute-resolution `seen`), not at equality as in B1.
  Cache hits do not reset `seen`.
- **W5 — Git first.** Cite existing files, KB records and PR code at the source
  commit, not a ref-less copy. Discussion or tracker data is a separate source.
- **W6 — Acquisition is not a verdict.** Prefer moving even `term` to a content
  gate; 0 then means complete, 2 unknown, 3 error. This would change the
  requested profile: do not drop its exit-1 case by fiat. If checks stay, pin
  the eligible text media, severity threshold and B7 precedence. The KB gate
  binds config via `inputs`, retains `report.json`, sets `unknown_exit = [2]`
  and treats 1 and 3 as failures. A missing report cannot establish a pass.

## Handoff and order of work

1. **Contract authors and reviewers — [#410](https://github.com/writfold-dev/writfold/issues/410).**
   The review still needs to be sent. Record a disposition for every B and W
   item, including alternatives and reasons for declines. Link the answers and
   versioned, self-contained text. Resolve the freshness/validator tables per
   provider, report fields, CLI including resume, and exact ordered admission
   and charging rules. Point the exit cross-reference at exits, not citations.
2. **Both maintainers — [#411](https://github.com/writfold-dev/writfold/issues/411).**
   Agree one authoritative location with neutral stewardship and a change
   process, not two reviewed copies. No new repository assumed. Before import
   require explicit redistribution terms for text, the JSON Schema for parsed
   TOML, vectors, fixtures and runner; a clean tag and immutable commit pin;
   and a [suite manifest](../../fixtures/guard-conformance/writfold/SUITE.json)
   with name, source, revision, licence, import/conversion history and count.
   Deliver config, fixed world, initial store and exact expectations for each
   case below plus JSON, URL round-trip/refusal and span byte vectors.
   A contract change bumps its version and requires both
   implementations to rerun. Adapt the driver to that suite, not vice versa.
3. **Reference maintainer.** Supply a reproducible clean-checkout run of the
   unchanged reference through the shared runner at that pin: executable
   version, command, exact exits, reports and final store trees for every case.
   Demonstrate that wrong implementations fail the affected cases by name.
   Today's runner cannot drive multi-step resume or exit-only cases, enforce
   isolation or establish provenance. Its tests are not this evidence.
4. **Writfold only after those inputs — [#412](https://github.com/writfold-dev/writfold/issues/412).**
   Write the engine RFC with laws, link theorems and mutants first; prove
   decisions before wiring. Test parsers, encoding and IO separately. Run the
   agreed suite byte-for-byte with the network adapter absent. Only then
   [#413](https://github.com/writfold-dev/writfold/issues/413): agree HTTP rules,
   isolate rustls, review dependencies, test local responses and outages, and
   rerun the suite on the static x86-64 Linux musl release candidate. Keep
   tool version, contract version and fixture revision distinct in `--version`
   and release evidence; supply checksum and downstream pin verification.

### Fixture gaps to close, not cases supplied here

Obtain the **five described originals** unchanged: fan-out, exhausted budget,
fresh reuse, unavailable source, term finding. If checks move, version the
change and identify where the original finding case still runs. For each of
the **eight missing groups** request complete inputs and expected bytes;
these distinguishing assertions are proposals, not known reference outputs.

| Group | What should distinguish a correct result |
| --- | --- |
| Revalidate | Match vs changed or absent validators; conditional request charged; no invented body on 304. |
| Offline | Hit vs stale or absent snapshot; no fetch even on a miss. |
| Digest-only stub | No stored body; distinguish a usable memo from an unexamined body operation. |
| Extractor bump | Same bytes, new version or parameters; invalidate memo, re-extract or report missing bytes. |
| `--resume` | Stop with tied priorities, continue without loss or repetition; reject changed config. |
| `no-rule` and `max_external` | First reason for each edge, limit at and beyond equality, duplicates from two parents. |
| Unresolved references | Preserve parent and position, distinguish required gaps from exclusions. |
| Exit 3 | Unknown config key or malformed world; specify error output and untouched store. |

Also request adversarial pairs for mirrors and changed scope, TTL equality,
invalid UTF-8, same-second writes and conflicting existing bytes, all-gone
vs omitted world entry, transfer cut-off and a finding with missing work.
These catch mistakes a happy-path report comparison cannot rule out.
