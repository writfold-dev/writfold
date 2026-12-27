# Writing snapshots from your own tool

> **Status:** describes what the current code reads. `writfold-crawl` and the harness's `web` tool write this format; so may any other tool.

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
| `fetch` | no | what the response said: `media_type`, `etag`, `last_modified`, each optional |
| `revision`, `run`, `for`, `note` | no | a revision of the source; the Writfold run, checklist item (`GATE.ITEM`) and note of a look recorded by `kb observe` |

Writfold ignores a key it does not know. Keep your own data in one key, `tool`, so that a later version of this format cannot collide with it.

## When a record is taken

- `file` is the bare name of the file the record stands beside.
- The record and the file are regular files. No symbolic link is taken.
- `sha256` is that of the file's bytes (of the committed bytes, for `kb cite make`).
- `taken` is not after the reader's clock. A record dated later is left out, and the answer says that the record's time is after this machine's clock.

A record that fails one of these is not an error: the file is then a file with no record.

## The folder and the store

`kb cite make` and `kb observe --snapshot` need only the record beside the file: **the folder is yours.** One thing is narrower: `writfold-crawl` and the `web` tool look for copies to reuse only in `snapshots/<folder>/` of their store, and take one with `status` `ok` and exactly the same `locator`, so put yours there if they should find them.

`kb observe --snapshot` takes a file of at most 5 MiB, whose path in the store is relative, on one line, has no `..` and does not itself end `.snapshot.json`.

Keep the copies in an [attached store](stores.md#declaring-a-store) with `freshness = "pinned"`:

- Add `* -text -filter` to the store's `.gitattributes` before the first copy, so Git keeps the bytes as you wrote them.
- Never rewrite or squash the store's history, and keep each cited commit reachable from a branch or tag.
- Write each file once. A new look is a new folder, not a changed file.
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

## Addresses

For pages, write `locator` in the form Writfold's own fetchers use, or your copy of a page and theirs are two pages: an absolute `http` or `https` URL with a lower-case scheme and host, no default port and no `#fragment`, an empty path written `/`. A URL with a user name or password is refused.

## Reporting a run

If your tool is run as a [gate](stores.md#a-crawl-store-and-a-crawl-gate), say how each item ended in these words, and exit with the code a gate reads.

| Outcome | Means | `kb observe` |
| --- | --- | --- |
| `kept` | fetched and stored in this run | `--status ok --snapshot` |
| `reused` | a stored copy; the source was not asked | none: it is no new look |
| `gone` | the source says it is not there | `--status not-found` |
| `denied` | the source refused | `--status denied` |
| `unavailable` | the source could not be reached | `--status timeout` or `error` |
| `error` | the run failed on this item | `--status error` |
| `not_examined` | not read | none: never `no-data` |

A reused copy keeps the time it was fetched, never the run's clock.

| Exit | Meaning | The gate, with `unknown_exit = [2]` |
| --- | --- | --- |
| 0 | every item has a copy | satisfied |
| 1 | your checks found something | failed |
| 2 | some item could not be read | unknown, still owed |
| 3 | the run failed | failed |

`writfold-crawl` exits 0, 2 or 3.

## A tool that holds credentials

A tool that reads behind a login may read its credential from its own configuration, the environment or a broker, send it to the origins it is configured for, and say in `by` what it is. It **must never write**, to a record (`tool` included), a report, a log, an error text or a file name:

- the credential, or anything derived from it that grants access: a header, a cookie, a session ID, a signed or expiring URL;
- a locator with a user name in it, or one that only works with a token in it. The locator is the address a reader without the credential would name;
- response headers other than `media_type`, `etag` and `last_modified`;
- the text of a refusal from the source, which may echo the request. The outcome word and a status number are enough.

Writfold does not look inside a body or `tool` for secrets. That is yours to do, and the store owner's.

## Questions only the source can answer

A lifetime says when to look again, not whether the source changed. For a question such as "is this still the head of the pull request", write a [checker](checkers.md) (`writfold-checker/1`).
