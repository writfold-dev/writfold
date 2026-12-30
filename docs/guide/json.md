# Reading answers as JSON

> **Status:** built in v0.5.0-dev.1 (the envelope itself has been emitted since v0.1; this page and the test that pins it are new). `matched_on`, the `find --eval`, `guard log`, `runs --idle` and `delta` answers built in v0.6.0-dev.1. The policy keys (`accept`, `accepted`, `allowed`, `locked`, `summary`, `passed`, `attested`, `waived`, `policy`, `identity`) and `kb init`'s envelope built in v0.6.0-dev.3. The delivery keys (on `delivery` rows and `check` continuations, `posted` and `withdrawn` continuations, `deliver match`, `deliver payload`, `deliver modes` and `kb policy`'s `mode` and `route` rows) built in v0.6.0-dev.4. `find --each` built in v0.6.0-dev.6.

Every `writfold kb` verb that prints rows and a trailer takes `--json`. The answer is then one JSON object on one line of stdout, holding the same rows, notes and trailer as the text form. The exit code is the same in both forms.

JSON is for reading answers in scripts and tools. It is not a way to enforce anything: to stop a commit or a publication on a standing, use a gate in a plan step or a delivery mode ([gates](gates.md), [delivery-modes](delivery-modes.md)).

## The envelope

```text
$ writfold kb why "batch ledger" --json
{"notes":[],"rows":[{"flags":[],"id":"proposal/decision/2026-03-02-batch-ledger-writes","kind":"decision","line":5,"more":[…],"path":"proposals/decision/2026-03-02-batch-ledger-writes/proposal.md","section":null,"status":"accepted","text":"Batch ledger writes in the API"},…],"trailer":{"answer":"known","counts":{},"coverage":"complete","cursor":null,"index":"fresh","kb":"d5db758bda80","needs":null,"omitted":0,"omitted_by":{},"q":"206e21d1c60f","reason":null,"records_examined":28,"records_total":28,"shown":3,"unreadable":0},"verb":"why","writfold_kb":1}
```

