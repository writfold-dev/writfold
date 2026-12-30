# Writing snapshots from your own tool

> **Status:** describes what the current code reads (`writfold-snapshot/1`, confirmations, the owed list, `writfold-crawl-report/2`, `writfold-crawl-check/1`, and `writfold kb snapshots check`). `writfold-crawl` and the harness's `web` tool write this format; so may any other tool.

A snapshot is a copy of something you read (a page, a ticket, a query result), with a small record beside it saying where it came from and when. Writfold cites both. You need no Writfold binary to write one.

## The record

For a file `<file>`, the record is `<file>.snapshot.json` in the same folder. It is a JSON object (`writfold-snapshot/1`). Any JSON spelling is read: key order, spacing and line breaks are yours.

<!-- record -->
```json
{
  "schema": "writfold-snapshot/1",
  "file": "body.html",
  "sha256": "a948904f2f0f479b8f8197694b30184b0d2ed1c1cd2a1ec0fb85d299a192a447",
  "bytes": 12,
  "source": "web",
  "locator": "https://example.org/spec/v2",
  "status": "ok",
  "taken": "2026-11-09T09:14:00Z",
  "by": "example-crawler 1.0",
  "fetch": { "media_type": "text/html", "etag": "\"a1\"" }
}
```

| Key | Required | Meaning |
| --- | --- | --- |
| `schema` | yes | `writfold-snapshot/1` |
| `file` | yes | the plain name of the file the record stands beside: no folder, no `..` |
| `sha256` | yes | the SHA-256 of the file's bytes, 64 lower-case hex digits |
| `bytes` | yes | the file's size, a whole number |
| `source` | yes | the kind of source, a word of `a-z 0-9 . _ -` (`web`, `ticket`) |
| `locator` | yes | where a reader would look again, on one line. It need not be a URL |
| `status` | yes | `ok`, or `partial` when you kept only part |
| `taken` | yes | when the source was read, in UTC: `2026-11-09T09:14:00Z` |
| `by` | no | the tool that fetched the bytes, and its version. Leave it out for bytes a person handed over |
| `fetch` | no | what the response said: `media_type`, `etag`, `last_modified`, `confirmed`, each optional |
| `revision`, `run`, `for`, `note` | no | a revision of the source; the Writfold run, checklist item (`GATE.ITEM`) and note of a look recorded by `kb observe` |
| `tool` | no | a JSON object for your tool's own data, never read by Writfold |

`kb cite make` and `kb observe --snapshot` ignore keys they do not know; `kb snapshots check` refuses any unknown key outside `tool` and any unknown key in `fetch`, so a misspelt field is caught.

## Confirmations

When you ask a source again and the bytes have not changed, leave the first record untouched and write a second record beside the same file named `<file>.<time>.snapshot.json`, where `<time>` is its own `taken` in compact UTC (`20261226T150000Z`). Repeat the validators (`media_type`, `etag`, `last_modified`) in `fetch` and set `confirmed` to `"not-modified"` (for a 304 whose validator matched the stored one) or `"same-bytes"` (for a 200 whose body hashed to the stored `sha256`):

<!-- confirmation -->
```json
{
  "schema": "writfold-snapshot/1",
  "file": "body.html",
  "sha256": "a948904f2f0f479b8f8197694b30184b0d2ed1c1cd2a1ec0fb85d299a192a447",
  "bytes": 12,
  "source": "web",
  "locator": "https://example.org/spec/v2",
  "status": "ok",
  "taken": "2026-11-09T15:00:00Z",
  "by": "example-crawler 1.0",
  "fetch": { "media_type": "text/html", "etag": "\"a1\"", "confirmed": "not-modified" }
}
```

`kb cite make`, `kb observe --snapshot`, `writfold-crawl` and the `web` tool all pick the newest valid non-future record (first or confirmation) beside the file.

## When a record is taken

- `file` is the bare name of the file the record stands beside.
- For a confirmation `<file>.<time>.snapshot.json`, `<time>` equals `taken`.
- The record and the file are regular files. No symbolic link is taken.
- `sha256` is that of the file's bytes (of the committed bytes, for `kb cite make` and `kb snapshots check`).
- `taken` is not after the reader's clock. A record dated later is left out, and the answer says that the record's time is after this machine's clock.

For `kb cite make` and `kb observe --snapshot`, a record that fails one of these is ignored as if absent. For `kb snapshots check`, an unsound row fails the check (exit 3).

## The folder and the store

`kb cite make`, `kb observe --snapshot` and `kb snapshots check` need only the record beside the file: **the folder is yours.** One thing is narrower: `writfold-crawl` and the `web` tool look for copies to reuse only in `snapshots/<folder>/` of their store, and take one with `status` `ok` and exactly the same `locator`, so put yours there if they should find them.

`kb observe --snapshot` takes a file of at most 5 MiB, whose path in the store is relative, on one line, has no `..` and does not itself end `.snapshot.json`.

