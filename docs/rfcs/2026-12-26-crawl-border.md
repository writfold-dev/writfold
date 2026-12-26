---
rfc: "2026-12-26-crawl-border"
title: "The crawl border: Writfold checks what any crawler hands in, and its own crawler stays small"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/1615"
milestone: null
supersedes: []
superseded_by: []
blocked_on:
  - "owner decision: shrink the crawler to a reference writer (this RFC is proposed, not accepted)"
---

# RFC: The crawl border

**Proposed.** Nothing here is accepted or built. It amends the
[crawler RFC](2026-12-19-crawl-in-the-monorepo.md), which stays as it is
until the owner decides. The draft laws beside this file were checked
(`2026-12-26-crawl-border/check.sh`).

## Summary

Writfold does not grow a general crawler. It owns the **border**: the files
through which any crawler, ours or one written elsewhere in another
language, hands a KB what it fetched, and one read-only verb that checks
such a hand-in against the store, so that a gate rests on what Writfold
read and not on a foreign program's exit status.

Five things are decided:

1. **The border is two formats and one check.** A snapshot record beside
   the bytes (`writfold-snapshot/1`, which exists), a report of the run
   (`writfold-crawl-report/2`, which replaces a `/1` nothing reads), and
   `writfold kb snapshots check`, which derives the verdict itself.
2. **A crawler's word can lower the verdict and never raise it.** A run
   that stopped on a budget, left part of its frontier, could not examine
   an item, or found something that must fail is never a pass, whatever
   the report claims and whatever the process exited with.
3. **A confirmation is recorded.** When a source says "unchanged" the
   store gets a record of that look. Today it gets none, and a page is
   fetched again half an hour after it was fetched (shown below).
4. **`writfold-crawl` stays, small, as the reference writer** of those
   formats over the one fetch path the harness's `web` tool needs anyway:
   a flat list of public pages. It gets no credentials, no link following,
   no extractors, no checks, no providers. The plan to send credentials
   from the environment is withdrawn.
5. **Checks are gates, seeds come from the KB, a login is the tool's own.**
   What a full crawler does beyond fetching belongs to a place that
   exists: a gate, `kb stale`, a checker, an agent's judged `web` call, or
   the team's own tool.

What does not change: the `writfold` binary opens no socket; the snapshot
layout, the citation tokens and the pair rule; every law proved today.

## Motivation

### Who feeds a KB today

| Who | How | What it leaves |
| --- | --- | --- |
| A person | `kb observe --snapshot FILE`, `cite make`, `record` | a look in the run, the bytes in a pinned store |
| An agent in the harness | the `web` tool: one page a call, each origin judged; it calls `writfold_fetch::run::Run`, the crawler's own seed step | a snapshot and a citation the model can quote |
| An agent with `run` | a command line client of its own, then `observe --snapshot` | the same as a person |
| A checker (`writfold-check-NAME`) | asked by `kb stale` whether a token still holds; brings its own configuration and credentials | a verdict, shared as a check receipt |
| A team's own crawler | a gate that keeps `report.json`, and a store attached `pinned` ([stores](../guide/stores.md#a-crawl-store-and-a-crawl-gate)) | files in a store; the gate trusts the exit status |
| `writfold-crawl` | the same gate | the same, for public pages |

### What our crawler is, counted

- `apps/writfold-crawl` is 203 lines: arguments, a world file, the report,
  the exit. The fetch path is `crates/writfold-fetch` (1,186 lines), and
  `apps/writfold-agent` uses its `config`, `net`, `run`, `url` and
  `snapshot`. Removing the binary removes none of that crate.
- It is tested: 652 lines of end-to-end tests over a fixed world and local
  servers.
- It is offered, not used. The installer takes it only with `--crawl`. The
  guide's store rehearsal runs a stand-in, not the crawler. No config of
  schema `writfold-crawl/1` exists outside this repository on the machine
  where this was written, and the binary is not installed there.