| Key | Type | Meaning |
|---|---|---|
| `writfold_kb` | integer | the envelope version, `1` today |
| `verb` | string | the verb that answered (`why`, `stale` and so on) |
| `rows` | array | the rows of this page, in the order the text form prints them |
| `notes` | array of strings | the `# note:` lines of the text form; when `trailer.omitted` is not 0, the last one says so in words, with the cursor ([the trailer](kb-layout.md#the-trailer)) |
| `trailer` | object | the trailer line, as fields |

## A row

| Key | Type | Meaning |
|---|---|---|
| `kind` | string | the row's kind: `project`, `ticket`, `decision`, `cite`, `gate`, `step`, `check` and so on |
| `id` | string | what the row is about: a record ID, a citation target, a gate name |
| `status` | string or null | the bracketed state in the text form (`[accepted]`, `[expired]`) |
| `text` | string | the row's text |
| `path`, `line` | string, integer, or null | the source the row ends in (`@path:line`) |
| `flags` | array of strings | the `!` flags, without the `!`. Some ask for a re-check at the source (`stale`, `moved…`, `changed`, `gone`, `expired`, `superseded…`); others only describe the row (`current`, `draft`, `recorded`, `store`, `suggested`) |
| `more` | array | the indented lines under the row |
| `section` | string or null | the output section, used for `omitted_by` |

A run row (`runs`, `resume`) of a run that was closed and is open again (from v0.6.0-dev.41, #271) gains the key `reopened`, an object `{"at", "note", "by", "was_closed"}` (`by` and `was_closed` null when not recorded), and a `more` entry with the `label` `reopened`. A run whose `writfold-run.json` cannot be read has the flag `sidecar-unreadable` and the status `other`. The key is absent from every other row.

A KB-wide `brief` (`--all`, or no project named and none inferred) starts with a row of kind `kb` (from v0.6.0-dev.59, [#339](https://github.com/writfold-dev/writfold/issues/339)): `id` `.`, `text` `KB-wide brief: N project(s)`, `section` `header`, no `status`, `path`, `line` or `more`. The project rows that followed the header before still follow it, unchanged, so a reader that takes the rows of kind `project` reads the same projects. The `checkpoint` section may now hold more than one `run` row: the newest run with its `note` entries, then up to five other open runs without entries; a `notes` entry counts any left out. `stale` may add one `notes` entry naming the citations it found fresh; its rows and counts are unchanged.

`status` (from v0.6.0-dev.62, [#31](https://github.com/writfold-dev/writfold/issues/31); [kb-layout](kb-layout.md#tracker-items-from-commit-trailers)) adds rows of kind `tracker` (section `trackers`): `id` the reference (`#31`, `owner/repo#4`, `HBR-7`), `text` the record it resolves to or `outside the KB`, `status`, `path` and `line` that record's, the flag `ambiguous` when it names two records, and `via` entries in `more` carrying three more keys: `commit` (the full commit), `trailer` (the key as written) and `reference`. `why` adds `more` entries labelled `tracker` with the same keys, or one with the flag `unknown`. `uses <reference>` answers rows of kind `commit` (section `trailers`, `id` the short commit, `text` its subject) with a `via` entry and one `touched` entry per record the commit changed. Each of these answers puts `tracker` (`found`, `none` or `unknown`) in the trailer object.

A pinned record citation (`blob=` on a `kind=record` or `kind=proposal` token, from v0.6.0-dev.65, [#256](https://github.com/writfold-dev/writfold/issues/256)) adds `more` entries to its `stale` row and under its `cite` entry in `why`: `label` `record` (`text` `ID [STATE]`, `status` the record's state now, one more key `current`: `yes`, `no` or `unknown`; flags `stale` or `unknown`), `label` `old` (`status` `earlier` or `unresolved`, and the keys `blob`, the cited blob, and `commit`, the full commit that holds it, when found) and `label` `successor` (`text` `ID [STATE]`, or `unknown: <why>` with the flag `successor-unknown`). `status` of a superseded decision whose chain tells no successor has a `via` entry with the flag `successor-unknown`; `why` flags such a record's row `successor-unknown`. No row key is added, and a citation without `blob=` adds nothing.

Each entry of `more` has `label` (`why`, `note`, `cite`, `next` and so on), `text`, `path`, `line` and `flags`, with the same meanings. It may also have `status` (a string): the continuation's state. This key is absent, not null, when the verb does not supply a state.

### Decision readings

For a [live decision](validation.md#reading-an-accepted-decision), keep the row's `status` separate from `more` entries. Read them by `label`, not position:

| `label` | Continuation `status` and fields |
|---|---|
| `acceptance` | `unchanged`, `changed` (with `recorded` and `present` design revisions), or `unavailable` (with `reason`) |
| `evidence` | `fresh`, `stale`, `unknown` or `none`; `basis` is `cached`. `scanned` sums `fresh`, `stale`, `unknown` and `unchecked`. `omitted` counts scanned citations not selected for detail. If `cut` is true, `unscanned` is null. Absent with `--at`. |
| `conflict` | One per displayed notice: `declared`, `unknown` or `inferred`. `path` and `line` point to the relationship, not the other decision. `from` and `to` retain direction. `blob` identifies the other file revision when known. `origin` and `written_status` describe the source, not the verdict. |

Read `trailer.counts` even when `rows` is empty. Nonzero counts include `acceptance_changed`, `acceptance_unavailable`, `stale`, `evidence_unknown`, `unchecked`, `evidence_omitted`, `evidence_cut`, `conflicts`, `conflict_unknown`, `conflict_inferred`, `conflict_omitted` and `conflict_cut`. `conflicts` counts declarations per implicated decision, not votes. `conflict_omitted` includes notices lost to the page budget; `trailer.omitted` counts whole rows only.

### Keys only some verbs add

`impact` rows carry two more keys, both absent (not null) on the rows of every other verb:

| Key | Type | Meaning |
|---|---|---|
| `edge` | object | the edge that reached this row: `from`, `rel`, `to` and `origin` (`authored`, `field`, `cite`, `mention`), and `depth` (an integer, 1 for an edge at the walk's start). The row's `id` is `from` or `to`; the other end is the record the walk came from |
| `title` | string | the reached record's title; absent when the record has none (a code locator, a record labelled by its ID) |

The text form of `impact` is unchanged (`depth=N SRC REL DST (ORIGIN)` in `text`); readers should use `edge`, not split that text.

`find` rows carry one more key (built in v0.6.0-dev.1), absent on every other verb's rows:

| Key | Type | Meaning |
|---|---|---|
| `matched_on` | string | the tier that found the row: `signature`, `exact`, `normalized`, `prefix`, `heading`, `text`, `substring`, `typo` or `text-any`, and `listed` for a `--kind` listing; `suggestion` for a name offered when nothing matched (status `suggested`, flag `suggestion`), which is not a hit. `exact`, `normalized` and `text` are spelt as other tools' readers expect; a reader that knows only those ignores the rest. The `match` continuation stays, with its path and line |

Readers should use `matched_on`, not split the `match` continuation's text (`typo d=1 api`).

Under `find --context project=P` (from v0.6.0-dev.32), a row that the context moved forward in a name tier carries `because`, an array of short fixed strings (`["project:P"]`); the key is absent otherwise, so readers that do not know it see no change.

`guard status` (from v0.6.0-dev.1) adds the flags `audit` and `waived`, the continuation labels `mode` and `waived`, and the count `audit` (present only when not zero). `guard log` answers rows of kind `guard-log` (status `audit`, `enforce` or `removed`) with continuations labelled `would-deny`, `would-ask`, `deny`, `ask`, `earlier` and `next`, the flags `audit`, `would-deny`, `would-ask` and `unmatched`, and the counts `rules`, `entries`, `would-deny`, `would-ask`, `deny`, `ask` and `unparsed`.

`delta` (built in v0.6.0-dev.1) answers rows of kind `delta`, one per changed path: `id` the record ID or the path, `status` `added`, `modified` or `deleted`, `text` the path's kind, `path` the KB-relative path, `section` `records`, `run`, `config` or `other`; counts `changed`, `records`, `run`, `config` and `other`.

`runs --idle AGE` (built in v0.6.0-dev.1) adds an `idle` continuation to each run row (`9d since <time> (<what was written>)`) and the count `idle`.

`find --eval` (built in v0.6.0-dev.1) answers with one row of kind `query` per line of the query file: `id` is `q<line>`, `status` is `hit@1`, `hit@5` or `miss`, `text` names the first expected record found with its rank and tier, `path` and `line` point at the query's line, the flag `unknown-id` marks an `expect` ID that is not a record, and a miss has a `first` continuation naming what ranked first. The trailer counts `queries`, `hit1`, `hit5`, `miss` and, per tier of the first expected hit, `by-exact`, `by-normalized`, `by-prefix`, `by-heading`, `by-text` and so on. A missing or empty file answers `reason` `no-queries`.

`propose alias TARGET --phrase P` (built in v0.6.0-dev.63) answers under the verb `propose-alias` with the arguments `[TARGET, P]`, and its trailer gains `offer`: `offer`, `named`, `found` or `ineligible`. An offer's row is the queued proposal (kind `proposal`, flag `local`) with the `more` entries `phrase`, `first` (the IDs of `find`'s first five rows, comma-separated, or `nothing`), `pin` (the KB pin they were seen at) and `eval` (one line for a `find --eval` file, as text); any other answer's row is the target record with `phrase`, `first` and `eval`, and exit 2. `proposals show` of an alias proposal carries the same four entries in place of `call`, and `proposals accept` of one answers the target record under `proposals-accept` with the trailer word `accept`: `applied` or `already-applied`.

The policy keys (built in v0.6.0-dev.3), each absent unless it applies: a gate row gains `accept` (the list as written, in the order satisfied, attested, waived) when the definition writes it and `accepted: false` when its standing is a met word `accept` leaves out; a checklist item (`more` entry) gains `allowed` (the outcomes that cover it) when the checklist restricts them and `accepted: false` when a current row's outcome is not allowed; an item's `status` may be `none-found`; a `plan status` step row gains `locked: true` when the run's pin locks it; the plan row of `plan status` and `resume` gains `summary`, `passed`, `attested` and `waived`. `plan status`'s trailer gains `policy` (`same`, `moved` or `unpinned`), `summary`, `passed`, `attested` and `waived`, and the count `repinned`; `kb policy`'s trailer gains `policy` and `identity`. `plan repin` (built in v0.6.0-dev.6) answers as `plan status` does under the verb `plan-repin`; each repin is a `more` entry of the plan row with the `label` `repin` (`text` such as `1 (note) by owner: adopted the stricter rubric`, `path` the pin file, `line` 1), and no key is added. `kb init` answers its own envelope: rows of kind `init`, `status` `wrote` or `kept`, and a trailer with `wrote`, `kept` and `dry_run`.

`gate status` (from v0.6.0-dev.36, [#232](https://github.com/writfold-dev/writfold/issues/232)) adds the count `shared`, present only when not zero: the references that back more than one checklist item, each counted once.

`gate status` (from v0.6.0-dev.37) adds the counts `dangling` (#239) and `set_aside` (#240), each present only when not zero, the flags `dangling` (an item) and `set-aside` (an invalid filing's row), and rows of kind `set-aside` with status `spent`.

A gate run about a KB record (`gate run NAME --record ID`, from v0.6.0-dev.46, [#295](https://github.com/writfold-dev/writfold/issues/295)) answers with one `gate` row whose `text` ends `record=<id>@<12 hex of the record's digest>` and whose `status` is the receipt's outcome (`pass`, `fail` or `unknown`); `gate status` adds such a row for the newest receipt of each gate and record, and `gate lines` a line `<gate>: <outcome> <ended> for record <id>@<digest> <receipt path>`. The receipt file gains `subject.record` (`{"id", "digest"}`, the digest `sha256:` of the record file's bytes) only when run with `--record`; a receipt of a repository subject is byte for byte what it was. A record's receipts do not count in the repository's row, and a repository's do not count for a record. `status --set` across a gated edge writes `writfold_change.receipts`, an array of the KB-relative paths of the receipts the change stood on (`[]` for a `past` edge taken over an unmet gate); `writfold_change` is also written for a clean change over a gated edge, with no `note`.

`resume --packet` (built in v0.6.0-dev.19) answers under the verb `resume` with the arguments `[<run>, "packet"]`. Its rows are `resume`'s, in a new order, and its trailer gains `required`, `required_omitted` and `optional_omitted` (counts) and `packet` (`complete` or `partial`). A required row that did not fit sets `answer: unknown` with `reason: budget`. Since v0.6.0-dev.27 `resume` and `resume --packet` add an `unread` count and a required row of kind `unread` (status `unread`) when files of the run are in no format Writfold reads; the packet is then `partial`.

A gate that declares `premises` (from v0.6.0-dev.57, [#326](https://github.com/writfold-dev/writfold/issues/326)) writes them into its receipt as a top-level `premises` array of `{"record", "path", "blob"}` (the shape of a plan done event's `premises`), only when declared. Its `gate` row in `gate status` and `gate run` gains one `more` entry per declared premise, `label` `premise`, `text` `<ID> [held|moved|unresolved: …|not recorded]` (a moved one adds `recorded <8 hex>, now <8 hex>`), `path` the record's file and `line` 1 (no `path` when it is not known); a stale one's `why` entry names it. No key is added to the row.

A step premise adopted with `plan repin --premise` (from v0.6.0-dev.58, [#327](https://github.com/writfold-dev/writfold/issues/327)) keeps the same `more` entry, `label` `premise`, with `text` `<ID> [adopted] recorded <8 hex>, adopted <8 hex> by <by>: <reason>` (`[adopted, moved]` and `, now <8 hex>` once the record moves again) and `path` the adoption file under `runs/<run>/plan/adoptions/`. The adoption file itself is `writfold-plan-adoption/1`: `node`, `premise`, `ordinal`, `done` (`path`, `sha256`), `from`, `to` (`path`, `blob`), `reason`, `by`, `recorded` and a `digest` over the rest. No key is added to the row.

Delivery check receipts (built in v0.6.0-dev.20) may carry `result.advice`, a list of `{line, rule, detail}`, and `result.advice_total`. Both are written only when there is advice. In `deliver status`, a check row's `more` entry gains `advice` (the same list) when its receipt has some. Advice never changes `outcome`, `findings` or an exit status.

`find --each Q…` (built in v0.6.0-dev.6) answers several queries in one envelope, in the order given. Each query opens with a row of kind `query` (`id` its position from 1, `status` `hit` or `none`, `text` the query, and two more keys: `query`, the same text, and `hits`, the number of rows shown for it), followed by the first five rows a lone `find` gives for it (for a record's own ID, from v0.6.0-dev.11, only the `exact` row: the same first row), each carrying the `query` key beside `matched_on`. A query with more rows than five is flagged `more` (ask it alone for the rest). A query that matched nothing has `hits: 0` and any suggested names under it, flagged `suggested`. `trailer.counts` holds `queries` and `miss`; any miss exits 2.

```console
$ writfold kb find --each "harbor api" "zzqx" --json
{"notes":["1 of 2 queries matched nothing; rows flagged !suggested are near names, not hits"],"rows":[{"flags":["more"],"hits":5,"id":"1","kind":"query","line":null,"more":[],"path":null,"query":"harbor api","section":null,"status":"hit","text":"harbor api"},{"flags":["past-ttl"],"id":"harbor-api","kind":"asset","line":10,"matched_on":"normalized","more":[…],"path":"inventory/assets/harbor-api.json","query":"harbor api","section":null,"status":"active","text":"Harbor billing API"},…,{"flags":[],"hits":0,"id":"2","kind":"query","line":null,"more":[],"path":null,"query":"zzqx","section":null,"status":"none","text":"zzqx"}],"trailer":{"answer":"known","counts":{"miss":1,"queries":2},"coverage":"complete",…,"shown":7,…},"verb":"find","writfold_kb":1}
```

`context` and `uses` (built in v0.6.0-dev.10) end, when a store is declared, with rows of kind `material` (section `material`, flag `store-claim`, `status`, `path` and `line` null, `text` the README's first heading or the directory), each with five more keys: `store`, `commit` (the full commit read), `dir`, `subject` (the element of `subject:` that listed it) and `claim` (always `store`). Its continuations are `at` (a code locator of the `README.md`) and `via` (`subject: <id>`). The trailer then gains `stores`, one object per declared store: `name`, `state` (`read`, `over-limit`, `missing`, `mismatch`, `partial-clone`, `no-commit` or `git-error`), `commit` (null when none was read) and `via` (`map`, `search-root`, `hint`, or empty); `counts.material` is the number of rows. With no store declared none of this is present ([stores](stores.md#material-behind-a-record)).

An observation recorded with `--snapshot` (built in v0.6.0-dev.10) carries a `snapshot` string beside `cite` in its file; a `looked` continuation whose newest look kept a snapshot has the flag `snapshot`.

`find --kind K[,K] [--project P]` with no text lists every record of those kinds in ID order, each once, with a `match` continuation whose `text` is `listed`; there is no fifty-row cap, the budget pages the answer. Rows keep the record's title in `text`. Without `--kind`, `find` still requires text; `match` and `--signatures` always do.

### Diagnostics

`gate status`, `guard status` and `kb lint` (built in v0.6.0-dev.2) add one top-level key, `diagnostics`: an array, empty when every definition file they read parses, absent on every other verb. Each entry is one fault in a file a person wrote ([errors](errors.md)):

```json
{"severity":"error","code":"key.unknown","file":".writfold/gates/unit.toml",
 "line":6,"col":1,"len":14,
 "message":"unknown key `timout_seconds` in a gate definition",
 "label":"not a gate key","help":"did you mean `timeout_seconds`?","notes":[]}
```

| Key | Type | Meaning |
|---|---|---|
| `severity` | string | `error` or `warning` |
| `code` | string | the stable code, such as `key.unknown` ([the codes](errors.md#codes)) |
| `file` | string | the file as rows show it; a repository's file is `<repo>:.writfold/…` |
| `line`, `col`, `len` | integers, or all three null | 1-based line and column, and the length, in characters; null for a fault about the file as a whole (a missing key) |
| `message` | string | what is wrong, in one sentence |
| `label` | string | the few words shown beside the caret; may be empty |
| `help` | string or null | one concrete fix, when Writfold can name it |
| `notes` | array of strings | context: the set a value must come from, where an array opened |

The source line is not included: a reader has the file. The row of a definition that does not parse keeps its shape; its `line` is the first fault's line.

### Labels the views rely on

`plan status --gates` supplies `status` on its `gate` and `item` continuations, and `gate status` on its checklist `item` continuations. Their `text` starts with `<id> [<state>]`, where the ID has no space and the state has no `]`; readers should use `status`, not parse the brackets. Judged gates append their class (except undefined gates), and checklist gates append `<covered>/<required> required covered`. Evidence locations and unmet-gate flags accompany the gate; checklist items retain the same text, location and flags as `gate status`. Later gates say `[later]` without evidence or flags; skipped steps have no gate continuations.

With `--gates` and a subject repository, `counts` includes `current` (the 1-based step position), `current_gates` and `current_owed`. Once every step is closed, only `current=0` is added; a run with no plan gets none of them. Without a subject none of these counts is present. Without `--gates`, plan status keeps its ordinary output and query digest.

A delivery a step owes (built in v0.6.0-dev.1; see [run-graph](run-graph.md#a-delivery-as-a-steps-gate)) is a gate whose ID starts `deliver:` (`deliver:pr-comment`). Under `plan status --gates`, in template order, it has a `gate` continuation whose `text` is `deliver:<mode> [<standing>] delivery <met>/<total> checks met` (or `delivery no candidate`, or `deliver:<mode> [later]` on a later step) with `path` the deciding candidate's payload; then a `candidate` continuation (`status` `ready` or `blocked`; `text` `<id> [<status>] <mode> audience=<a> destination=<d> candidate=<digest12> bytes=<n> seq=<n>`; flags `blocked`, `edited`); then one `item` continuation per obligation of the mode, whose `text` is the `check:` text of `deliver status` and whose `status` is the obligation's standing (flag `stale` when cited evidence moved). `current_gates` and `current_owed` count deliveries. Without `--gates`, `plan status`, `plan advance`, `resume` and the session-start text carry one `candidate` continuation on the current step (`<id> [<status>] owes <check> [<standing>], …`, `path` the payload), or a `why` continuation when no mode can meet the delivery.

`deliver status`, and every verb that prints its rows, supplies `status` (the obligation's standing) on each `check` continuation, and a `step` continuation under a candidate a plan step is judged on: `decides deliver:<mode> at <step> [current]` or `bound to <step> [done]`. A candidate's manifest (`delivery.json`) gains `seq`, its place among the run's candidates of its mode (absent reads as 0). A done record names a delivery as a `met` entry whose `gate` is `deliver:<mode>`, `evidence` the payload path and `content` its digest.

The delivery keys (built in v0.6.0-dev.4), all additive; `writfold_kb` stays 1. Readers should use them and stop splitting `text`:

| Where | Key | Type | Meaning |
|---|---|---|---|
| `delivery` row | `mode`, `audience`, `destination` | string (`destination` may be null) | from the manifest |
| | `digest`, `payload_digest` | string (`payload_digest` may be null) | the candidate's present digest; the digest of its payload under the mode's rendering |
| | `bytes`, `seq` | integer | the candidate's size; its place among the run's candidates of its mode |
| | `parts` | array, absent for one part | a bundle's parts in order (built in v0.6.0-dev.43): `{name, digest, bytes}` (`bytes` null when the file is unreadable); `digest` is the part's present digest, and `digest` above the candidate's, over the canonical encoding of the parts |
| | `ready` | boolean | the candidate is ready |
| | `posts` | integer | how many valid post records it has |
| | `next` | string, absent when nothing is owed | the `next:` line's text |
| | `payload` | string | `deliver payload --json` only: the payload's text |
| `check` continuation | `check`, `class` | string | the obligation's name; `mechanical`, `observed` or `attested` |
| | `outcome` | string, absent with no receipt | `pass`, `fail` or `unknown`, from the deciding receipt |
| | `findings` | array, absent with no receipt | `{line, column, rule, detail}` per finding of the receipt (as many as it keeps); `column` absent when the finding has none |
| `posted` continuation | `status` | string | `attested` (a record about the present bytes) or `stale` (the candidate was edited after it); `path` the record |
| `withdrawn` continuation | | | `text` `by <who>: <reason>`, `path` the withdrawal |
| `match` continuation | | | `deliver match` only: `these bytes are this candidate's payload (<digest>)` |

The row status may be `withdrawn`. New flags: `withdrawn` (row), `posted` (row, a post record about the present bytes exists), `not-accepted` (a `check` continuation whose statement the policy does not take, with a `why` continuation after it) and `unready-when-recorded` (a `posted` continuation). Under a candidate, `step` may read `decides no step: <id>, a newer <mode> candidate, is bound to <step> [done]`. On a plan step, `posted:<mode>` is a gate like `deliver:<mode>` (its `candidate` line may be followed by a `posted` continuation), a met delivery with no `posted:` word adds a `note` continuation, and a done record names it as a `met` entry whose `gate` is `posted:<mode>`, `standing` `attested`, `evidence` the post record and `content` the candidate's digest.

A bundle's obligations are named `<check>@<part>` (`check` on a `check` continuation); `deliver match --part NAME=FILE …` answers as `deliver match` does, and `deliver payload --part NAME` answers the part's text as `payload`. A post record of a bundle carries `parts` (`{name, digest}`). `deliver status`'s trailer gains the count `withdrawn`. `deliver match` answers one `delivery` row or none (with `match` and `posted` continuations), the counts `matched` (candidates holding these bytes) and `postable`, and, when the bytes do not match, `reason` in the trailer with the guard's reason. `deliver payload --json` (or `--to FILE`) answers one `delivery` row with `payload` and `payload_digest`. `deliver modes` answers rows of kind `mode` (`id` the mode, `section` `modes`, `path` the mode file, or none for a built-in mode; status `invalid` when the file does not load) with `audience` (string, or null when `--audience` decides), `rendering`, `paragraph_words` and `waivable` (the obligations the mode takes a waiver of), continuations `check`, `read`, `why`, `deny` and `route`, and the count `modes`. `kb policy` adds the same `mode` rows and rows of kind `route` (`id` the command or tool, `text` `mode=<mode> body=… file=…` or `mode=<mode> field=…`).

Detailed steps also carry a `splice` continuation, then `under` for non-root
steps, after any existing `why` group and before gates. `splice.text` is
`<template>#<ordinal> @<digest12> from <source>`; its `path` is the recorded splice
file and `line` is 1. Static includes retain their containing splice file.
`under.text` is the parent's exact row ID and has no path. Both have empty flags
and omit `status`. Group by splice text within its parent; follow `under` links
for nesting rather than splitting IDs. These labels appear only with `--gates`.

Checklist item text marks optional items immediately after the state:
`<id> [<state>] (optional) …`, whether covered or open. A later occurrence of
`(optional)` in authored prose is not that marker.

Run timelines additionally emit `kind: "plan"` rows for splice, done and skip
events accepted by the fold. Their `status` is `spliced`, `done` or `skipped`;
`text` starts `<recorded time> <status> <id>`, with `(by WHO)` and the reason on
a skip. A splice ID is its recorded template-use prefix; done/skip IDs are step
IDs. Each row points to its event file at line 1. Invalid events are omitted.
These rows share the existing date order, with equal-time plan events ordered
by event filename. Non-run timelines and the envelope/key sets are unchanged.

`runs --plan` adds a `plan` continuation and `counts.planned`; its text holds the
recorded position and done/skipped counts, never owed-gate counts. `timeline`
on a run adds `checkpoint` rows with timestamp IDs, preview text and source
positions, and `counts.checkpoints`. `guard status` adds `guard`/`guard-rule`
rows and the counts `rules`, `deny`, `ask`, `nudge`, `invalid`. Its context note
names the current run and working directory. These additions keep the envelope
at version 1.

A citation verdict read from a check receipt (built in v0.5.0-dev.9) carries the flag `recorded` on its `cite` row and a `more` entry with `label` `check`, `path` the receipt and `line` 1; `trailer.counts.recorded` counts such verdicts when it is not zero, and `stale --record` adds `counts["recorded-now"]` and `counts.receipts`. A checklist `item` continuation grounded that way carries the flag `recorded`. `checker list` rows may carry a `more` entry with `label` `receipts`.

A `cite` row of `stale` has the key `token` (from v0.6.0-dev.91.7, [#1617](https://github.com/writfold-dev/writfold/issues/1617)), with `--offline` and `--cached` too: `{"kind": …, "fields": {…}}`, the token's kind and its fields as written, the object a `writfold-checker/1` request carries as `fields`. So a tool fetches an aged citation again without reading `id`, which is a short form. A token that could not be read has `kind` `null` and empty `fields`. No other row has the key.

`snapshots check` (from v0.7.0-dev.2, [#1621](https://github.com/writfold-dev/writfold/issues/1621)) answers under the verb `snapshots-check` with rows of kind `item` (section `items`, carrying `source`, `locator`, `sound`, `counts`, and optional `cite`, `file`, `sha256`, `seen`, `reason`; a `gone` row carries a `next` continuation), `owed` (section `owed`, missing owed keys), `left` (section `left`), and `finding` (section `findings`, flag `blocking` when `blocking` is true). The trailer adds `handin`, `claimed`, `stop`, `store` (`<name>@<rev12>`), and counts `owed`, `answered`, `left`, `findings`, `blocking`, `withheld`, `unsound`, `gone`. Its exit code (`0` whole, `1` violated/gone, `2` incomplete or disagreeing claim, `3` unsound/error) is never altered by row pagination. `--out FILE` writes the compact `writfold-crawl-check/1` summary (`store`, `rev`, `report`, `report_sha256`, `owed_sha256`, `checked_at`, `handin`, `claimed`, `stop`, and the eight counts) for a crawl gate to retain.

The command that would move a row forward is a `more` entry with `label` `next`, its `text` the command line (`writfold kb gate run lint`). A script that wants it reads that entry rather than parsing the text form.

## The trailer

| Key | Type | Meaning |
|---|---|---|
| `coverage` | string | `complete` or `partial` |
| `records_examined`, `records_total` | integer | `records=a/b` |
| `shown`, `omitted` | integer | rows on this page, and rows held back by the budget |
| `omitted_by` | object | rows held back per section |
| `answer`, `reason` | string, string or null | `known`, or `unknown` with its reason |
| `counts` | object | the verb's own counts (`checked`, `stale`, `unverifiable`, `open` and so on) |
| `unreadable` | integer | files that could not be read |
| `needs` | integer or null | the tokens the next row needs, when not even one row fits the budget |
| `kb` | string | the KB commit, with `+dirty:N` |
| `index` | string | `fresh`, `refreshed:N`, `rebuilt`, `behind:N`, or `at` for an answer as of a commit (`--at`) |
| `cursor` | string or null | the value for `--cursor` to get the next page |
| `q` | string | the query digest |

The meanings are those of the text trailer ([kb-layout](kb-layout.md#the-trailer)).

## Exit codes

| Code | Meaning |
|---|---|
| 0 | complete, nothing flagged |
| 2 | partial, unknown, stale, changed design, declared dispute or owed; the JSON is still the whole answer |
| 3 | refused: nothing is printed on stdout, and one `writfold kb: refused: …` line goes to stderr, last (a refusal over a file a person wrote draws each fault above it, [errors](errors.md)) |
| 1 | an error: as for 3, stderr only; or a verb that reports a fault in its rows (`index verify` finding a difference), which prints the JSON as usual |

**A write that was made is exit 0** ([#1720](https://github.com/writfold-dev/writfold/issues/1720)). What the index could not say of it afterwards, because another process holds it or a file elsewhere does not read, is in the trailer (`coverage=partial`, `index=behind:<n>`) and in a note that names the files written; do not repeat the call. A write that answers a judgment keeps its exit: `gate run` on a gate that did not pass is 2.

A usage error (an unknown or missing flag, a missing argument) is exit 1 with text on stderr and nothing on stdout, with or without `--json`. Since v0.6.0-dev.71 ([#396](https://github.com/writfold-dev/writfold/issues/396)), when the line names a verb, the message is followed by `next: writfold kb <verb> as its usage says (…)` and that verb's lines of the `writfold kb help` overview (only the sub-verb's, such as `gate cover`, when one is named); a missing or unknown verb keeps the pointer `(see: writfold kb help, or writfold kb <verb> --help)`, after the nearest verb names clap suggests.

`guard status` has a specific read policy: exit 2 when `deny`, `ask`, `nudge` or
`invalid` is non-zero, otherwise 0. With no guard files it reports
`answer=unknown reason=no-guards` and exits 0.

## Everything about a run at once

`writfold kb export` bundles eight of these answers into one document, each unchanged beside the command that made it and its exit code. See [export](export.md).

## Compatibility

`writfold_kb` increases only when a change breaks a reader of the current shape: a key removed or renamed, a type changed, or a meaning changed. Otherwise keys are only added. A reader should ignore keys it does not know and check `writfold_kb` before anything else.

The key sets above are pinned by a test (`crates/writfold-kb/tests/json.rs`), which also reads this page: a key added to the output without a row here fails it.

## Which commands use it

Every `writfold kb` verb, including the writes and the run verbs: `record`, `status --set`, `checkpoint`, `propose` and `proposals`, `observe`, `repos`, `checker list`, `cite make`, `gate run|status|cover|attest|waive|lines`, `guard status`, `plan` and `deliver`. A write answers with the rows of what it wrote and its notes.

These outputs are not this envelope:

- The hook commands (`writfold kb hook <event>`) print the JSON Claude Code expects.
- `writfold kb guard check --json` prints one object with `"writfold_guard": 1` ([hooks](hooks.md#any-harness-guard-check)); its exit code is the decision. Each judged rule in its `rules` array has `way_past` (from v0.6.0-dev.41, [#249](https://github.com/writfold-dev/writfold/issues/249)): an array of `{"for", "actor", "kind", "command", "record"}` objects, the ways past the rule's requirements (empty when none is offered, as for `never`); an `actor` of `agent` with `kind` `meet` is the way to meet it. No other key moved.
- `writfold kb guard status --ways --json` prints one object, `{"writfold_ways": 1, "ways": [...]}`, the whole table with the same five keys; it reads no record and exits 0.

## Recorded plan revisions

For a readable plan, `plan status` gives the current cut as `trailer.parent`.
Pass the full string as `--parent` to [`plan revise`](run-graph.md#revise-the-remaining-order).
The `plan-revise` answer reports the new record and the new parent, not a
judgment that every step is fresh. Read status for that judgment.

Each `kind: "revision"` row has `status: "revised"`, `id` (the revision's
digest), `path`, `line`, `recorded`, `by`, `reason`, `parent` (the **old**
cut) and `before` and `after` arrays of open paths. Status shows revisions
in chain order. The run timeline shows the records in its own date order;
timestamps don't decide the chain. Neither the row ID nor the old parent
is the new `trailer.parent`.

Missing coordinates are usage errors (1). An obsolete parent or invalid
proposal is refused (3). An unresolved revision chain also makes `plan
status` refuse (3), not answer with zero remaining steps. See the
[record format and trust boundary](../rfcs/2026-12-15-plan-revision.md#recorded-bytes-and-trust-boundary).

## Recorded loop comparison

[`plan compare`](run-graph.md#compare-two-recorded-loop-exits) returns the
`plan-compare` envelope. One indivisible row names `run`, `id` (the full
loop step path) and `gate`. `prior` and `current` each give the body `round`,
KB-relative `splice` event and `evidence` path, `pin` (the receipt's recorded
canonical digest), `outcome` (the bound receipt's `pass`, `fail` or `unknown`,
null if unbound), and `reason`. A missing locator is null. A path without a
verified binding is a lead, not proof: check the source's `reason`.

`subject`, `inputs`, `definition` and `outcome` are each `same`, `changed`
or `unknown`. `reused` is true for the same receipt reference, false for
distinct references and null for an unbound pair. The row's `reason` is
null for a complete comparison. For a gap inspect both source reasons as
well as the row reason. No `same` or `changed` here authorizes a write.

## Loops in `plan status` (from v0.6.0-dev.15)

A loop step's row has `"loop": {"template", "min", "max", "rounds", "exit"}`, where `exit` is `"met"`, `"again"` or `"spent"` when the step's gates were judged (the current or a done step) and `null` otherwise. A step inside a loop round has `"round"` (its round's number) and `"superseded"` (`true` for an earlier round). The first step of a round made by `plan again` has `"until"`: each of the loop step's gates as it stood when the round began, `{"gate", "standing", "evidence"}` (`evidence` only when one stood). The trailer counts `loops` and `spent` when the plan has a loop; `!over-max` on a loop step makes the answer exit 2.

## Paths and next steps (from v0.6.0-dev.49)

`path` ([#312](https://github.com/writfold-dev/writfold/issues/312)) answers under the verb `path`, with the arguments `[from, to, "depth=N", "direction=D"]` and `"rel=R,R"` when `--rel` is given. Each hop is a row of kind `hop`: `id` the link's source, `text` `<rel> <target>`, `path` and `line` the relationship record, `flags` `["against"]` when the walk went against the link, and the `edge` key of an `impact` row (`from` and `to` in the order walked, `rel`, `origin`, `depth`). The trailer has the counts `hops` (when found), `frontier`, `skipped_retired`, `skipped_disputed`, `skipped_inferred` and `examined`, and the string `path`: `found`, `none` or `unknown`. `path` is `none` only with `coverage: "complete"`; `unknown` has `answer: "unknown"` and `reason` `walk-incomplete`, `work-limit` or `path-unchecked`. `context --rel` and `impact --rel` change no key; their arguments gain `rel=R,R` and a note names the relations followed.

`vocab next ID` ([#313](https://github.com/writfold-dev/writfold/issues/313)) answers under the verb `vocab` with the arguments `["next", ID]` (and `run=ID`). A step is a row of kind `step`: `id` the record, `status` `clean`, `on-record` or `either`, `text` `<from> -> <to>`, `path` and `line` the edge in the lifecycle file, and four keys absent on other rows: `from`, `to`, `way` (as `status`) and `note_required` (true only for `on-record`). Its `more` entries are labelled `needs` or `next`. A `needs` entry for a gate has the keys `gate` (`gate:<id>`) and `standing` (`met`, `open` or `unknown`); one for a note has `note` (`required` or `optional`). The trailer has the count `steps`. A record in a final state has `steps: 0` and `answer: "known"`; with no lifecycle `answer` is `"unknown"` and `reason` `no-lifecycle`, `lifecycle-unread` or `state-off-table` (and `no-vocabulary` with no vocabulary).

## Vocabulary (from v0.6.0-dev.42)

With a vocabulary declared under `.writfold/vocabulary/` ([vocabulary](vocabulary.md)), a row of an asset or a relationship whose fit is `misfit` or `untyped` gains the key `vocab`: an array with one object for each place that does not fit, `{"fit", "place", "word", "path", "line"}`. `fit` is `misfit` or `untyped`; `place` is `kind`, `type`, `from`, `to`, `ends` (both ends of a relation with `pairs`, from v0.6.0-dev.90, with `from -> to` as `word`), `state`, `required`, `field` (a declared field's value, with the key as `word`) or `counted` (an asset's count of the ends of a relation with `each_from`, with the relation's name as `word`; only on `vocab check`, `context` and, from v0.6.0-dev.55, the rows of a `find --where` expression with a `fit:` clause; never on other `find` rows); `word` is the word written there; `path` and `line` are the declaration spoken of (`line` is null for a whole directory). The key is absent, not empty, on a row that fits or that no declaration speaks of. The row's `flags` gain `vocab=misfit` or `vocab=untyped`, and its `more` gains one `vocab` continuation per place, with the same `path` and `line`. With no vocabulary, nothing here appears and no row differs.

A write refused by the vocabulary (`record link`, `record asset`) is an error, not a row: exit 3 and the text on stderr, as for every refusal. `record asset` answers with the new asset's row, as `record link` does.

`vocab check --since REV` adds, to a row that left its lifecycle's table since REV, the flag `vocab=off-table`, a `vocab` continuation citing the lifecycle file, and the key `off_table`: `{"fit": "off-table", "place": "state", "word", "path", "line", "why"}`; its trailer gains the number `off-table`. A REV that is not in this clone answers `answer: "unknown"`, `reason: "history-not-local"`.

`vocab` answers rows of kind `kind`, `relation` and `lifecycle` (status `declared` or `built-in`; `invalid` for a file that does not read); a declaration in a namespace has its qualified `id`, `infra/queue`. Its trailer has the counts `kinds` and `lifecycles`, and the strings `relations` (`<declared>+<built-in>`) and `identity` (twelve hex digits). `vocab check` answers the rows that do not fit, and its trailer has `vocabulary` (`conforms`, `misfit` or `unknown`) and the numbers `judged`, `fits`, `misfit`, `untyped` and `free`, then `identity`; from v0.6.0-dev.56 the JSON trailer also has `well_formed`: `yes` when every file read and the proved checker found no fault, `no` when it found one, `unknown` otherwise (it is not in the text trailer). With no vocabulary both answer `answer: "unknown"`, `reason: "no-vocabulary"`.

**Citations of the vocabulary (from v0.6.0-dev.48, [#306](https://github.com/writfold-dev/writfold/issues/306), [#307](https://github.com/writfold-dev/writfold/issues/307)).** `stale` rows of a `kind=vocab` token have the `id` `vocab:<reference>` and, as `status`, the verdict `changed`, `gone`, `unverifiable` or the new `renamed`; the flag of a renamed one is `renamed→<new name>`. `cite make --kind vocab` answers one row of kind `cite` whose `text` is the token. `uses <reference>` answers the rows of the records that cite the declaration, each with a `more` entry labelled `cites` whose `text` is `<id> [<verdict>]` and whose `status` is the verdict; `context <reference>` answers one row of kind `kind`, `relation` or `lifecycle` whose `more` entries are labelled `chain`, `field`, `lifecycle`, `relation`, `records`, `cited` (kinds), `from`, `to`, `lifecycle`, `records` (relations) or `states`, `edge`, `kind` (lifecycles). No key is new on any other row, and the index's extractor is `writfold-kb-extract/3`.

**The normal form (from v0.6.0-dev.47, [#296](https://github.com/writfold-dev/writfold/issues/296)).** `vocab --json` (not `vocab check`) adds the top-level key `vocabulary` beside `rows`, `notes` and `trailer`: the whole vocabulary as one derived document with the schema `writfold-vocabulary/1`. Its keys are `schema`, `identity` (the 64 hex digits whose first twelve are the trailer's `identity`), `whole` (every file of the three directories listed and read), `namespaces`, `kinds`, `relations`, `lifecycles` and `unread` (`{"path", "code"}` for each file that did not read). Every name is qualified and each list is sorted by name. A kind has `name`, `short`, `namespace`, `description`, `is_a`, `chain` (`whole`, `cycle` or `unread`), `ancestors` (nearest first; `null` unless the chain is whole), `lifecycle` (`{"name", "from"}` or `null`), `required` and `fields` (each entry names the kind it `from`; from v0.6.0-dev.90 a field also has `format`, `nullable`, `items` and `to` (qualified kind names), each only where declared; from v0.6.0-dev.90 a relation written with `pairs` has `pairs` (`{"from", "to"}` objects) and no `from` or `to`), `def` and `at`; a relation has `builtin`, `from`, `to` (arrays of kinds, `null` for any), `each_from`, `lifecycle` and `def`; a lifecycle has `states` (`{"state", "final"}`), `edges` (`{"from", "to", "way", "needs"}`, `way` being `clean`, `past` or `either`) and `def`. `def` is 16 hex digits of SHA-256 over the entry's canonical JSON, without `def` and `at`. The document holds no instance counts, so it changes only when a declaration does; it is never paged (the rows still are) and is absent from the text form. With no vocabulary the key is absent. The JSON Schema is on [the vocabulary grammar page](../writfold/vocabulary-grammar.md#the-normal-form).

## Queries (from v0.6.0-dev.49)

`find --where EXPR` and `delta --since REV --where EXPR` ([#311](https://github.com/writfold-dev/writfold/issues/311), [#314](https://github.com/writfold-dev/writfold/issues/314); [the guide](ontology-ladder.md#asking-in-these-words)) answer the usual envelope (`rows`, `notes`, `trailer`) and add nothing to a row's keys except:

- a `find --where` row has `matched_on: "where"` and, in `more`, entries labelled `via` that say why it matched: `{"label": "via", "text": "postgres-database is a database", "path": ".writfold/vocabulary/kinds/postgres-database.toml", "line": 2, "flags": []}` for `is:` (the declaration of the record's own kind; `text` is `kind database` when the kind is the one named), and `{"label": "via", "text": "harbor-api depends-on harbor-db", "path": "inventory/relationships/depends-on__harbor-api__harbor-db.json", "line": 2}` for `out:` and `in:` (the relationship record that made the edge). A negated clause adds no `via`. A `delta --where` row is the `delta` row with the same `via` entries; `section` is `records`;
- the trailer's `counts` gain `matched` (the rows that matched, before the page cut) and `undecided` (the records one clause could not decide: shown nowhere), and `delta --where` also keeps `changed` (every changed path before the expression);
- the trailer's `answer` is `"none"` when no record matched, every file was read and `undecided` is 0 (`coverage: "complete"`, exit 0). It is `"unknown"`, with `reason` `"undecided"` (nothing matched, `undecided` above 0), `"incomplete"` (nothing matched and a record file did not read, or the index is behind) or, for `delta`, `"history-not-local"` (REV is not in this clone), when nothing is shown, exit 2. `"known"` is any answer with a row. A shown row with `undecided` above 0 is `coverage: "partial"`, exit 2; `answer` is then still `"known"`, because the rows are witnesses; read `undecided`.

```json
{"counts": {"matched": 1, "undecided": 1}, "coverage": "partial", "answer": "known", "reason": null, "shown": 1, "omitted": 0, "records_examined": 8, "records_total": 8, "unreadable": 0, "cursor": null}
```

An expression that does not read, or names a kind, relation or field nothing declares, is an error before any query (exit 1, on stderr, the message beginning `--where, column N:`), as for any usage error: it is not a row and not an `answer`. `find` without `--where` has none of these keys.

### The expectation of `find --where --expect` (from v0.6.0-dev.50)

With `--expect none|some` ([#317](https://github.com/writfold-dev/writfold/issues/317); [a query as a gate](gates.md#a-query-as-a-gate-built-in-v060-dev50)) the trailer gains the string key `expect`: `"holds"`, `"violated"` or `"unknown"`. `holds` exits 0 even when `coverage` is `partial` (a match meets `some`, in any universe); `violated` and `unknown` exit 2. The `rows` of a violated `none` are its witnesses. `answer` and `reason` mean what they did without the flag, and `expect` is the verdict a gate takes. Without `--expect` the key is absent.

```json
{"counts": {"matched": 2, "undecided": 0}, "coverage": "complete", "answer": "known", "reason": null, "expect": "violated", "shown": 2, "omitted": 0, "records_examined": 3, "records_total": 3, "unreadable": 0, "cursor": null}
```