Keep the copies in an [attached store](stores.md#declaring-a-store) with `freshness = "pinned"`:

- Add `* -text -filter` to the store's `.gitattributes` before the first copy, so Git keeps the bytes as you wrote them.
- Never rewrite or squash the store's history, and keep each cited commit reachable from a branch or tag.
- Write each file once. A new look with new bytes is a new folder, not a changed file; a confirmation of unchanged bytes is a new `<file>.<time>.snapshot.json` beside the existing file.
- Decide what may be stored **before** fetching: Git keeps every copy.

A store in a layout of your own, with a record written on one line by another tool, works the same way. The file `blobs/ab/page`:

<!-- foreign-file -->
```text
ABC-12: the export limit is ten per day.
```

and its record `blobs/ab/page.snapshot.json`:

<!-- foreign-record -->
```json
{"schema":"writfold-snapshot/1","file":"page","sha256":"@SHA256@","bytes":41,"source":"ticket","locator":"ABC-12","status":"ok","taken":"2026-11-09T09:14:00Z","by":"example-crawler 1.0","tool":{"queue":"limits"}}
```

(`@SHA256@` stands for the file's SHA-256.) Commit both, then `writfold kb cite make STORE blobs/ab/page 1-1` prints the pair: a `code` citation of the committed file and `⟦cite kind=ticket url=ABC-12 seen=2026-11-09T09:14Z⟧`, the source at the time you read it. **A claim needs both.** The copy shows what was read; only the source citation ages, and the copy never revives an expired one.

## Addresses and the owed list

For pages, write `locator` in the form Writfold's own fetchers use, or your copy of a page and theirs are two pages: an absolute `http` or `https` URL with a lower-case scheme and host, no default port and no `#fragment`, an empty path written `/`. A URL with a user name or password is refused.

A crawl gate declares the keys it owes in one file (e.g. `.writfold/gates/crawl.owed`), one `<source> <locator>` per line with no whitespace in either part:

<!-- owed -->
```text
web https://example.org/spec/v2
ticket ABC-12
```

## Reporting a run (`writfold-crawl-report/2`)

Write one report per run directly into the store, create-new, inside a reports folder (`<store>/reports/`), and commit it with the copies. Its filename **must** start with its own `started` in compact UTC (`YYYYMMDDTHHMMSSZ`), followed by `.json` or `-<suffix>.json` (for example `20261226T090000Z-6b1f03aa.json`), so the name that sorts last is the run that started last.

<!-- report -->
```json
{
  "schema": "writfold-crawl-report/2",
  "by": "example-crawler 1.0",
  "config": "sha256:6b1f03aa00000000000000000000000000000000000000000000000000000000",
  "started": "2026-12-26T09:00:00Z",
  "ended": "2026-12-26T09:00:41Z",
  "stop": "budget",
  "claimed": "incomplete",
  "outcomes": [
    {
      "source": "web",
      "locator": "https://example.org/spec/v2",
      "outcome": "confirmed",
      "file": "snapshots/2026-12-19-web-example-org-spec-v2-9c41e07a/body.html",
      "sha256": "9c41e07a00000000000000000000000000000000000000000000000000000000",
      "seen": "2026-12-26T09:00:12Z"
    },
    {
      "source": "web",
      "locator": "https://example.org/dump",
      "outcome": "withheld",
      "sha256": "17aa03c200000000000000000000000000000000000000000000000000000000",
      "seen": "2026-12-26T09:00:30Z",
      "reason": "over the size cap"
    }
  ],
  "left": [
    { "source": "web", "locator": "https://example.org/spec/v3", "reason": "budget" }
  ],
  "findings": [
    {
      "check": "term",
      "source": "web",
      "locator": "https://example.org/spec/v2",
      "blocking": true,
      "text": "names the retired endpoint"
    }
  ],
  "tool": { "queue": "limits" }
}
```

| Outcome | Means | Examined | Copy in store | `kb observe` |
| --- | --- | --- | --- | --- |
| `kept` | fetched and stored in this run | yes | yes | `--status ok --snapshot` |
| `reused` | a stored copy; the source was not asked | yes | yes | none: it is no new look |
| `confirmed` | the source was asked and confirmed the stored bytes | yes | yes | `--status ok --snapshot` |
| `withheld` | read, and not stored (passes only with `--allow-withheld`) | yes, if allowed | no | none |
| `gone` | the source says it is not there (fails) | no | no | `--status not-found` |
| `denied` | the source refused | no | no | `--status denied` |
| `unavailable` | the source could not be reached | no | no | `--status timeout` or `error` |
| `not_examined` | taken up and not read | no | no | none: never `no-data` |
| `error` | the run failed on this item | no | no | `--status error` |

A reused copy keeps the time it was fetched or last confirmed, never the run's clock. `writfold kb snapshots check` judges the report against the owed list and the committed store (exits `0` whole, `1` violated or gone, `2` incomplete or disagreeing claim, `3` unsound or error) and writes the compact `writfold-crawl-check/1` summary with `--out FILE`.

`writfold-crawl` exits `0`, `1` (`gone`), `2` (incomplete or empty `--seeds`), or `3` (error).

## A tool that holds credentials

A tool that reads behind a login may read its credential from its own configuration, the environment or a broker, send it to the origins it is configured for, and say in `by` what it is. It **must never write**, to a record (`tool` included), a report, a log, an error text or a file name:

- the credential, or anything derived from it that grants access: a header, a cookie, a session ID, a signed or expiring URL;
- a locator with a user name in it, or one that only works with a token in it. The locator is the address a reader without the credential would name;
- response headers other than `media_type`, `etag` and `last_modified`;
- the text of a refusal from the source, which may echo the request. The outcome word and a status number are enough.

`kb snapshots check` refuses locators with userinfo, unknown keys outside `tool`, and unknown keys in `fetch`. Writfold does not look inside a body or `tool` for secrets. That is yours to do, and the store owner's.

## Questions only the source can answer

A lifetime says when to look again, not whether the source changed. For a question such as "is this still the head of the pull request", write a [checker](checkers.md) (`writfold-checker/1`).