- `report.json` (`writfold-crawl-report/1`) is read by the crawler's own
  tests and by nothing else. The gate keeps the file and reads the exit.

### Field experience

Field experience adopting the crawler on an existing knowledge base: a
team tried to replace its own crawler with ours and could not. None of its
configurations had a translation. Twelve needs were named; each is placed
in [the border](#the-border-need-by-need). What carried over is telling:
with `--world`, the two tools agreed on the outcome words for a source
that is unavailable, denied, gone, fresh or expired. The part that already
is a shared format worked on the first day. The rest was never a format.

Their sources sit behind a login and are reached through access tooling
the team already runs. A header taken from the environment, which the
crawler RFC planned, would not have closed that gap.

### What was run for this RFC

Against the released `writfold-crawl` 0.6.0-dev.91.5 and `writfold`
0.6.0-dev.91.4 (the crawler's sources are unchanged on `main` but for 17
lines of `net.rs`):

1. **A confirmation is recorded nowhere.** `sh check.sh probe BIN`: a page
   with a lifetime of one hour whose bytes never change, asked at 09:00,
   15:00, 15:30 and 16:00. The report of 15:00 says `kept` and
   `seen=15:00`; the store's one record still says `taken=09:00`, because
   records are create-new and the path holds the day, not the time. So the
   run of 15:30 fetches again, half an hour into a lifetime of one hour.
   At 16:00 the source answers 304: the report says `reused` and
   `seen=09:00`, a time seven hours old, and the run exits 0. The source
   citation the report prints for a page just confirmed is expired.
2. **A foreign writer is read today.** A store in another layout
   (`blobs/ab/page`), with a hand-written record on one line, an unknown
   key in it, source `ticket` and a locator that is no URL: `kb cite make`
   prints the pair, the copy and the source at the record's time. No code
   of ours was involved in writing it.
3. **A record that names other bytes is dropped without a word.** The same
   record with a wrong digest: `cite make` prints the copy alone, exit 0,
   no note. (`observe --snapshot` refuses it.)
4. **`kb stale --offline --json` names what aged** as
   `"id": "web:https://example.org/limits"` with path and line, and not
   the token's kind and fields. A tool has to cut the ID apart.

## The border, need by need

"Ours" is Writfold's to build. "Theirs" is the tool's that needs it.
"Nobody's" should not be built.

| # | Need from the field | Whose | Why | What Writfold does about it |
| --- | --- | --- | --- | --- |
| 1 | Sources behind a login | theirs | Which broker, which token and which scope differ in every house. Ours would need an adapter per system, and in the one case we know a header from the environment would not have been enough. | The [rules for a tool that holds credentials](#a-tool-that-holds-credentials); the check refuses what breaks them. |
| 2 | Seeds that are not URLs: a KB note, a folder listing, the hits of a code search | theirs; nobody's for what Git holds | A locator is free text per kind already (shown above for `ticket`). A file Git holds is cited where it lives, at the commit read; a copy can follow no rename. | Nothing new. |
| 3 | Seeds from the KB's state (what aged, open runs, a search) and from the command line | ours for the data, theirs for the provider | Only Core knows what aged. Turning rows into a tool's seed list is a few lines of the tool. | `kb stale --json` rows carry the token's kind and fields (step 2). |
| 4 | Following links, with depth, scope and priority | theirs | A frontier and its policy are a crawler's product. In Writfold a link is followed by an agent, one judged `web` call at a time. | The report names what a run left and what its rules excluded; a run that left something is never a pass. |
| 5 | Extractors that turn a body into quoted facts and references | theirs | In a KB a quoted fact is a span citation of the kept copy (`cite make`). An extractor is a reader of the store, not part of the hand-in. | Nothing. |
| 6 | Checks, and a failing exit for a finding | the mechanism is Core's and exists; the checks are theirs | A verdict belongs to a gate, with a receipt and a scope. A crawler that also checks runs as one gate: exit 1 is `failed`. | The report carries findings; one that must fail fails the gate (`finding_never_lost`). |
| 7 | Budgets for a run, and resume | theirs; the law is ours | How much to fetch is policy. That a budget stop is not a pass is a guarantee. | `stop`, `left`, and `--after` for a continuation. |
| 8 | Outputs a gate keeps: what was looked at, what was not, problems, the next seeds, the run and its config | ours | This is the border itself. | `writfold-crawl-report/2`. |
| 9 | Lifetimes per kind; asking the source again; a pull request judged by its head | ours: a confirmation is recorded. Theirs: lifetimes in their config. Exists: a checker answers "is this still the head" | Fault 1 above is ours. The KB declares lifetimes per kind already, and `writfold-checker/1` is the place for a question only the source can answer. | `confirmed`, and a record of each confirmation. |
| 10 | Which outcomes make a run fail, pass or stay unknown, per config | theirs, bounded by ours | A tool may map its exits as it likes. It cannot map an unexamined item to a pass, because the check derives the verdict. | `claim_cannot_raise`. |
| 11 | A body too large or too sensitive, kept as a digest only | ours for the word; the ceiling is theirs | "Read, and not stored" is a fact a reader needs. Where the ceiling lies is policy. | The outcome `withheld`. |
| 12 | A config found by name; a commit step | theirs; nobody's inside a crawler | Writfold never commits a store. A wrapper of three lines does both. | Nothing. |

## Behaviour

### The snapshot record

`writfold-snapshot/1` is unchanged for whoever writes it today. Three
things are stated that the code already does, so that a second writer can
rely on them:

- **Only the record must be beside the file** (`<file>.snapshot.json`).
  The folder is the writer's: the layout under `snapshots/` is our
  writers' and is not required of a store.
- **Any JSON spelling is read.** Sorted keys and two spaces are our
  writers' habit.
- **One key is the tool's own:** `tool`, an object Writfold never reads.
  The check refuses any other unknown key, so a misspelt field is seen.

One thing is new. **A confirmation** is a second record beside the same
file, named `<file>.<time>.snapshot.json` (`<time>` as
`20261226T150000Z`). It names the same `sha256`, its own `taken`, and
`"fetch": {"confirmed": "not-modified"}` for a 304 whose validator is the
stored one, or `"same-bytes"` for a 200 whose body has the stored digest.
The first record is never touched. A reader that knows only
`<file>.snapshot.json` reads the first look: older, so never fresher than
the truth.

### The report

`report.json`, `writfold-crawl-report/2`:

```json
{
  "schema": "writfold-crawl-report/2",
  "by": "writfold-crawl 0.6.0",
  "config": "sha256:6b1f…",
  "started": "2026-12-26T09:00:00Z",
  "ended": "2026-12-26T09:00:41Z",
  "stop": "budget",
  "claimed": "incomplete",
  "outcomes": [
    { "locator": "https://example.org/spec/v2", "source": "web", "outcome": "confirmed",
      "file": "snapshots/2026-12-19-web-example-org-spec-v2-9c41e07a/body.html",
      "sha256": "9c41e07a…", "seen": "2026-12-26T09:00:12Z",
      "cite": "⟦cite kind=web url=https://example.org/spec/v2 seen=2026-12-26T09:00Z⟧" },
    { "locator": "https://example.org/dump", "source": "web", "outcome": "withheld",
      "sha256": "17aa03c2…", "bytes": 73400320, "seen": "2026-12-26T09:00:30Z",
      "reason": "over the size cap" }
  ],
  "left": [ { "locator": "https://example.org/spec/v3", "reason": "budget" } ],
  "excluded": { "scope": 12, "depth": 3 },
  "findings": [ { "check": "term", "locator": "https://example.org/spec/v2",
                  "blocking": true, "text": "names the retired endpoint" } ],
  "counts": { "confirmed": 1, "withheld": 1 }
}
```

| Key | Meaning |
| --- | --- |
| `by` | the tool and its version |
| `config` | the digest of the config bytes the run read; the gate binds the same file with `inputs` |
| `stop` | `done` (the run ended by itself), `budget`, or `cut` (a signal, a deadline) |
| `claimed` | the tool's own verdict: `whole`, `incomplete`, `violated` or `error` |
| `outcomes` | one row for each item the run took up |
| `left` | what the run knew of and did not take up: the frontier at a stop, the seeds of an offline miss. It replaces `not_examined` |
| `excluded` | how many items the tool's rules ruled out, by reason. They are not owed. Which rules is the config's business, and the receipt binds the config |
| `findings` | what the tool's own checks found. `blocking` is the tool's word, from its config, that this one must fail |
| `tool` | optional, the tool's own; never read |

| `outcome` | Means | Examined | Says a copy is stored |
| --- | --- | --- | --- |
| `kept` | fetched and stored now | yes | yes |
| `reused` | a stored copy within its lifetime; the source was not asked | yes | yes |
| `confirmed` | the source was asked and said the stored bytes are current; `seen` is the time it was asked | yes | yes |
| `withheld` | read, and not stored: over a cap, or above what the store may hold. The digest and size are the tool's word | yes | no |
| `unavailable`, `denied`, `gone` | as today | no | no |
| `not_examined` | taken up and not read: a check needed a body that is not there | no | no |
| `error` | as today | no | no |

`gone` stays not examined, as today: a source that answers "not here"
to a caller without access cannot be told from one that was removed.

### The check

```text
writfold kb snapshots check REPORT [--store NAME] [--after REPORT]
```

It reads the report and the store's work tree. No Git, no index, no
network, nothing written. For each outcome that says a copy is stored:
the file is inside the store and is a regular file; a record beside it
names the report's digest and locator, and for `kept` and `confirmed` one
of them has the report's time; the file's bytes hash to that digest. For
every outcome: the locator and the record hold nothing
[a record may never hold](#a-tool-that-holds-credentials).

```text
$ writfold kb snapshots check out/report.json --store crawl-store
item https://example.org/spec/v2 [confirmed] sound snapshots/…/body.html
item https://example.org/dump [withheld] no copy: over the size cap
left https://example.org/spec/v3 (budget)
finding term https://example.org/spec/v2 !blocking names the retired endpoint
# handin=violated claimed=incomplete stop=budget examined=2/2 left=1 excluded=15 findings=1 blocking=1 unsound=0
```

| Derived | Exit | As a gate |
| --- | --- | --- |
| `whole`, and the report claims `whole` | 0 | `satisfied` |
| `violated`: a blocking finding | 1 | `failed` |
| `incomplete`, or `whole` with another claim | 2 | `unknown` (`unknown_exit = [2]`) |
| `error`: an unsound item, an item in error, a report that does not read | 3 | `failed` |

`--after REPORT` also asks that this run took up everything the earlier
one left; if not, the hand-in is `incomplete` and the rows name the keys
that were dropped.

The gate's command is a wrapper beside the definition, as for any
[external checker](../guide/gates.md#an-external-checker-as-a-gate-built-in-v060-dev19):
it runs the crawler, then the check, and exits with the check's status.
The wrapper's bytes are in the definition digest. `cite make` gains one
note line when a record beside the file names other bytes (fault 3).

### What an existing setup can notice

A `report.json` of schema `/1` is no longer written. `writfold-crawl`
writes `/2`, says `confirmed` where it said `kept` or `reused` for bytes
the source confirmed, and writes a confirmation record. The top-level
`not_examined` list is `left`. `kb stale --json` rows of kind `cite` gain
`token`. One new verb. No change for a KB that runs no crawler.

### A tool that holds credentials

A tool that reads a source behind a login **may** read its credential
from its own configuration, the environment or a broker, send it to the
origins its config lists, and say in `by` what it is.

It **must never write**, to a record, the report, a log, an error text or
a file name:

- the credential, or anything derived from it that grants access: a
  header, a cookie, a session ID, a signed or expiring URL;
- a locator with userinfo, or one that only works with a token in it. The
  locator is the address a reader without the credential would name;
- response headers other than the three a record keeps (`media_type`,
  `etag`, `last_modified`);
- the text of a refusal from the source, which may echo the request. The
  outcome word and a status number are enough.

And it decides what may be stored **before** fetching: Git keeps every
copy, and a pinned store's history is never rewritten. A body above that
line is `withheld`.

What the check can see, it refuses: a locator with userinfo; a key in
`fetch` other than the three and `confirmed`; an unknown key outside
`tool`. What it cannot see is a secret inside a body. That stays the
tool's and the store owner's, and the guide says so.

Writfold's own two fetchers send no credential and will not.

## Proof obligations

**Kernel:** `crates/writfold-core/src/crawl.rs`, extended. Pure, no IO, no
clock.

```rust
pub fn examined(o: Outcome) -> bool;          // kept, reused, confirmed, withheld
pub fn copies(o: Outcome) -> bool;            // kept, reused, confirmed
pub fn sound(o: Outcome, named: bool, bytes: bool, bare: bool) -> bool;
pub fn derive(items: &[Item], left: usize, stop: Stop, blocking: usize) -> Verdict;
pub fn gate(derived: Verdict, claimed: Verdict) -> Gate;      // pass, unknown, fail
pub fn after(c: Contact) -> Outcome;          // none, not-modified(same), body(same)
pub fn seen_after(stored: i64, c: Contact, now: i64) -> i64;
pub fn continues(left_before: &[Key], known_now: &[Key]) -> bool;
```

`Outcome` gains `Confirmed` and `Withheld`; `worse` and `exit` count both
as whole, and `exit_zero_iff_whole` is proved again over nine outcomes.

**Theorems.** Drafted and checked in
[`Border.lean`](2026-12-26-crawl-border/Border.lean), 26 of them, with 22
ground cases. They join `proofs/Calculus/Crawl.lean`.

| Law | Statement |
| --- | --- |
| `derive_whole_iff` | A report is whole exactly when the run ended by itself, left nothing, found nothing that must fail, and every item was examined and is borne out by the store. Law U. |
| `pass_iff` | A gate passes exactly a whole report that says it is whole. |
| `stop_never_pass`, `left_never_pass`, `unexamined_never_pass` | A budget stop, a frontier left, one item not examined: never a pass. |
| `fail_iff`, `finding_never_lost`, `unsound_fails` | A gate fails exactly when an item is unsound or in error, or a finding must fail. A finding fails it whatever else the report holds or claims. |
| `copy_is_its_digest`, `laden_is_unsound` | An item that says a copy is stored is sound only when a record names the report's digest and the bytes hash to it. A locator or record that holds what it may not is unsound. |
| `derive_ignores_claim`, `claim_cannot_raise` | The crawler's word changes no verdict and raises no gate. |
| `examined_iff`, `copies_iff`, `withheld_has_no_copy`, `confirmed_is_examined` | The two tables. |
| `confirmed_iff`, `mismatch_confirms_nothing` | A copy is confirmed exactly when the source said the same bytes: a 304 for the stored validator, or a 200 with the stored digest. |
| `confirmed_seen_is_contact`, `unasked_keeps_seen`, `seen_moves_only_confirmed` | A confirmed copy reports the time the source was asked. Any other keeps the time it was fetched. |
| `resume_loses_nothing`, `whole_resume_examined_the_rest` | A continuation knows every key the first run left, and one that is whole examined them all. |

**Mutants that must fail,** 18, all killed
([`mutants.py`](2026-12-26-crawl-border/mutants.py)): a budget stop or a
frontier left passes; an unexamined or a gone item counts as examined; a
finding is dropped, hidden by a complete run, or leaves the gate owed; a
copy counts without its bytes or without its record; a laden locator is
taken; the claim raises an incomplete run, or is not read; a withheld body
says a copy; a 304 for another validator confirms; a 304 is a reuse and a
confirmed copy keeps its old time (both are **today's behaviour**); an
unasked copy reports the run's clock; a continuation that knows one of
the keys left.

**No model.** There is one actor and no protocol with a crash that is
ours: the store only ever gains files, and a report that was not written
is a gate's `unknown` today (`retain`). A TLA+ model of one process
writing files would be a slow test
([evidence by layer](../writfold/evidence-by-layer.md#where-a-proof-would-buy-little)).
A crawler's own frontier and resume are that crawler's to model.

**Tested, not proved:**

| Part | Test |
| --- | --- |
| The report's reader (strict: an unknown key is refused) | round trip; a golden file both writers' tests read; refusal cases |
| Paths: inside the store, a regular file, no symbolic link | refusal cases |
| Hashing, and reading the records beside a file | cases with one, several and no record |
| The wiring of `kb snapshots check` to `derive` | a wiring test in the sense of [#1396](https://github.com/writfold-dev/writfold/issues/1396): each fact the kernel takes is built from a store made for it |

**Referent, universe, site.** `kb snapshots check` prints words about the
items of one report. The universe is `outcomes` and `left`; the remainder
is printed as `left=` and as rows. The site is that process; a report it
cannot read is exit 3. One claims register row. The claim it does **not**
make: that the tool took up everything it should have. `excluded` is the
tool's word.

## Design

- **Where things live.** The decisions in `writfold-core::crawl`. The
  report type and the confirmation's name in
  `writfold_sources::snapshot`, beside the record. The verb in
  `writfold-kb`. `writfold-fetch::run` writes confirmations and the new
  report, so the `web` tool gets `confirmed` too.
- **Order of writes** for a confirmation: the record, create-new. The
  body is not written. A crash before it leaves the store as it was.
- **Finding the newest look.** `store::newest` already takes the record
  with the greatest `taken` whose named file matches its digest. A
  confirmation is such a record, so reuse reads it with no change.
- **The stand-in** `fixtures/crawl/bin/crawl` becomes the second writer of
  the rehearsal: another layout, the report on one line, a `tool` key. The
  recipe test then runs the border from a writer that is not ours.
- **`writfold-crawl` itself** changes in two places: it writes `/2` and
  confirmations. Its config keeps its six keys.

## What is removed

| Removed | Why |
| --- | --- |
| "When it does they come from the environment": the plan for credentials in `writfold-crawl` | need 1 |
| "Following links gets its own RFC when a real KB needs it" | need 4: it is a crawler's product or an agent's call, not this binary's |
| `writfold-crawl-report/1` and its `not_examined` list | nothing reads it; `left` says more |
| The stand-in as an imitation of our layout | it becomes a second writer |

Not removed: the binary, its release asset, the installer's `--crawl`.

## Compatibility and reversibility

No backward compatibility is owed and little is broken: `/1` reports have
no reader. An older `writfold` reads a store with confirmations, because
it reads `<file>.snapshot.json` alone. An older `writfold-crawl` reads
them too: its `newest` takes any file that ends in `.snapshot.json`.
Reverting is deleting one verb and two outcomes.

## Alternatives

- **Keep and fill everything.** Twelve needs are a product: adapters for
  each system behind a login, a frontier with admission and priority,
  extractors, a check language, providers. Each adapter is the
  maintenance of somebody else's API, and none of it can be proved beyond
  what the border already states. The team that asked is writing that
  tool, in its own language, next to its own systems.
- **Remove the crawler.** It saves 203 lines, a release asset and an
  installer flag, and keeps the whole fetch crate, which the `web` tool
  uses. It loses the only writer that runs without a model, and `--world`,
  the fixed world with which another tool was compared with ours in a
  day. A format with one reference writer and one foreign writer is
  checked; a format with none is a document.
- **Credentials from the environment, as planned.** One header for one
  origin is the easy tenth, and it is not what the field case needed.
- **Findings stay out of the report.** Cleaner: acquisition is not
  judgment. But then a tool that fetches and checks in one process can
  exit 0 over a finding and nothing sees it. A count the gate reads costs
  one field and buys `finding_never_lost`. Writfold reads `blocking` and
  nothing else of a finding.
- **A gate key that reads its retained report** (the shape of
  [#122](https://github.com/writfold-dev/writfold/issues/122)). The right
  end state for every external checker. It changes the proved gate
  kernel, so it waits for a second instance; the verb's kernel is written
  so that it can move there.
- **One body, many records, in a content-addressed layout.** It would fit
  a foreign store exactly and make confirmations free. It changes how the
  KB finds a record from a file, which today is one path. The
  confirmation record gets the same effect inside the layout that exists.

## Prior art

Each link was opened on 26 December 2026.

- **WARC** (ISO 28500; [1.1](https://iipc.github.io/warc-specifications/specifications/warc-format/warc-1.1/)).
  Its [`revisit`](https://iipc.github.io/warc-specifications/specifications/warc-format/warc-1.1/#revisit)
  record, "the revisitation of content already archived", is our
  confirmation, with the same two cases as profiles:
  `identical-payload-digest` and `server-not-modified`. Its
  `WARC-Payload-Digest` is our `sha256`, with one difference: there the
  field is optional, here a record without the digest is no record. We do
  not take the container: a store here is Git files a person can read and
  cite by line.
- **CDXJ**, the index Common Crawl publishes
  ([its index server](https://index.commoncrawl.org/); the line is
  described in [pywb's manual](https://pywb.readthedocs.io/en/latest/manual/indexing.html#cdxj-format)):
  one line per capture, a URL key and a time, then a JSON object with the
  URL, the status and a digest. `outcomes` is that line. A canonical URL
  key is where two tools disagree first, so `url::key` is written down in
  the guide (step 1).
- **in-toto and SLSA**
  ([statement](https://github.com/in-toto/attestation/blob/main/spec/v1/statement.md),
  [build provenance](https://slsa.dev/spec/v1.2/build-provenance)): a
  subject that must carry a digest and is "matched purely by digest", and
  a predicate that says who made it from what. `by`, `config` and each
  outcome's `sha256` are that shape. We take the step both give their
  verifier, which hashes the artifact itself and compares it with the
  subject ([in-toto's validation model](https://github.com/in-toto/attestation/blob/main/docs/validation.md),
  [SLSA, verifying artifacts](https://slsa.dev/spec/v1.2/verifying-artifacts)).
  We do not take the envelope or signatures, on which their trust in the
  maker rests: here Git history says who committed, and the maker's word
  is not what the verdict rests on.
- **OpenLineage** ([object model](https://openlineage.io/docs/spec/object-model),
  [run cycle](https://openlineage.io/docs/spec/run-cycle/)): a run has one
  ID and a row of events, usually `START` first and one of the terminal
  `COMPLETE`, `ABORT` or `FAIL` last. A reader can therefore see a run
  that died as a start with no terminal event; that reading is ours, the
  specification does not state it. Here the receipt plays that part: no
  retained report is `unknown`.
- **Sitemaps** ([protocol](https://www.sitemaps.org/protocol.html)) and
  **HTTP** ([RFC 9110](https://www.rfc-editor.org/rfc/rfc9110): validator
  fields in [section 8.8](https://www.rfc-editor.org/rfc/rfc9110#section-8.8),
  conditional requests in [section 13](https://www.rfc-editor.org/rfc/rfc9110#section-13),
  304 in [section 15.4.5](https://www.rfc-editor.org/rfc/rfc9110#section-15.4.5)):
  a sitemap's `lastmod` and HTTP's `ETag` and `Last-Modified` are the
  source's own word on change. A 304 counts only for the validator we
  sent (`mismatch_confirms_nothing`); the rule by which a cache picks the
  stored response a 304 speaks of is
  [RFC 9111, section 4.3.4](https://www.rfc-editor.org/rfc/rfc9111#section-4.3.4).
  `robots.txt` ([RFC 9309](https://www.rfc-editor.org/rfc/rfc9309)) is
  obeyed already.

## Evidence and tests

Run for this draft, 26 December 2026:

- `sh check.sh lean` in the proof image (Lean 4.35, one core): the draft
  checks; 18 of 18 mutants killed.
- `sh check.sh probe BIN` with the released 0.6.0-dev.91.5 binary: the
  fault of unrecorded confirmations, as printed above.
- By hand, with `writfold` 0.6.0-dev.91.4: the foreign store, the wrong
  digest, and the `stale` row.

Not run: no Rust was built or changed; no gate of the repository; no live
site.

## Rollout

Each step is one PR and safe alone. Tracker:
[#1615](https://github.com/writfold-dev/writfold/issues/1615).

| # | Step | Ships | Issue |
| --- | --- | --- | --- |
| 1 | The guide says what a second writer may rely on | the record's keys, the folder rule, `url::key`, the outcome words, the rules for credentials, which `observe` status fits which outcome. Docs and one test that reads the page's examples with the shared type. Useful to another crawler the day it merges | [#1616](https://github.com/writfold-dev/writfold/issues/1616) |
| 2 | `kb stale --json`: a `cite` row carries `token` (kind and fields) | a work list any tool can read | [#1617](https://github.com/writfold-dev/writfold/issues/1617) |
| 3 | Laws | the kernels above, `Calculus/Crawl.lean`, link theorems, `laws.toml`, the mutants. Nothing calls them | [#1619](https://github.com/writfold-dev/writfold/issues/1619) |
| 4 | Confirmations | `confirmed`, the second record, in `writfold-fetch::run`; the probe turns from a fault into a test | [#1618](https://github.com/writfold-dev/writfold/issues/1618) |
| 5 | The report | `writfold-crawl-report/2` in `writfold-sources`; `writfold-crawl` writes it; a golden file | [#1620](https://github.com/writfold-dev/writfold/issues/1620) |
| 6 | The check | `kb snapshots check`, the wrapper recipe, the stand-in as a second writer, the note in `cite make` | [#1621](https://github.com/writfold-dev/writfold/issues/1621) |
| 7 | The crawler's scope, written down | the crawler RFC amended, the guide, `status.md`, the installer's one line | [#1622](https://github.com/writfold-dev/writfold/issues/1622) |

Steps 1 and 2 need no decision from this RFC and can go first.

## Unresolved questions

| # | Question (owner) | Default |
| --- | --- | --- |
| 1 | Keep `writfold-crawl` as the reference writer, or remove it? | Keep. See "Remove the crawler" above. Look again at the first stable release: if the rehearsal with a foreign writer covers the format and no KB runs the binary as a gate, remove the binary and keep the crate. |
| 2 | Does the report carry findings? | Yes, and Writfold reads only `blocking`. |
| 3 | Is `gone` examined? | No, as today. |
| 4 | Does a `withheld` item leave a record in the store? | No. It is a row of the report, and a look (`observe --revision sha256:…`) when someone wants one in a run. A record without a file would change what every reader of a record assumes. |
| 5 | The verb's name | `kb snapshots check`. Not `kb crawl …`: the KB does not crawl. |
| 6 | A claim that disagrees with a whole report: `unknown` or `failed`? | `unknown`, as [#122](https://github.com/writfold-dev/writfold/issues/122) proposes for a report that disagrees with its exit. |

## Decision log

- 2026-12-26: Drafted from field experience adopting the crawler on an
  existing knowledge base, and from four runs against the released
  binaries. Proposed: not accepted, nothing built.
- 2026-12-26: Prior art checked against its sources. Corrected: WARC's
  payload digest is optional; Common Crawl's index is CDXJ and its server
  page does not describe the line; SLSA 1.0 is retired, so the link is
  1.2; the verifier's digest comparison is in two other pages than the
  ones linked; OpenLineage does not state that a dead run shows as a
  start without an end; HTTP validators are section 8.8 of RFC 9110, not
  section 13.
