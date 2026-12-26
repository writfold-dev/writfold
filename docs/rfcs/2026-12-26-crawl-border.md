---
rfc: "2026-12-26-crawl-border"
title: "The crawl border: Writfold checks what any crawler hands in, and its own crawler stays small"
status: accepted
implementation: in-progress
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: "https://github.com/writfold-dev/writfold/issues/1615"
milestone: "v0.6.0-dev.91.9"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The crawl border

Accepted on 26 December 2026 under the owner's standing approval, with
the owner questions at their defaults. Step 2 is built (#1617, pull
request #1629); nothing else is. It amends the
[crawler RFC](2026-12-19-crawl-in-the-monorepo.md). The draft laws beside
this file were checked, and the recipe's gate was run
(`2026-12-26-crawl-border/check.sh`).

## Summary

Writfold does not grow a general crawler. It owns the **border**: the files
through which any crawler, ours or one written elsewhere in another
language, hands a KB what it fetched, and one verb that checks such a
hand-in against a list the gate owes and against the committed store, so
that a gate rests on what Writfold read and not on a foreign program's
word.

Five things are decided:

1. **The border is a list, two formats and one check.** A list of the keys
   a gate owes, which the gate binds and the check reads itself; a
   snapshot record beside the bytes (`writfold-snapshot/1`, which exists);
   a report of the run (`writfold-crawl-report/2`, which replaces a `/1`
   nothing reads); and `writfold kb snapshots check`, which derives the
   verdict.
2. **What the tool says can lower the verdict and never raise it past
   what the list and the store bear out.** Every owed key needs one row
   that was examined, whose copy is committed, is what its digest says and
   is within the KB's own lifetime at the check's clock. No list, or an
   empty one, is never whole. [What stays the tool's own
   word](#what-stays-the-tools-own-word) is named.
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
| 4 | Following links, with depth, scope and priority | theirs | A frontier and its policy are a crawler's product. In Writfold a link is followed by an agent, one judged `web` call at a time. | The report says what a run left; a run that left something is never a pass. What lies beyond the owed list stays the tool's word. |
| 5 | Extractors that turn a body into quoted facts and references | theirs | In a KB a quoted fact is a span citation of the kept copy (`cite make`). An extractor is a reader of the store, not part of the hand-in. | Nothing. |
| 6 | Checks, and a failing exit for a finding | the mechanism is Core's and exists; the checks are theirs | A verdict belongs to a gate, with a receipt and a scope. A crawler that also checks writes its findings into the report, and the gate reads them there. | The report carries findings; one that must fail fails the gate (`finding_never_lost`). |
| 7 | Budgets for a run, and resume | theirs; the law is ours | How much to fetch is policy. That a budget stop is not a pass is a guarantee. | `stop` and `left`. A stopped run is `unknown`; the way on is a new run over the same list, which reuses what is fresh. |
| 8 | Outputs a gate keeps: what was looked at, what was not, problems, the next seeds, the run and its config | ours | This is the border itself. | `writfold-crawl-report/2`, and the small file the check writes for the receipt. |
| 9 | Lifetimes per kind; asking the source again; a pull request judged by its head | ours: a confirmation is recorded. Theirs: lifetimes in their config. Exists: a checker answers "is this still the head" | Fault 1 above is ours. The KB declares lifetimes per kind already, and `writfold-checker/1` is the place for a question only the source can answer. | `confirmed`, and a record of each confirmation. |
| 10 | Which outcomes make a run fail, pass or stay unknown, per config | theirs, bounded by ours | A tool may map its exits as it likes. It cannot map an unexamined item to a pass, because the check derives the verdict from the list and the store. | `derive_whole_iff`, `claim_cannot_raise`. |
| 11 | A body too large or too sensitive, kept as a digest only | ours for the word; the ceiling is theirs | Read, and not stored, is a fact a reader needs. Where the ceiling lies is policy, and whether such an item may pass is the gate's. | The outcome `withheld`, which passes only with `--allow-withheld`. |
| 12 | A config found by name; a commit step | theirs; nobody's inside a crawler | Writfold never commits a store. Crawl, commit and push are the team's steps before the gate; a script of three lines does them. | Nothing. |

## Behaviour

### The owed list

A gate about a crawl owes a list of keys. It is a file beside the gate's
definition, bound with `inputs`, one key a line: the source kind, a
space, the locator.

```text
web https://example.org/spec/v2
ticket TCK-12
```

A key is the pair, compared byte for byte. Neither part holds whitespace.
A locator that is a URL is written as `writfold_fetch::url::key` writes
it: lower-case scheme and host, no default port, no fragment, no
userinfo. The rule is part of the format and not only of the guide.

The list is the operator's, or is made from `kb stale --json` (step 2).
The check reads it; the crawler may read the same file. A crawler with a
frontier takes it as its seeds, and whatever it finds beyond them is not
owed.

### The snapshot record

`writfold-snapshot/1` is unchanged for whoever writes it today. What a
second writer may rely on, and what the check requires:

- **Only the record must be beside the file** (`<file>.snapshot.json`).
  The folder is the writer's: the layout under `snapshots/` is our
  writers' and is not required of a store.
- **The record's `file` key is the bare name of the file it sits beside.**
  Our readers join it to the record's folder, so a path in it is refused.
- **`taken` is not after the reader's clock.** A record from the future is
  not used ([#1625](https://github.com/writfold-dev/writfold/issues/1625)
  has both rules for today's readers).
- **Any JSON spelling is read.** Sorted keys and two spaces are our
  writers' habit.
- **One key is the tool's own:** `tool`, an object Writfold never reads.
  The check refuses any other unknown key, so a misspelt field is seen.
  The rules for credentials cover `tool` too.

One thing is new. **A confirmation** is a second record beside the same
file, named `<file>.<time>.snapshot.json`, where `<time>` is its own
`taken` written as `20261226T150000Z`. It names the same `file` and
`sha256`. Its `fetch` repeats the validators (`etag`, `last_modified`,
`media_type`), so that the next run has one to send, and adds
`"confirmed": "not-modified"` for a 304 whose validator is the stored
one, or `"same-bytes"` for a 200 whose body has the stored digest. The
first record is never touched.

`kb cite make` and `observe --snapshot` read the newest committed record
that names the committed bytes, so the KB's own citation of a confirmed
page carries the time of the confirmation.

### The report

`writfold-crawl-report/2`. The crawler writes it into the store, as a
file of its own, create-new, in one folder of reports, and it is
committed with the copies.

**Its name is fixed for every tool:** it begins with the report's own
`started`, written as `20261226T090000Z`, then `.json` or `-` and
anything (ours: `<started>-<8 hex of the config digest>.json`). So the
name that sorts last is the run that started last, whoever wrote it.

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
    { "source": "web", "locator": "https://example.org/spec/v2", "outcome": "confirmed",
      "file": "snapshots/2026-12-19-web-example-org-spec-v2-9c41e07a/body.html",
      "sha256": "9c41e07a…", "seen": "2026-12-26T09:00:12Z" },
    { "source": "web", "locator": "https://example.org/dump", "outcome": "withheld",
      "sha256": "17aa03c2…", "seen": "2026-12-26T09:00:30Z", "reason": "over the size cap" }
  ],
  "left": [ { "source": "web", "locator": "https://example.org/spec/v3", "reason": "budget" } ],
  "findings": [ { "check": "term", "source": "web", "locator": "https://example.org/spec/v2",
                  "blocking": true, "text": "names the retired endpoint" } ]
}
```

| Key | Meaning |
| --- | --- |
| `by` | the tool and its version |
| `config` | the digest of the config bytes the run read |
| `started`, `ended` | the run's own clock |
| `stop` | `done` (the run ended by itself), `budget`, or `cut` (a signal, a deadline) |
| `claimed` | the tool's own verdict: `whole`, `incomplete`, `gone`, `violated` or `error` |
| `outcomes` | one row for each key the run took up; at most one row a key |
| `file` | the copy's path, relative to the folder the check is told (`--in`) |
| `left` | keys the run knew of and did not take up: the frontier at a stop, the seeds of an offline miss |
| `findings` | what the tool's own checks found. `blocking` is the tool's word that this one must fail |
| `tool` | optional, the tool's own; never read. Counts, sizes and what its rules excluded go here |

Not in the format: a citation (the check derives the source token from
the record, with `source_token`), counts (they can be counted), a body's
size, and what the tool's rules excluded (the check cannot use it).

| `outcome` | Means | Examined | Says a copy is stored |
| --- | --- | --- | --- |
| `kept` | fetched and stored in this run | yes | yes |
| `reused` | a stored copy; the source was not asked. `seen` is that copy's time | yes | yes |
| `confirmed` | the source was asked and said the stored bytes are current; `seen` is the time it was asked | yes | yes |
| `withheld` | read, and not stored: over a cap, or above what the store may hold. The digest is the tool's word | yes, where the gate allows it | no |
| `unavailable`, `denied` | as today | no | no |
| `gone` | the source said it is not there | no; it fails | no |
| `not_examined` | taken up and not read | no | no |
| `error` | as today | no | no |

**A resumed run** writes one report over the whole list. What its earlier
part stored is a `reused` row, read from the store like any other. There
is no report that continues another.

### The check

```text
writfold kb snapshots check --store NAME [--rev REV] --report PATH | --report-newest FOLDER --owed FILE
                            [--in FOLDER] [--allow-withheld] [--out FILE]
```

It reads **committed bytes** of the attached store at one revision
(`--rev`, else the store's target as a gate's `repo:` scope reads it),
with the reader `cite make` uses. It never reads the store's work tree,
so a file that is not committed, a symbolic link and a path out of the
tree are not questions. It reads the owed list, the KB's kind
declarations and the clock. It opens no network and writes one file,
`--out`.

For the report: it reads at `PATH` in the store at that revision; no
unknown key outside `tool`; no key with two rows.

For each row that says a copy is stored:

- the path under `--in` is a regular file at the revision;
- a committed record beside it names the row's digest and key, and its
  `file` is that file's bare name;
- the file's bytes hash to the digest;
- times: `kept` and `confirmed` have a record whose `taken` is the row's
  `seen`, with `started ≤ seen ≤ ended`; a `reused` row's `seen` is the
  `taken` of a record; no `taken` used is after the check's clock; a
  confirmation's name holds its `taken`;
- the copy is within the lifetime the KB declares for the row's source
  kind (`.writfold/sources/KIND.toml`), from `seen` to the check's clock,
  by the proved `unexpired`. A kind with no lifetime never ages, as for
  any citation.

For every row: the locator and the record hold nothing
[a record may never hold](#a-tool-that-holds-credentials).

```text
$ writfold kb snapshots check --store crawl-store --report crawl/reports/20261226T090000Z-6b1f03aa.json \
    --owed .writfold/gates/crawl.owed --in crawl --out "$artifacts/check.json"
item web https://example.org/spec/v2 [confirmed] sound, fresh until 2026-12-27T09:00Z ⟦cite kind=web url=https://example.org/spec/v2 seen=2026-12-26T09:00Z⟧
item web https://example.org/dump [withheld] not allowed here: over the size cap
owed ticket TCK-12 has no row
left web https://example.org/spec/v3 (budget)
finding term web https://example.org/spec/v2 !blocking names the retired endpoint
# handin=violated claimed=incomplete stop=budget owed=3 answered=1 left=1 findings=1 blocking=1 withheld=1 unsound=0 gone=0 store=crawl-store@4be03f7897b6
```

| Derived | Exit | As a gate |
| --- | --- | --- |
| `whole`, and the report claims `whole` | 0 | `satisfied` |
| `violated`: a blocking finding. `gone`: a source said the item is not there | 1 | `failed` |
| `incomplete`, or `whole` with another claim | 2 | `unknown` (`unknown_exit = [2]`) |
| `error`: an unsound row, a row in error, two rows for a key, a report that does not read | 3 | `failed` |

A `gone` row names the step: `next: drop it from the list, or change what
cites it`. It fails and is not owed again, because a second run changes
nothing.

`--out` is `check.json` (`writfold-crawl-check/1`): the store and
revision, the report's path and SHA-256, the owed list's SHA-256, and the
trailer's fields. It is a few hundred bytes whatever the size of the run,
so `retain`'s limit of 1 MiB never decides a gate. The report stays in
the store.

**The gate is the check alone.** Its command reads the pinned revision,
writes `check.json` and nothing in the store, and opens no network.
Crawl, commit and push are the team's own steps **before** the gate; the
report is in the store, so nothing is lost between them.

```toml
argv = ["writfold", "kb", "snapshots", "check", "--store", "crawl-store", "--report-newest", "crawl/reports",
        "--owed", "{gate}/crawl.owed", "--in", "crawl", "--out", "{artifacts}/check.json"]
scope = [".writfold/stores/crawl-store.toml", "repo:crawl-store/crawl/**"]
inputs = ["crawl.owed"]
retain = ["check.json"]
unknown_exit = [2]
ages_as = "crawl"
```

`--report-newest FOLDER` takes the report whose name sorts last in that
folder at the revision, in place of `--report PATH`, since a gate's
`argv` is fixed. It refuses a folder that holds a name of another form.
With either flag, a report whose `started` is not the time its name
begins with is refused. Both are exit 3 (`mistitled_fails`).

Why the crawl is not in the gate: `gate run` reads the scope before and
after the command, and a run whose subject moved is `unknown`. A command
that commits to the store moves the scope while it runs, so a gate that
crawls can never be `satisfied` by a run that fetched anything, a
confirmation record included. With the check alone, the receipt binds
exactly the bytes the check read, in one run. This was run
(`sh check.sh gate`, a stand-in for the verb on the released `writfold`):
the check alone is `satisfied` in one run; a crawl and a commit inside
the gate is `unknown`; the receipt is `stale` once the store's files
move, and the check alone is `satisfied` again.

A `repo:` scope is read at the store's `origin/HEAD`, else `HEAD`, and
so is the check's default revision: push before the gate where the store
has a remote. `ages_as` lets a pass about outside state age.

### What stays the tool's own word

The check reads the list, the committed store, the KB's lifetimes and
the clock. These it takes as said:

- **The frontier beyond the list.** Rows for keys nobody owed, `left` and
  `stop` say what the tool found and how far it got. What it reports can
  only lower the verdict. What it leaves out raises it: a tool that
  follows links and reports fewer of them than it saw is not caught.
- **Findings.** That a check ran, what it found and whether it is
  `blocking`. A tool that drops a finding is not caught; one it reports
  as blocking fails the gate.
- **`withheld`.** The digest of a body that was not stored. It passes
  only where the gate says `--allow-withheld`.
- **The tool's clock.** `started`, `ended` and each `seen` are read from
  the tool's machine. The check holds them to each other, to the report's
  name and to the records, and takes none that is after its own clock; it
  cannot tell a clock that ran slow.
- **`claimed`.** Needed for a pass, and never enough for one.

The claim Writfold makes is about the owed list and nothing wider.

### What an existing setup can notice

A `report.json` of schema `/1` is no longer written. `writfold-crawl`
writes `/2` into the store, says `confirmed` where it said `kept` or
`reused` for bytes the source confirmed, and writes a confirmation
record. A run with a `gone` seed exits 1 where it exited 2. `kb cite
make` prints the newest look's time. `kb stale --json` rows of kind
`cite` gain `token`. One new verb. No change for a KB that runs no
crawler.

### A tool that holds credentials

A tool that reads a source behind a login **may** read its credential
from its own configuration, the environment or a broker, send it to the
origins its config lists, and say in `by` what it is.

It **must never write**, to a record, the report (its `tool` object
included), a log, an error text or a file name:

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
`tool`. What it cannot see is a secret inside a body or inside `tool`.
That stays the tool's and the store owner's, and the guide says so.

Writfold's own two fetchers send no credential and will not.

## Proof obligations

**Kernel:** `crates/writfold-core/src/crawl.rs`, extended. Pure, no IO, no
clock: the site reads the clock and hands in `fresh` and `dated`.

```rust
pub fn examined(o: Outcome) -> bool;          // kept, reused, confirmed, withheld
pub fn copies(o: Outcome) -> bool;            // kept, reused, confirmed
pub fn sound(i: &Item) -> bool;               // bare, and a copy named, hashed and dated
pub fn counts(may_withhold: bool, i: &Item) -> bool;
pub fn derive(owed: &[Key], may_withhold: bool, items: &[Item], left: usize, stop: Stop, blocking: usize, titled: bool) -> Verdict;
pub fn gate(derived: Verdict, claimed: Verdict) -> Gate;      // pass, unknown, fail
pub fn after(c: Contact) -> Outcome;          // none, not-modified(same), body(same)
pub fn seen_after(stored: i64, c: Contact, now: i64) -> i64;  // the old copy's time
pub fn row_seen(stored: i64, c: Contact, now: i64) -> Option<i64>;  // the row's time
```

`Outcome` gains `Confirmed` and `Withheld`. `worse` and `exit` get a case
for each (`Confirmed` as `Kept`, `Withheld` as not whole) and are otherwise
what they are, so step 3 changes no output; their laws are stated again
over nine outcomes. The reference crawler's exit for a `gone` seed becomes
1 in step 5, when it stops calling `exit` and calls `derive` and `gate`
over its own seeds. `worse` and `exit` are removed with the next proof run
after that.

**Theorems.** Drafted and checked in
[`Border.lean`](2026-12-26-crawl-border/Border.lean), 34 of them, with 29
ground cases. They join `proofs/Calculus/Crawl.lean`.

| Law | Statement |
| --- | --- |
| `derive_whole_iff` | A report is whole exactly when the run ended by itself and left nothing, nothing must fail, the owed list is not empty and each of its keys has exactly one row, and every row counts and is borne out by the store. Law U. |
| `pass_iff` | A gate passes exactly a whole report that says it is whole. |
| `empty_never_pass`, `owed_unanswered_never_pass` | No list or an empty one is never a pass. A report cannot pass by leaving out the item it failed on. |
| `stop_never_pass`, `left_never_pass`, `unexamined_never_pass` | A budget stop, a frontier left, one row not examined: never a pass. |
| `stale_never_pass` | Reuse only while fresh: a copy past the KB's lifetime at the check's clock is never a pass, whatever the row calls it. |
| `withheld_needs_leave` | A withheld body passes only where the gate allows one. |
| `fail_iff`, `mistitled_fails`, `finding_never_lost`, `gone_fails`, `unsound_fails`, `dup_fails` | A gate fails exactly when the report is not the one to read (a folder with a name of another form, or a `started` that is not its name's), a row is unsound, in error or doubled, a finding must fail, or a source is gone. |
| `copy_is_its_digest`, `laden_is_unsound` | A row that says a copy is stored is sound only when a record names its digest, the bytes hash to it, and its time is a record's and not after the clock. A locator or record that holds what it may not is unsound. |
| `derive_ignores_claim`, `claim_cannot_raise` | The tool's verdict changes no derived verdict and raises no gate. |
| `examined_iff`, `copies_iff`, `counts_iff`, `withheld_has_no_copy`, `confirmed_is_examined` | The tables. |
| `confirmed_iff`, `mismatch_confirms_nothing` | A copy is confirmed exactly when the source said the same bytes: a 304 for the stored validator, or a 200 with the stored digest. |
| `confirmed_seen_is_contact`, `unasked_keeps_seen`, `seen_moves_only_confirmed`, `row_now_iff` | A confirmed copy reports the time the source was asked; any other keeps its own. A row reports the run's clock exactly for a fetch or a confirmation. |

**Mutants that must fail,** 25, all killed
([`mutants.py`](2026-12-26-crawl-border/mutants.py)): a budget stop or a
frontier left passes; an empty list passes; a report passes by leaving
out an owed key; an unexamined row counts; a gone source leaves the gate
owed; a stale copy counts; a withheld body passes unasked; two rows for
a key pass; a report under a name that does not hold its `started` is
read; a finding is dropped, hidden by a complete run, or leaves the
gate owed; a copy counts without its bytes, its record or its time; a
laden locator is taken; the claim raises an incomplete run, or is not
read; a withheld body says a copy; a 304 for another validator confirms;
a 304 is a reuse and a confirmed copy keeps its old time (both are
**today's behaviour**); an unasked copy, or a reused row, reports the
run's clock.

**No model.** There is one actor and no protocol with a crash that is
ours: the store only ever gains files, the check reads one committed
revision, and a check that did not finish leaves no `check.json`, which
is a gate's `unknown` today (`retain`). A TLA+ model of one process
reading files would be a slow test
([evidence by layer](../writfold/evidence-by-layer.md#where-a-proof-would-buy-little)).
A crawler's own frontier and resume are that crawler's to model.

**Tested, not proved:**

| Part | Test |
| --- | --- |
| The report's and the list's readers (strict: an unknown key is refused) | round trip; a golden file both writers' tests read; refusal cases |
| Reading the store at a revision: a regular file, no symbolic link or submodule entry, the record's bare `file` | refusal cases on a committed tree |
| Hashing, and choosing among several records beside a file | cases with one, several, none, and one from the future |
| The clock and the KB's lifetimes handed to the kernel | a fixed clock in tests; a kind with and without a lifetime |
| The wiring of `kb snapshots check` to `derive` | a wiring test in the sense of [#1396](https://github.com/writfold-dev/writfold/issues/1396): each fact the kernel takes is built from a store made for it |

**Referent, universe, site.** `kb snapshots check` prints words about the
keys of one owed list. The universe is that list; the remainder is
printed as `owed … has no row` and in `answered=`. The site is that
process, at one store revision and one clock, both printed and written to
`check.json`. A report it cannot read is exit 3. One claims register row,
with [what stays the tool's word](#what-stays-the-tools-own-word) as the
claims not made.

## Design

- **Where things live.** The decisions in `writfold-core::crawl`. The
  report, the list, `check.json` and the confirmation's name in
  `writfold_sources::snapshot`, beside the record. The verb in
  `writfold-kb`, on the reader of committed store files that `cite make`
  has. `writfold-fetch::run` writes confirmations and the new report, so
  the `web` tool gets `confirmed` too.
- **Order of writes** for a confirmation: the record, create-new. The
  body is not written. A crash before it leaves the store as it was.
- **Finding the newest look.** `store::newest` already takes the record
  with the greatest `taken` whose named file matches its digest. A
  confirmation is such a record, and it carries the validators. `newest`
  and the KB's reader leave out a record whose `taken` is after the clock.
- **The stand-in** `fixtures/crawl/bin/crawl` becomes the second writer of
  the rehearsal: another layout, the report on one line, a `tool` key. The
  recipe test then runs the border from a writer that is not ours: the
  stand-in crawls, the script commits, and then the gate runs the check.
- **`writfold-crawl` itself** changes in three places: it writes `/2`
  into the store, it writes confirmations, and `run --seeds FILE` reads
  the owed list (every line's source must be the config's `source`).

## What is removed

| Removed | Why |
| --- | --- |
| "When it does they come from the environment": the plan for credentials in `writfold-crawl` | need 1 |
| "Following links gets its own RFC when a real KB needs it" | need 4: it is a crawler's product or an agent's call, not this binary's |
| `writfold-crawl-report/1`, its `not_examined` list, its `cite` and `counts`, and `--out DIR` | nothing reads it; the report lies in the store and the check derives the rest |
| Exit 2 for a `gone` seed | it fails: a second run changes nothing |
| The stand-in as an imitation of our layout | it becomes a second writer |

Not removed: the binary, its release asset, the installer's `--crawl`.

## Compatibility and reversibility

No backward compatibility is owed and little is broken: `/1` reports have
no reader. An older `writfold` reads a store with confirmations, because
it reads `<file>.snapshot.json` alone, and so cites the first look: older,
never fresher than the truth. An older `writfold-crawl` reads them too:
its `newest` takes any file that ends in `.snapshot.json`. Reverting is
deleting one verb and two outcomes.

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
- **The universe is what the report lists.** The first draft. An empty
  report passed, and so did one that left out the item it failed on. The
  list the gate binds costs one file.
- **The check reads the store's work tree.** The first draft. A receipt
  then stayed current when a checked file was changed, removed or never
  committed, and citations read committed bytes anyway.
- **The crawl inside the gate.** The second draft: a wrapper that
  crawls, commits and checks. The commit moves the gate's scope while the
  command runs, so the run is `unknown` (shown by `sh check.sh gate`).
- **A report that continues another (`--after`).** The first draft. It
  has to carry what the first run owed, found and broke, which is a
  second check. A new run over the same list reuses what is fresh and
  needs nothing new.
- **Findings stay out of the report.** Cleaner: acquisition is not
  judgment. But then a tool that fetches and checks in one process can
  exit 0 over a finding it reported and nothing sees it. Writfold reads
  `blocking` and nothing else of a finding.
- **A gate key that reads its retained report** (the shape of
  [#122](https://github.com/writfold-dev/writfold/issues/122)). The right
  end state for every external checker. It changes the proved gate
  kernel, so it waits for a second instance; the verb's kernel is written
  so that it can move there.
- **One body, many records, in a content-addressed layout.** It would fit
  a foreign store exactly and make confirmations free. It changes how the
  KB finds a record from a file. The confirmation record gets the same
  effect inside the layout that exists.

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

- `sh check.sh lean` in the proof image (Lean 4.35, one core), again
  after each revision: the draft checks; 25 of 25 mutants killed.
- `sh check.sh probe BIN` with the released 0.6.0-dev.91.5 binary: the
  fault of unrecorded confirmations, as printed above.
- By hand, with `writfold` 0.6.0-dev.91.4: the foreign store, the wrong
  digest, and the `stale` row.
- `sh check.sh gate` with `writfold` 0.6.0-dev.91.4: the recipe's gate
  with a stand-in for the check verb, as printed under "The check".

Not run: no Rust was built or changed; no gate of the repository; no live
site; the recipe's gate contained (`outputs = []`), which a command that
only reads should be able to declare.

## Rollout

Each step is one PR and safe alone. Tracker:
[#1615](https://github.com/writfold-dev/writfold/issues/1615).

| # | Step | Ships | Issue | Planned for |
| --- | --- | --- | --- | --- |
| 1 | The guide says what a second writer may rely on | the record's keys, the folder rule, the bare `file`, the key rule, the outcome words, the rules for credentials, which `observe` status fits which outcome. Docs and one test that reads the page's examples with the shared type. The report's shape comes with step 5 | [#1616](https://github.com/writfold-dev/writfold/issues/1616), after [#1625](https://github.com/writfold-dev/writfold/issues/1625) | v0.6.0-dev.91.7 |
| 2 | `kb stale --json`: a `cite` row carries `token` (kind and fields) | a work list any tool can read, and the source of an owed list | [#1617](https://github.com/writfold-dev/writfold/issues/1617) | v0.6.0-dev.91.7 |
| 3 | Laws | the kernels above, `Calculus/Crawl.lean`, link theorems, `laws.toml`, the mutants. Nothing calls them | [#1619](https://github.com/writfold-dev/writfold/issues/1619) | v0.6.0-dev.91.8, the proof run |
| 4 | Confirmations | `confirmed`, the second record with its validators, in `writfold-fetch::run`; `cite make` reads the newest record; the probe turns from a fault into a test | [#1618](https://github.com/writfold-dev/writfold/issues/1618) | v0.6.0-dev.91.9 |
| 5 | The report and the list | `writfold-crawl-report/2`, the owed list and `check.json` in `writfold-sources`; `writfold-crawl` writes the report into the store and reads `--seeds`; a golden file | [#1620](https://github.com/writfold-dev/writfold/issues/1620) | v0.6.0-dev.91.9 |
| 6 | The check | `kb snapshots check` on committed bytes, the recipe (crawl, commit, push, then the gate, which is the check alone), the stand-in as a second writer | [#1621](https://github.com/writfold-dev/writfold/issues/1621) | v0.6.0-dev.91.9 |
| 7 | The crawler's scope, written down | the crawler RFC amended, the guide, `status.md`, the installer's one line | [#1622](https://github.com/writfold-dev/writfold/issues/1622) | v0.6.0-dev.91.9 |

Steps 1 and 2 need no decision from this RFC and can go first.

Not in the first version: a report that continues another; a look
recorded in a run for each row of a report (a tool can call `kb observe`
itself today).

## Unresolved questions

None. The owner questions were taken at their defaults when the RFC was
accepted; the owner amends afterwards.

| # | Question (owner) | Decided, by default |
| --- | --- | --- |
| 1 | Keep `writfold-crawl` as the reference writer, or remove it? | Keep. See "Remove the crawler" above. Look again at the first stable release: if the rehearsal with a foreign writer covers the format and no KB runs the binary as a gate, remove the binary and keep the crate. |
| 2 | Does the report carry findings? | Yes, and Writfold reads only `blocking`. |
| 3 | Does `writfold-crawl` read the owed list (`run --seeds FILE`)? | Yes. Otherwise its config and the list say the same thing twice, and where they differ the gate is `unknown`. Its scope stays a flat list. |
| 4 | Does a `withheld` item leave a record in the store? | No. It is a row of the report. A record without a file would change what every reader of a record assumes. |
| 5 | The verb's name | `kb snapshots check`. Not `kb crawl …`: the KB does not crawl. |
| 6 | A claim that disagrees with a whole report: `unknown` or `failed`? | `unknown`, as [#122](https://github.com/writfold-dev/writfold/issues/122) proposes for a report that disagrees with its exit. |

Decided in review: `gone` fails, with what to do. Question 3 is about
`writfold-crawl` alone; the gate's `--report-newest` came with the ruling
that the gate is the check alone.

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
- 2026-12-26: Revised after review of the first draft, by the
  coordinator's rulings. (1) The owed keys come from a list the gate binds
  and the check reads; no list or an empty one is never whole; `withheld`
  passes only where the gate allows it; the text names what stays the
  tool's own word. (2) `--after` and the laws of a continuation are out of
  the first version: a stopped run is `unknown` and the way on is a new
  run over the same list. (3) A copy counts only within the KB's declared
  lifetime at the check's clock, no time after that clock is taken, and
  `cite` leaves the report, since the check derives it. `cite make` reads
  confirmations, and a confirmation repeats the validators. (4) The check
  reads committed bytes at a revision; the gate's scope covers the store's
  files; a small retained file names the report's digest, and the report
  lies in the store. (5) A record's `file` is the bare name of the file
  beside it; one row a key. `gone` fails, with what to do. `counts`,
  `bytes`, `cite` and `excluded` are out of the format. The draft laws
  were rewritten and run again: 33 theorems, 28 ground cases, 24 of 24
  mutants killed.
- 2026-12-26: The crawl is taken out of the gate, by the coordinator's
  ruling on a second review: a command that commits to the store moves
  the gate's scope while it runs, and such a run is `unknown`. The gate's
  command is the check alone; crawl, commit and push come before it.
  Run with a stand-in for the verb on the released binary: `satisfied` in
  one run.
- 2026-12-26: Accepted under the owner's standing approval (RFCs are
  accepted by default since 21 November 2026), with every owner question
  at its default. The owner reviews and amends or rejects afterwards.
  Nothing is built.
- 2026-12-26: The form of a report's name is the border's, for every
  tool: it begins with the report's `started`. The check refuses a folder
  that holds another form and a report whose `started` differs from its
  name (`mistitled_fails`, one mutant). A tool's own clock is named under
  what stays the tool's word. The draft was run once more: 34 theorems,
  29 ground cases, 25 of 25 mutants killed.
- 2026-12-26: The frontmatter made to agree with what is: the work is
  planned through v0.6.0-dev.91.9, where the tracker closes (steps 1 and
  2 in v0.6.0-dev.91.7, the laws in v0.6.0-dev.91.8), and step 2 is
  built, so the implementation is in progress.
