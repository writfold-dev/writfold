# The knowledge base on disk

> **Status:** built in v0.3.0-dev.1; kind declarations (`.writfold/sources/`) built in v0.5.0-dev.1; check receipts (`.writfold/checks/`) and the investigation template of `record investigation` built in v0.5.0-dev.9. Vocabulary definitions (`.writfold/vocabulary/`) built in v0.6.0-dev.42 ([vocabulary](vocabulary.md)). The lookup tiers `normalized`, `prefix` and `heading`, suggestions on an empty answer, the guard log and marks built in v0.6.0-dev.1.

A knowledge base (KB) is a directory holding `inventory/assets/`, normally a Git repository. Writfold finds it, for the command line, a hook and the harness alike, from `--kb DIR`, then `$WRITFOLD_KB`, then the project's `.writfold/kb.toml`, then the nearest KB above the working directory, then `~/kb` (`kb = "path"` in the setting, relative to the Git top-level of the working directory, absolute, or starting with `~/`). The first that is there is used; one that is named (by `--kb`, the variable or the setting) and is no KB is refused, and no later one is tried. This choice is the proved `which::choose` kernel (`Calculus.Which.{first_kb_chosen, named_non_kb_refuses, only_last_created, unreadable_refuses}`, [#1694](https://github.com/writfold-dev/writfold/issues/1694)). A command that falls back to `~/kb` says so on standard error. A hook or a guard does not fall back to `~/kb` ([hooks](hooks.md)): to have its rules everywhere, set `WRITFOLD_KB`. A command that a harness session runs has `$WRITFOLD_KB` set to the session's KB. Outside Git, reads still work and writes are refused.

## The tree

```text
inventory/assets/<id>.json            an asset: a service, store, dashboard (its kind
                                      is your word; declare it in .writfold/vocabulary/)
inventory/relationships/<id>.json     an asset link or a decision dispute
inventory/dossiers/<asset>.md         notes about one asset
proposals/decision/<date>-<slug>/     a decision: proposal.md, gates.json
ktlo/<year>/<ticket>-<slug>.md        a ticket record
investigations/<year>/<date>-<slug>/  an investigation: README.md, evidence/
signatures/<id>.md                    a known failure pattern
corrections/<date>-<slug>.md          a correction record (not a project)
runbooks/<group>/<name>.md            a runbook
runs/<YYYY-MM>/<run-id>/              one run (below; older runs stay at runs/<run-id>/)
<project>/                            any other top-level directory: README.md,
                                      STATUS.md, log/, evidence/
.writfold/                            gates, delivery rules and your vocabulary (below)
```

Every tracked `.md` file is scanned for citation tokens, even when it matches none of these shapes. A JSON file's citations are those its record's fields carry (a relationship's evidence) and, from v0.6.0-dev.53, the `tokens` of a run's artifacts file ([#328](https://github.com/writfold-dev/writfold/issues/328)); before, this line said every `.json` file was scanned, which was never so. Unknown fields are kept and shown, never rejected.

**A repository that is its own KB.** A KB may sit at the root of a code repository. The layout is the same, so every top-level directory outside the names above is a project: a `docs/` holding `research/batch-writes.md` is `project:docs`, with its record at the first file in path order. Give such a directory a `README.md` with a heading to name it, or keep notes under one of the record directories.

## Records

A relationship's index id is `rel:<stem>`, where the stem is its file name without `.json`; an asset's id is its own `id`.

For a [decision dispute](validation.md#reading-an-accepted-decision), check the relationship JSON itself: `"type":"disputes"`, `from`, `to` and the written `status`. An index default of `explicit` cannot supply a missing status; a contradictory `origin` leaves the source uncertain. These files are hand-written, not made by `kb record link` (for assets). Your vocabulary checks still apply.

A ticket, as `writfold kb record ticket HBR-102 --title "Replay too slow" --assets harbor-api,harbor-db` wrote it (the four empty sections are shortened here):

```text
---
ticket: HBR-102
title: Replay too slow
assets: [harbor-api, harbor-db]
status: todo
prs: []
summary: 
created: 2026-11-12
updated: 2026-11-12
promoted_to: 
---

# HBR-102: Replay too slow

## Symptom
## Evidence
## Change
## Outcome
```

A relationship, from `record link depends-on quay-worker harbor-db --evidence …`:

```json
{
  "schema_version": 1,
  "id": "depends-on__quay-worker__harbor-db",
  "type": "depends-on",
  "from": "quay-worker",
  "to": "harbor-db",
  "status": "explicit",
  "evidence": [
    "harbor-api@4be03f7897b691715114a229ab1acc307f5de90f:src/ledger.rs:3-5"
  ],
  "applicability": ""
}
```

An investigation, as `writfold kb record investigation --title "Flush stalls on replicas" --tickets HBR-99 --assets harbor-db --question "Why do replicas stall?"` wrote it in `investigations/2026/2026-11-11-flush-stalls-on-replicas/README.md`, beside an empty `evidence/` (the four empty sections are shortened here):

```text
---
id: 2026/2026-11-11-flush-stalls-on-replicas
title: Flush stalls on replicas
trigger: manual
tickets: [HBR-99]
alerts: []
assets: [harbor-db]
status: open
signatures: []
created: 2026-11-11
updated: 2026-11-11
summary: 
---

# Flush stalls on replicas

## Question

Why do replicas stall?

## Hypotheses
## Checked against
## Scope and limits
## Conclusion
```

A decision is `proposal.md` with front matter (`id`, `kind`, `title`, `status`, `project`, `references`, `decided_by`, `superseded_by` and more) and `##` sections such as Research, Alternatives and Decision log.

**What people call a record** (built in v0.6.0-dev.12, [#41](https://github.com/writfold-dev/writfold/issues/41)). Any Markdown record may list `aliases: [bounce the dock, BTD]` in its front matter. `find` answers an alias in its `exact` tier and through the name tiers, a reference token that is an alias of exactly one record links to it, and `kb lint --records` warns (`alias.collides`) when every word of an alias already appears in another record's ID, title or alias, which is how an alias ends up taking a phrase meant for that record. Assets have carried `aliases` in their JSON since before; the warning is only for the Markdown key.

## A run

```text
runs/2026-11/run-20261112T211025Z-7fe148/
  manifest.json        task, project, mode, created
  writfold-run.json    the run's state (open or closed); key (#244); repo, branch, worktree, base commit; closed* and reopened* keys
  checkpoints/         one create-only "<UTC>-<6 hex>.md" file per checkpoint entry (#1774)
  checkpoint.md        legacy single-file entries from runs created before v0.6.0-dev.91.8.1 (read first when present)
  gates/               one receipt per gate run
  statements/          gate attestations and waivers
  covers/              one row per checklist item judgement (gate cover; v0.5.0-dev.1)
  observed/            one file per look at an outside source (observe; built in v0.5.0-dev.3)
  artifacts/           one file per checkpoint naming what the run made in an attached store
                       (checkpoint --artifact; built in v0.6.0-dev.8); its tokens are
                       citations that stale judges (from v0.6.0-dev.53)
  plan/                one splice-, done- or skip- file per event (writfold-plan-event/1
                       until the first revision; /2 with route thereafter), and one
                       revise-<hex>.json per revision (writfold-plan-revision/1; see run-graph.md)
  plan/templates/      the plan templates a run spliced, kept by digest
  plan/adoptions/      premises adopted on the record (plan repin --premise), one file each
  policy/              pins: the gate and required-step definitions the run adopted
                       (writfold-policy-pin/1; moved by plan repin)
  evidence/<receipt>/  files a gate run retained, by receipt stem (gate retain)
  deliveries/<id>/     candidate.md (or parts/<name>, one file per part of a bundle, built in
                       v0.6.0-dev.43), delivery.json, checks/, statements/,
                       payload.md (the rendered form of a mode that renders one),
                       posts/ (one post-<time>-<hex>.json per recorded post)
  invocations/<id>.json  one file per agent prepare: what a worker was handed, as paths and
                       digests (built in v0.6.0-dev.22; see agents.md)
```

The sidecar is the run's state: when `writfold-run.json` says a `state`, that is the run's state, and the manifest's `state` is read only for a run without one (from v0.6.0-dev.41, [#270](https://github.com/writfold-dev/writfold/issues/270); the proved `runs::state`). A sidecar that is there and cannot be read (not a JSON object, or a `state` that is not a string) makes the run read `other`, flagged `!sidecar-unreadable`, never `open`. A close writes `closed` (the time), `closed_note`, and on the record `closed_incomplete` and `closed_over`; a reopen keeps them and adds `reopened`, `reopened_note` and `reopened_by`.

The worktree is recorded, not created. `writfold-run.json` holds its local path; everything else in a run is free of local paths.

## A citation token

`writfold kb cite make harbor-api src/ledger.rs 3-3` prints a token and writes nothing:

```text
⟦cite kind=code repo=harbor-api rev=4be03f7897b691715114a229ab1acc307f5de90f path=src/ledger.rs L=3-3 blob=b7092119ef98fe68fc5d90f92017676ad9528b8f span=0c70393772e189b9 seen=2026-11-12T21:47Z url=…⟧
```

| Field | Meaning |
|---|---|
| `repo`, `rev`, `path`, `L` | the repository name, full commit, file and line range cited |
| `blob` | the Git blob ID of the file at `rev` |
| `span` | a digest of the cited lines, trimmed, so the lines can be found again after they move |
| `seen`, `ttl` | when it was made; an optional lifetime |
| `dirty` | present only with `--allow-dirty`: a digest of uncommitted bytes |

Other kinds (`web`, `record`, `ticket` and so on) carry a `seen` time and `ttl`, or a record `state` that is compared with the record's current status. A token starting `⟦cite illus` is illustrative and never checked.

**A citation of the vocabulary** (`kind=vocab`, built in v0.6.0-dev.48, [#306](https://github.com/writfold-dev/writfold/issues/306)) pins a kind, a relation, a lifecycle or one part of one by the digest of its normal form, and is checked against the vocabulary, not Git:

```text
$ writfold kb cite make --kind vocab id=lifecycle:service#edge:deprecated->retired
cite vocab:lifecycle:service#edge:deprecated->retired ⟦cite kind=vocab id=lifecycle:service#edge:deprecated->retired def=47373b7f74b3bb69 seen=2026-12-02T08:03Z⟧
```

| Field | Meaning |
|---|---|
| `id` | `<kind\|relation\|lifecycle>:<name>`, then optionally `#field:KEY`, `#state:WORD`, `#edge:A->B`, `#end:from` or `#end:to`; a namespaced name is qualified (`kind:infra/queue`) |
| `def` | 16 hex digits of SHA-256 over the cited entity in the normal form: a whole declaration with its description and what it inherits, a part alone |
| `seen` | when it was made; it does not age the token |

`kb stale` reads it `fresh`, `changed`, `gone`, `renamed→<name>` (exactly one other declaration of the sort has the cited body) or `unverifiable` (two declarations answer the name, the declaration's file does not read, or a file of the sort's directory did not read, so the name may be in it). `kb lint --records` reports a reference that never resolved. The guide has [the whole walk](ontology-ladder.md#citing-the-vocabulary); the strings are on [the grammar page](../writfold/vocabulary-grammar.md#citations). An older binary reads `kind=vocab` as a time-based kind and never ages it, so roll the binary out before the first token.

Every kind other than `code`, `gate`, `record`, `proposal` and `vocab` is checked by time: fresh until `seen` plus its lifetime, `expired` after. **A token without `ttl=` never expires** unless its kind is declared with a default. A KB whose tokens leave out `ttl=` should declare its kinds, one file per kind at the KB root:

```toml
# .writfold/sources/ticket.toml
schema = "writfold-source/1"
kind = "ticket"
freshness = "ttl"
default_ttl = "3d"
required = ["id"]
description = "tracker items"
```

| Key | Meaning |
|---|---|
| `kind` | the kind, equal to the file name; `code`, `gate`, `record`, `proposal` and `vocab` cannot be declared |
| `freshness` | `ttl`: fresh until `seen` plus the lifetime; `immutable`: fresh at any age, without `seen=`; `checked`: asked of an external checker by `stale` ([checkers](checkers.md), built in v0.5.0-dev.2) |
| `default_ttl` | the lifetime of a token without `ttl=`, as `<N>d` or `<N>h`; not allowed with `immutable` or `checked` |
| `required` | fields every token of the kind must carry; a token without one is `unverifiable`, naming the field |
| `description` | free text |
| `checker`, `fields` | `checked` only: the checker's name (`writfold-check-<name>` on `PATH`) and the fields its `make` may write |
| `max_age` | `checked` only, optional, `<N>d` or `<N>h`: a cached checker verdict older than this reads `unverifiable: check-expired` ([checkers](checkers.md#how-old-a-cached-verdict-may-be-max_age), built in v0.5.0-dev.3) |

A token's own `ttl=` wins over `default_ttl`. A kind without a file behaves as described above; `writfold kb stale` adds a note naming each such kind that holds tokens without `ttl=`, with their count, for example `# note: undeclared kinds whose tokens lack ttl= never expire: web (3), wiki (1); a .writfold/sources/<kind>.toml with default_ttl ages them` (built in v0.5.0-dev.3; a note only, verdicts are unchanged). Unknown keys, a wrong `schema` and bad values are refused: `stale` (and every check that judges citations) then exits 3 naming the file, and `kb check` shows it on its `stale` row. Declarations are read from the KB root only, never from a code repository.

`brief`, `context` and `why` show cached verdicts, which only `stale` rewrites, so a new or changed declaration takes effect at the next `writfold kb stale`.

### A citation of a record at a revision

Built in v0.6.0-dev.65 ([#256](https://github.com/writfold-dev/writfold/issues/256)). A `kind=record` (by `path=`) or `kind=proposal` (by `id=`) token may add `blob=`, the Git blob of the record's file as it was read, the same revision a plan step's premise records:

```text
$ git hash-object proposals/decision/2026-03-02-batch-ledger-writes/proposal.md
1e78d437…
Writes are batched ⟦cite kind=proposal id=decision/2026-03-02-batch-ledger-writes state=accepted blob=1e78d437…⟧.
```

`kb stale` reads it `fresh` while the file has that blob and the state is the cited one; `changed` with `revision <old> → <new>` when any byte of the file moved (its `updated:` line too); `changed` with `state a → b` when the state moved, as without `blob=`; `gone` when no record answers; `unverifiable` when the file cannot be hashed here. A row that is not fresh adds `record: ID [STATE]` (the state now, flagged `!stale` when the reading no longer holds), `old:` (the newest commit of this clone that holds the cited revision at the record's path, with the `writfold kb status ID --at COMMIT` that reads it, or `[unresolved]` when no commit here holds it; it never offers the successor's text) and, for a superseded record, `successor:` (the told successor, or `unknown` with why). `why` adds the same lines under a pinned record's `cite:` line. An older binary ignores `blob=` on these kinds and compares the state only.

## Which project a brief is for

`writfold kb brief P` is for project `P` and `brief --all` for the whole KB. With neither, `brief` (and session start) takes the first of these that names anything, strongest first (from v0.6.0-dev.53, [#328](https://github.com/writfold-dev/writfold/issues/328)):

1. **A project directory.** The working directory is under a top-level directory of the KB that is a project: that project.
2. **This repository's assets.** The assets whose `locator` names the repository enclosing the working directory (its declared URL when a remote is at one, else its first remote's; compared by the last two path segments, so `git@host:acme/api.git` and `https://host/acme/api` agree). Exactly one project among their `projects`: that project. Two or more: no home (`answer=unknown reason=no-home`, exit 2), with a note naming them; the KB is never the answer then.
3. **The KB itself.** The working directory is inside the KB but in no project directory, as at the root of a repository that is its own KB: a KB-wide brief, answered (exit 0), with the note `the working directory is in the KB, in no project directory: a KB-wide brief (pass a project to narrow it)`.

Otherwise there is no home: a KB-wide brief, `answer=unknown reason=no-home`, exit 2, and a note saying what would give one. For a repository with a remote it names the declaration, `writfold kb record asset ID --kind K --name NAME --locator <its URL> --projects PROJECT`. Before v0.6.0-dev.53 step 3 did not exist, so `brief` at the root of a KB answered `no-home`. The choice is the proved `home::home` (`proofs/Writfold/Home.lean`), linked to law R's `Calculus.resolve` (`home_implements`): a stronger step that names anything decides alone. Finding the candidates (the index, the clone's remotes) is tested, not proved.

**What a KB-wide brief shows** (from v0.6.0-dev.59, [#339](https://github.com/writfold-dev/writfold/issues/339); [RFC amendment](../rfcs/2026-12-02-brief-home-and-run-artifacts.md#amendment-339-the-kb-wide-briefs-header-and-open-runs-what-stale-found-fresh)). It is headed by the KB, never by a project: its first row is `kb . KB-wide brief: N project(s)` (kind `kb`, ID `.`, the root every path is relative to), and each project record's row follows it, so you see what to pass to narrow it. At the root of a repository that is its own KB, `docs/` is still listed as `project:docs`, by the layout's rule above, but no longer heads the brief. A brief for a project is headed by that project, as before.

**Open runs.** Every brief, KB-wide or for a project, shows the newest run with its last checkpoint entry, then the other open runs in its scope, newest activity first (the order of `runs --open`), one row each: `run ID [open] TASK (checkpoint WHEN) @runs/ID/checkpoint.md:N` (`resume ID` shows the entry). It lists at most five; past that a note counts the rest, ``2 more open run(s) left out of the brief (it lists 5, newest first); `writfold kb runs --open` lists them all`` (with `--project P` for a project's brief). Before v0.6.0-dev.59 only the newest run was shown and the others were left out without a word. How many are listed and left out is the proved `brief::listed` and `brief::left` (`proofs/Writfold/Brief.lean`; listed and left out add up to every open run), linked to law U's `Calculus.remainder`; which runs are open and their order are tested.

## The trailer

Every answer ends with one line:

```text
# coverage=complete records=48/48 shown=9 omitted=0 checked=11 stale=4 unverifiable=5 kb=4ba5227faf95+dirty:21 index=fresh cursor=none q=4b50c68a7933
```

| Field | Meaning |
|---|---|
| `coverage` | `complete`, or `partial` when records were unreadable, a walk hit its depth or nothing matched |
| `records=a/b` | records read, of records present |
| `shown`, `omitted`, `cursor` | rows printed, rows held back by the budget, and the value for `--cursor` to get the rest |
| `stale`, `unverifiable` | cited sources that moved, or could not be checked |
| `kb=<commit>+dirty:N` | the KB commit, and how many KB files have uncommitted changes |
| `index` | `fresh`, `refreshed:N`, `rebuilt`, `behind:N`, or `at` for an answer as of a commit |
| `answer=unknown reason=…` | the KB has no answer; that is not evidence about the world |
| `tracker` | `found`, `none` or `unknown`: whether the commits behind the record (`status`) or the KB's history (`uses <reference>`) name a tracker item; [below](#tracker-items-from-commit-trailers) |

**What a command waits for at the index, at most.** A read waits up to ten seconds behind another process's commit. A command that wants to refresh the index waits half a second for its write lock and then answers from the stored index, `index=behind:N`. A verb that writes opens the index twice and spends one half second on the two ([#1662](https://github.com/writfold-dev/writfold/issues/1662)); when the index cannot show what it wrote, a note names each file written. A guard's hook has [one time for all its waits](hooks.md).

An answer that holds rows back also says so in words, last among its notes ([#943](https://github.com/writfold-dev/writfold/issues/943)):

```text
# note: 11 more rows not shown: continue with --cursor v2.2b35b6ce.3dbb1366.3.fb49d93a, or raise --budget-tokens (120 now)
```

With `cursor=none` no row fitted at that budget, so the note only says to raise it. `resume --packet` cuts its own rows and says so in its own note; there `omitted=0` and `required_omitted` and `optional_omitted` carry the counts.

## Answers as of a commit (`--at`)

`brief`, `context`, `why`, `find`, `status`, `impact`, `path` and `uses` take `--at COMMIT` (from v0.6.0-dev.61, [#43](https://github.com/writfold-dev/writfold/issues/43); [RFC](../rfcs/2026-11-20-links-from-trailers-and-at-commit.md#as-built-v060-dev61-answers-as-of-a-commit)): the answer is the one the KB's files gave at that commit. `COMMIT` is anything Git names a commit by (`v1.2`, `main~3`, a hash). [Comparing loop starts](run-graph.md#compare-two-recorded-loop-exits) with `plan compare` **requires** `--at COMMIT`; no other `plan` command accepts it. The comparison also requires case-sensitive scratch storage so a different filename cannot satisfy a receipt reference. If refused (exit 3), point `TMPDIR` to a case-sensitive directory, such as `/tmp` on WSL.

```text
$ writfold kb find ledger --at v1
decision proposal/decision/2026-03-02-batch-ledger-writes [accepted] Batch ledger writes in the API @proposals/decision/2026-03-02-batch-ledger-writes/proposal.md:5
# note: as of 00913b8e516e: answered from that commit's KB files; no citation verdict is shown (none was judged at 00913b8e516e); `writfold kb stale` checks today's
# coverage=complete records=26/26 shown=1 omitted=0 kb=00913b8e516e index=at cursor=none q=…
```

- **Where it reads.** The KB's files at the commit are read from Git's objects (`ls-tree`, `cat-file`) into a scratch directory under the system's temporary directory and indexed in memory; the directory is removed before the command exits. Nothing is checked out: your work tree, Git's index and the KB's index file are neither read nor written, and uncommitted changes play no part. The trailer reads `kb=<commit> index=at`.
- **Refusals.** A name Git does not resolve to a commit (a typo, or a commit a shallow clone does not hold), or a commit at which the KB root has no `inventory/assets/` (before the KB existed), is refused, exit 3, with no answer. A verb not in the list above refuses the flag (exit 1), and so do `find --where` and `find --each`.
- **Decisions.** [Acceptance and disputes](validation.md#reading-an-accepted-decision) use that tree's decision files, pins and relationships only. There is no evidence summary or penalty for not checking citations there. The historical blob is read without today's Git attributes. A symbolic link at a record path counts as unreadable: neither its target nor its target name supplies record text.
- **No citation verdicts.** An answer as of a commit shows no verdict on a cited source: no `!changed` flag, no `Citations:` line, no `stale=` count, and a `why` citation reads `unchecked`. This machine's cached checks were judged against today's state of the cited repository, and a check receipt committed in the KB was judged when it was written; neither was judged at the commit you asked about. That is law A as of a commit, `Calculus.asOf_needs_commit` ([laws](../writfold/laws.md)); `writfold kb stale` checks today's.
- **Today's parts are left out.** The scratch KB is outside Git, so the parts of an answer about today (the current run, the commits since, the behind-remote line) are not shown. A brief without a project infers its home from the working directory as usual, within the KB.

## Tracker items from commit trailers

"What is the tracker item for Z" is answered from the commits behind a record (from v0.6.0-dev.62, [#31](https://github.com/writfold-dev/writfold/issues/31); [RFC](../rfcs/2026-11-20-links-from-trailers-and-at-commit.md#links-from-history-v060-dev62)). A commit that changed the record's file and carries a counted trailer, `Refs #31` or `Closes: HBR-7`, names that tracker item.

```text
$ writfold kb status decision/2026-05-01-batch
decision proposal/decision/2026-05-01-batch [accepted] Batch ledger writes @proposals/decision/2026-05-01-batch.md:5
  field: status=accepted @proposals/decision/2026-05-01-batch.md:5
tracker #31 outside the KB
  via: trailer 48fba6c9a5a8 Refs: decision: batch writes
tracker HBR-7 [open] HBR-7 Batch the writes @ktlo/2026/hbr-7-batch.md:4
  via: trailer 48fba6c9a5a8 Refs: decision: batch writes
# coverage=complete records=2/2 shown=3 omitted=0 tracker=found kb=ff4527d66edd index=fresh cursor=none q=…
```

- **`status <id>`** adds one `tracker` row per item named, with up to three `via: trailer <commit> <Key>: <subject>` lines. An item that is a KB record (a ticket `HBR-7`) names it; one that is two records is flagged `!ambiguous` and names neither; anything else is `outside the KB`. The trailer gains `tracker=found|none|unknown`.
- **`why`** adds up to three `tracker: <item> via trailer <commit> <Key>` lines to each decision.
- **`uses <reference>`** (`uses '#31'`, `uses HBR-7`) lists the commits of the KB's history whose trailers name it, each with a `touched:` line per record whose file it changed. A reference that is also a record lists these after the record's referrers.
- **Which lines count.** Only trailers: never the subject line, and never prose. A paragraph of the message is a trailer block when every line in it is a trailer, `Key: value`, or `Key value` for a counted key whose value is all references (so `Refs #31` on its own line counts and "Closes the gap between …" does not). The counted keys are `Refs` and `Closes`, in any case; `Fixes: #9` adds nothing until you count `Fixes`. A value is split at commas and spaces; a GitHub issue or pull URL reads as `owner/repo#N`, and a ticket-shaped word is upper-cased (`hbr-7` is `HBR-7`).
- **"None" needs the whole history** (law U, `Calculus.History.no_tracker_needs_whole`, [laws](../writfold/laws.md)). `tracker=none` is said only when every commit behind the record was read. A shallow clone, a walk that stopped at its limit (`WRITFOLD_KB_HISTORY`, default 1000 commits), a counted trailer whose value named nothing readable (`Refs: the design doc`), a KB outside Git, and an unreadable `links.toml` each make it `tracker=unknown`, with a note saying which. An item found is found whatever the walk. The exit code does not change.
- **Never a link.** Nothing read from history is written to the index or counted by the vocabulary: `out:`, `in:`, the counts of `kb vocab check` and `fit:` never see a trailer (`Calculus.History.derived_never_a_record`). Each answer reads Git, so another clone with the same history gives the same rows.
- **As of a commit.** With `--at COMMIT` the walk starts at that commit.
- **Renames.** The walk follows the record's file across renames (`git log --follow`).

**`.writfold/links.toml`** changes the vocabulary; without it the defaults apply:

```toml
schema = "writfold-links/1"
trailers = ["Refs", "Closes"]   # the counted keys, matched in any case
forms = ['#[0-9]+', '[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+#[0-9]+', '[A-Z][A-Z0-9]*-[0-9]+']
```

Each form is a regular expression a whole reference must match. `kb lint` checks the file.

## What a lookup matches

`writfold kb find TEXT` tries every tier below on every query, merges the rows in this order, and shows each record once, under the first tier that found it. The tier is the first word of the row's `match:` line, followed for a name tier by the form that matched (`normalized harbor-api`, `prefix quay-worker`, `heading Failure modes`), and the JSON key `matched_on` ([json](json.md)); a text hit's `match:` line is the first line of the file holding a query word, with its path and line, so the hit can be cited.

| Tier | Over | Notes |
|---|---|---|
| `signature` | signature `match` patterns | with `find --signatures` |
| `exact` | record ID, ticket form (`HBR 101`, `hbr101`), typed prefix, alias, asset locator | assets carry `aliases`, and since v0.6.0-dev.12 any Markdown record may (`aliases:` in its front matter); signatures, investigations and projects answer to their bare names |
| `normalized` | the phrase once case and punctuation are set aside (`harbor api`, `harbor_api` and `HAPI` against `harbor-api` and its alias `hapi`), equal to a record's ID, its ID after the typed prefix, its last `/` segment, its title or an alias | three characters or more; built in v0.6.0-dev.1 |
| `prefix` | each word of the phrase begins a word of one of those names, in order, gaps allowed (`quay work` finds `quay-worker`, `work quay` does not) | two words, or one of four characters or more; fewest words left over first; built in v0.6.0-dev.1 |
| `heading` | a Markdown section's name, equal or by prefix; the row is the file's record (or `doc:<path>`) and its `match:` line cites the section's first line | built in v0.6.0-dev.1 |
| `text` | SQLite FTS5 over ID, title, summary and body, ranked by BM25 (weights 10, 5, 2, 1); every word of the query | diacritics removed; from v0.6.0-dev.11 English words are stemmed (FTS5 `porter`), so `migrating` finds "migrations", and the `match:` line is the body line of the first word FTS5 matched |
| `substring` | the files an FTS5 table of each file's trigrams names, each tested on its stored ID, title and body; the whole query as a substring | three characters or more |
| `typo` | every file's ID and title, by edit distance (a whole name, a word or a run of words) | ID and title only, never the body; one edit, two for queries longer than eight characters. Since v0.6.0-dev.4 no title within that distance is dropped: before, only the 200 files whose bodies best matched the query's trigrams were compared |
| `text-any` | BM25 again, any word of the query | |

Once 50 rows are shown the later tiers do not run: none of their hits could be shown (proved: `find::full`). Which hits become rows is decided in one place, `find::show`, proved in `proofs/Writfold/Show.lean`: at most the limit, each record once, in tier order, under its first hit that passes `--kind` and `--project`. `find --limit N` (1 to 50, built in v0.6.0-dev.11) shows at most N rows, and they are the first N rows of the full answer (`limit_prefix`). Under a limit, a phrase that is a record's own ID (exactly, as its ticket, or without its typed prefix such as `project:`; not an alias) stops after the `exact` tier, with the note `an exact ID: the other tiers were not searched`: its one row is the first row of the full answer (`stop_is_prefix`), and it skips the scans that cannot outrank it. `find --each` takes the same stop, since it shows five rows per query. All of it is computed at query time from the derived index, which holds every file's body and each Markdown section's name and line range; the name tiers add nothing to it. `find --context project=P` (built in v0.6.0-dev.32, [#25](https://github.com/writfold-dev/writfold/issues/25)) changes only the order inside the `exact`, `normalized` and `prefix` tiers: P's records (a `project: P` field, or a path under `P/`) come first, each side in its own order, and such a row's JSON carries `"because": ["project:P"]`. It is a stable partition of each tier's hits (proved: `find::context_order`, `context_same_tier`, `context_stable`, `text_tiers_untouched` in `proofs/Writfold/Context.lean`), so no row is added or dropped, a record still shows under the first tier that found it, and the other tiers keep their order. A strong hit (from `exact`, or the only `normalized` hit) carries up to five `linked:` lines under `--context`: its edges in key order, outgoing then incoming (`← `), each with the line that made it, and `+N more (writfold kb context ID)` for the rest (proved: `find::strong`, `find::neighbours`). They are lines, not rows: `shown`, the ranks and `find --eval` do not change. `P` is an input, never ambient state: the trailer's `q=` digest covers it, and without `--context` every answer is as before. Session start names the project it infers and the flag to pass ([hooks](hooks.md)). A query that finds nothing answers `answer=unknown reason=no-record` with exit 2: absence from the KB is not evidence of absence. From v0.6.0-dev.1 such an answer may list up to three nearest names (an ID, title, alias or section name sharing a trigram with the phrase, more than the `typo` tier's edits away but within half the phrase's length), each a row with status `suggested` and the flag `!suggestion`. A suggestion is not a hit: the answer stays unknown and the exit 2.

## `.writfold/`

When one of these files is wrong, `writfold kb lint` reports every fault with its line and column ([errors](errors.md)).

| File | Defines | Guide |
|---|---|---|
| `.writfold/gates/<id>.toml` | one gate; in the KB root or in the repository it checks | [gates](gates.md) |
| `.writfold/repos/<slug>.toml` | a cited repository's name, URL, mirrors, aliases and line (`writfold-repo/1`, built in v0.6.0-dev.28) | [validation](validation.md#which-commit-is-judged), [assets](assets.md) |
| `.writfold/deliveries/<mode>.toml` | changes to a built-in delivery mode | [delivery-modes](delivery-modes.md) |
| `.writfold/deliveries/deny-<audience>.toml` | references a draft for that audience must not hold | [delivery-modes](delivery-modes.md) |
| `.writfold/deliveries/guard.toml` | publishing commands the guard hook watches | [delivery-modes](delivery-modes.md) |
| `.writfold/deliveries/prose-<set>.toml` | a prose rule set a mode names with `prose` | [delivery-modes](delivery-modes.md#prose-rules) |
| `.writfold/deliveries/vale-<name>.toml` | a Vale profile: the pinned version and the canary line | [delivery-modes](delivery-modes.md#documents-and-vale) |
| `.writfold/vale/<name>/` | your `.vale.ini` and styles for that profile, unchanged; every file is bound | [delivery-modes](delivery-modes.md#documents-and-vale) |
| `.writfold/guards/<id>.toml` | one guard rule (built in v0.5.0-dev.1); in the KB root for every project, or in a repository for that repository only | [hooks](hooks.md#guard-rules) |
| `.writfold/guards.toml` | the guard site file (`writfold-guard-site/1`, built in v0.6.0-dev.30): the posture an undecided event gets and the rules that must load; KB root only | [hooks](hooks.md#failing-open) |
| `.writfold/harness/<id>.toml` | a harness binding (`writfold-harness/1`, built in v0.6.0-dev.30): how another harness's event becomes `writfold-event/1` for `guard check --from-event --harness <id>` | [hooks](hooks.md#any-harness-guard-check) |
| `.writfold/plans/` | plan templates | [run-graph](run-graph.md) |
| `.writfold/vocabulary/kinds/<kind>.toml` | an asset kind your team uses: description, optional `lifecycle` and `required` keys (`writfold-asset-kind/1`, built in v0.6.0-dev.42); KB root only | [vocabulary](vocabulary.md) |
| `.writfold/vocabulary/relations/<relation>.toml` | a relationship type, with the kinds at its ends (`writfold-relation/1`); a file named for a built-in type types it | [vocabulary](vocabulary.md) |
| `.writfold/vocabulary/lifecycles/<lifecycle>.toml` | the states of a kind, the changes between them, those taken only on the record, and the final states (`writfold-lifecycle/1`) | [vocabulary](vocabulary.md#changing-a-state-on-the-record) |
| `.writfold/links.toml` | the tracker vocabulary: which commit trailer keys count and the reference forms (`writfold-links/1`, built in v0.6.0-dev.62); KB root only | [above](#tracker-items-from-commit-trailers) |
| `.writfold/sources/<kind>.toml` | a citation kind's freshness rule, default lifetime and required fields, or its external checker; KB root only | [above](#a-citation-token) |
| `.writfold/checks/<kind>/<time>-<hex>.json` | a check receipt: what a checked kind's checker said about each token in one `kb stale --record` run (built in v0.5.0-dev.9); written once, superseded files removed | [checkers](checkers.md#sharing-verdicts-check-receipts) |

## Knowledge bases not written by Writfold

Writfold reads a KB it did not write, as long as it is Git text in this layout. What that means in practice:

- An accepted decision without `accepted_revision` from an earlier workflow (`workflow_version` absent or 2) still answers `[accepted]`. With no pin to compare, [acceptance](validation.md#reading-an-accepted-decision) is `unavailable` (`legacy`), not `unchanged`. Do not backfill it from today's file. This is the one reading kept for a KB another tool wrote ([#496](https://github.com/writfold-dev/writfold/issues/496), owner decision of 19 December 2026): it is the layout the acceptance test reads, not a shape an earlier Writfold release wrote, and the kernel (`readings::binding`, `Workflow::Earlier`) keeps it on purpose: such a decision is not a partial read.
- Any directory under `runs/` (or under a month folder `runs/<YYYY-MM>/`, from v0.6.0-dev.91.8.1, #1825) holding a `manifest.json` is a run. The directory name is not parsed; the run's ID is the manifest's `run_id`, else the directory name. Runs Writfold creates are placed at `runs/<YYYY-MM>/run-<YYYYMMDDTHHMMSSZ>-<6 hex>/`; runs that already exist at `runs/<run-id>/` stay where they are and keep reading. An older binary that does not know month folders reads `runs/<YYYY-MM>/` as a run directory without a manifest (flagged as not a run); run one version across machines sharing a KB.
- `runs/*/observations/` and `runs/*/receipts/` are skipped.
- Unknown fields, citation kinds and `status` or `state` values are kept and shown as they are, never rejected or rewritten. A file that matches none of the shapes above is still indexed as a document and scanned for citations.
- Records and citations come only from `.md` and `.json` files that Git lists (tracked, or untracked and not ignored); a path with any part starting with `.` is never a record. Writfold reads no database that comes with a KB: its only database is its own index, built from that text, so whatever lives only in another store is not seen.
- A citation of a kind Writfold does not check against Git or the index, without `ttl=`, never expires, unless a kind declaration gives it a default ([above](#a-citation-token)).

## Importing existing material

`record` creates new records at the start of their lifecycle: a decision starts as a `draft`, a ticket as `todo`, and later states each need their evidence. History (accepted decisions, closed tickets, an asset list) is therefore imported by writing files in the layout this page documents, from any script, and then validating them:

```sh
writfold kb index status   # every unreadable file with its reason; exit 2 if any
writfold kb check          # stale citations, the index against a rebuild, gates
```

Review the result as one Git diff and commit it. For new records in bulk (open tickets from a tracker export, say), loop over `record` in a clean work tree and discard the work tree on the first failure: Git is the transaction.

The smallest file each kind needs (more fields are kept and shown; see the examples above):

```text
inventory/assets/harbor-api.json
{"id": "harbor-api", "kind": "service", "name": "Harbor API"}

inventory/relationships/depends-on__harbor-api__harbor-db.json
{"schema_version": 1, "id": "depends-on__harbor-api__harbor-db", "type": "depends-on",
 "from": "harbor-api", "to": "harbor-db", "status": "explicit", "evidence": []}

ktlo/2025/hbr-7-cold-cache.md
---
ticket: HBR-7
title: Cold cache after deploys
assets: [harbor-api]
status: done
created: 2025-03-01
updated: 2025-03-09
---

proposals/decision/2025-04-02-cache-in-front/proposal.md
---
id: decision/2025-04-02-cache-in-front
kind: decision
title: Put a cache in front of the ledger
status: accepted
project: harbor
references: [harbor-api, harbor-db]
decided_by: ops-review
created: 2025-04-02
updated: 2025-04-09
---

investigations/2025/2025-03-01-cold-cache/README.md
---
id: 2025/2025-03-01-cold-cache
title: Cold cache after deploys
tickets: [HBR-7]
assets: [harbor-api]
status: concluded
created: 2025-03-01
updated: 2025-03-09
---

signatures/cold-cache.md
---
title: Cold cache after a deploy
status: confirmed
assets: [harbor-api]
---
```

A ticket's ID is its `ticket:` field; a decision's is `proposal/` and its `id:`; an investigation's is `inv:` and its `id:` (else its directory under `investigations/`); a signature's is `sig:` and its file name. A status outside a kind's vocabulary is kept and flagged `!vocab=unknown`. These six files, committed together, index as six records with no unreadable file and a clean `kb check`.

## A KB that commits what it writes

A KB that has a Git repository of its own can have each write committed ([#1724](https://github.com/writfold-dev/writfold/issues/1724), [RFC](../rfcs/2026-12-26-many-writers-one-kb.md), model `spec/KbCommit.tla`). The switch is `.writfold/kb.toml` at the KB root:

```toml
schema = "writfold-kb/1"
commit = "each-write"
```

`kb init` writes it for a KB it creates in a repository that holds nothing else yet. In an existing KB you write it yourself; `kb lint` says so once, and Writfold never adds it. It is refused where the KB root is below the repository's root. Where it stands, nobody runs `git add` or `git commit` in the KB after a write.

- **One commit per write verb**, of the files that verb wrote and nothing else, made before the write lock is given back. The author is your Git identity, the subject `kb: <verb> <id>`, the trailers `Writfold-Verb`, `Writfold-Run` and `Writfold-Session`. The answer says `committed <hash> kb: ...`, or `written, not committed: <reason>`; the exit code is that of the write.
- **No hook runs and nothing is signed**, whatever your configuration says (`sign = true` is refused: signed commits are not built). Nothing is pushed or fetched.
- **What is yours stays yours.** A file with a change of yours that you staged, or had open before the write or made after it, is written and not committed. So is a file Git ignores or one that belongs to another repository.
- **What could not be committed is committed by the next write**, under its own message with `Writfold-Recovered: true`: after a detached `HEAD`, an open merge, rebase, cherry-pick, revert or bisect, an index held by another Git, or a writer that was stopped. A write stopped between two files is committed as `(part: N of M files of an unfinished write)`. `brief` and `kb lint` name what is left and every part.
- **A `HEAD` detached while the commit was being made** takes the commit with it. It is kept under `refs/writfold/kept/<id>`, and the answer gives the `git cherry-pick` that brings it onto your branch.
- **Ten writers in one clone** wait for each other (up to 30 seconds for the lock) and share no commit.
- **A gate whose subject is this KB** answers `unknown` when another writer's commit lands while its command runs, because the command could read `HEAD` and the log: the note names the move, so run the gate again ([#1859](https://github.com/writfold-dev/writfold/issues/1859)).

A hundred writes are a hundred commits. `git log --oneline` shows one line each; `git log --author` or `--grep='^Writfold-Run: <run>'` narrows it.

## Tracked and local

Everything above is tracked text. Local state lives in the KB repository's Git directory under `writfold/` and is never committed:

```text
kb-index-<root>-<build>.current        one line: the name of the current index file
kb-index-<root>-<build>.<gen>.sqlite   the derived index; each rebuild is a new file, and the old one is removed
kb-index-<root>.build.lock             held by the one process that builds the index
kb-index-<root>.sqlite                 the index of v0.6.0-dev.90.2 and older; removed by a rebuild once unused for 7 days
.kb-tmp-*                              a build not yet in place; removed by the next process that builds
.kb-scratch-*                          a check's own copy; removed by the check, else by a rebuild after 7 days
current-run             the shared current-run pointer: the run last made current on this clone
current-run.d/          a current run per session (session-<id>) and per work tree (tree-<hex>),
                        read before the shared pointer (hooks guide, "The current run")
repos                   "<name> <path>" lines: where local clones are
drafts/<session>.json   checkpoint drafts kept by the hooks (and the Stop nudge's `nudged` flag)
marks/<name>.json       `kb delta` baselines: HEAD and the dirty files' blob IDs (session start
                        takes one per session); removed after 30 days
guard-log.jsonl         what this machine's guard hook decided for audit rules, refusals and
                        passes on a waiver (guard-log.1.jsonl after 4 MiB); mode 0600
sessions/<id>.jsonl     what the harness reported each session did, one line per call, when a guard
                        rule requires saw: (#186; local, mode 0600, never committed)
proposals/<id>.json     pending proposals: record calls not yet made
uncommitted/<id>.json   in a KB that commits: a write that is not in a commit yet
parts/, kept/           in a KB that commits: the parts committed, and the commits
                        kept off a branch, each a line `brief` and `kb lint` show
gates/                  command output tails and artifacts
staging/, kb-write.lock the write protocol's working files
```

The current run is resolved per session, then per work tree, then from the shared pointer: [hooks, the current run](hooks.md#the-current-run-per-session-and-per-work-tree) (built in v0.6.0-dev.6).

The index file also keeps two caches outside the index proper, so neither is rebuilt with it nor moves its pin: cached citation verdicts (`cite_checks`, written by `stale`) and what each attached store's `README.md` files claim at the commit read (`store_material`, `store_material_at`, from v0.6.0-dev.10, written by `context` and `uses`; [stores](stores.md#material-behind-a-record)). An earlier binary ignores them.

It vanishes with the clone. The index can always be rebuilt from the tracked files (see [validation](validation.md)).

## What each verb writes

Built in v0.6.0-dev.35 ([#230](https://github.com/writfold-dev/writfold/issues/230)). One row per verb and flag form `kb help` lists: whether it writes tracked files, whether it keeps local state under the KB's Git directory (the list above), and what it runs besides Git. No form uses the network. A verb whose name reads as a read can write: `deliver check` writes `payload.md` and a check receipt. The table is generated from `crates/writfold-app/src/kb/effects.rs`; a test prints `EFFECT_COVERAGE judged=N declared_out=M remainder=0 of K`, runs every `never` row's example on a fixture clone and checks that `HEAD` and `git status --porcelain --untracked-files=all` are unchanged, and does the same for each hook event. A verb added later adds its row in the same commit.

<!-- effects:begin -->
| Form | Tracked files | Local state | Runs | Held by |
|---|---|---|---|---|
| `brief` | never | index | no | `writfold kb brief harbor` leaves `HEAD` and `git status` unchanged |
| `context` | never | index | no | `writfold kb context harbor-api` leaves `HEAD` and `git status` unchanged |
| `why` | never | index | no | `writfold kb why harbor-api` leaves `HEAD` and `git status` unchanged |
| `status` | never | index | no | `writfold kb status harbor-api` leaves `HEAD` and `git status` unchanged |
| `status --set` | always | index | no | declared out: a write by design: it records the state |
| `find` | never | index | no | `writfold kb find flush` leaves `HEAD` and `git status` unchanged |
| `find --where` | never | index | no | `writfold kb find --where state:active` leaves `HEAD` and `git status` unchanged |
| `find --each` | never | index | no | `writfold kb find --each flush stall` leaves `HEAD` and `git status` unchanged |
| `find --eval` | never | index | no | `writfold kb find --eval` leaves `HEAD` and `git status` unchanged |
| `path` | never | index | no | `writfold kb path harbor-api harbor-db` leaves `HEAD` and `git status` unchanged |
| `impact` | never | index | no | `writfold kb impact harbor-api` leaves `HEAD` and `git status` unchanged |
| `impact --manifest` | the file named | index | no | declared out: writes the file the caller names, which a scope gate retains |
| `uses` | never | index | no | `writfold kb uses harbor-api` leaves `HEAD` and `git status` unchanged |
| `timeline` | never | index | no | `writfold kb timeline harbor-api` leaves `HEAD` and `git status` unchanged |
| `stale` | never | index | checkers | `writfold kb stale` leaves `HEAD` and `git status` unchanged |
| `stale --record` | with --record | index | checkers | declared out: a write by design: .writfold/checks/ |
| `repos` | never | index | no | `writfold kb repos` leaves `HEAD` and `git status` unchanged |
| `index status` | never | index | no | `writfold kb index status` leaves `HEAD` and `git status` unchanged |
| `index rebuild` | never | index | no | `writfold kb index rebuild` leaves `HEAD` and `git status` unchanged |
| `index verify` | never | index | no | `writfold kb index verify` leaves `HEAD` and `git status` unchanged |
| `index check` | never | index | no | `writfold kb index check` leaves `HEAD` and `git status` unchanged |
| `check` | never | index | checkers | `writfold kb check` leaves `HEAD` and `git status` unchanged |
| `export` | never | index | no | `writfold kb export` leaves `HEAD` and `git status` unchanged |
| `init` | always | no | no | declared out: a write by design: it makes a KB |
| `init --dry-run` | never | no | no | `writfold kb init --dry-run` leaves `HEAD` and `git status` unchanged |
| `migrate` | always | yes | no | declared out: a write by design: writes .writfold/kb.toml and updates sidecars |
| `migrate --dry-run` | never | no | no | `writfold kb migrate --dry-run` leaves `HEAD` and `git status` unchanged |
| `sync` | always | yes | no | declared out: a write by design: fetches, merges and pushes the KB |
| `policy` | never | index | no | `writfold kb policy` leaves `HEAD` and `git status` unchanged |
| `policy --paths` | never | index | no | `writfold kb policy --paths unit` leaves `HEAD` and `git status` unchanged |
| `policy --use` | never | index | no | `writfold kb policy --use` leaves `HEAD` and `git status` unchanged |
| `vocab` | never | index | no | `writfold kb vocab` leaves `HEAD` and `git status` unchanged |
| `vocab check` | never | index | no | `writfold kb vocab check` leaves `HEAD` and `git status` unchanged |
| `vocab check --since` | never | index | no | `writfold kb vocab check --since HEAD` leaves `HEAD` and `git status` unchanged |
| `vocab next` | never | index | no | `writfold kb vocab next harbor-api` leaves `HEAD` and `git status` unchanged |
| `vocab fmt` | always | no | no | declared out: a write by design: formats .writfold/vocabulary/*.vocab |
| `vocab fmt --check` | never | no | no | `writfold kb vocab fmt --check` leaves `HEAD` and `git status` unchanged |
| `vocab fmt --stdout` | never | no | no | `writfold kb vocab fmt --stdout` leaves `HEAD` and `git status` unchanged |
| `lint` | never | no | no | `writfold kb lint` leaves `HEAD` and `git status` unchanged |
| `agent inspect` | never | index | no | `writfold kb agent inspect reviewer` leaves `HEAD` and `git status` unchanged |
| `agent prepare` | always | index | no | declared out: a write by design: an invocation record and the package |
| `runs` | never | index | no | `writfold kb runs` leaves `HEAD` and `git status` unchanged |
| `runs --idle` | never | index | no | `writfold kb runs --idle 7d` leaves `HEAD` and `git status` unchanged |
| `delta --mark` | never | yes | no | `writfold kb delta --mark effects` leaves `HEAD` and `git status` unchanged |
| `delta --since-mark` | never | yes | no | `writfold kb delta --since-mark effects` leaves `HEAD` and `git status` unchanged |
| `delta --since` | never | index | no | `writfold kb delta --since HEAD` leaves `HEAD` and `git status` unchanged |
| `delta --since --where` | never | index | no | `writfold kb delta --since HEAD --where state:active` leaves `HEAD` and `git status` unchanged |
| `resume` | never | index | no | `writfold kb resume` leaves `HEAD` and `git status` unchanged |
| `resume --here` | never | yes | no | `writfold kb resume --here` leaves `HEAD` and `git status` unchanged |
| `resume --packet` | never | index | no | `writfold kb resume --packet` leaves `HEAD` and `git status` unchanged |
| `guard status` | never | index | no | `writfold kb guard status` leaves `HEAD` and `git status` unchanged |
| `guard check` | never | index | no | `writfold kb guard check shell ls` leaves `HEAD` and `git status` unchanged |
| `guard record` | never | yes | no | `writfold kb guard record shell ls --session effects` leaves `HEAD` and `git status` unchanged |
| `guard log` | never | yes | no | `writfold kb guard log` leaves `HEAD` and `git status` unchanged |
| `guard selftest` | never | no | no | `writfold kb guard selftest` leaves `HEAD` and `git status` unchanged |
| `checkpoint` | always | yes | no | declared out: a write by design: the run's checkpoint |
| `record ticket` | always | index | no | declared out: a write by design: a record |
| `record decision` | always | index | no | declared out: a write by design: a record |
| `record link` | always | index | no | declared out: a write by design: a record |
| `record asset` | always | index | no | declared out: a write by design: a record |
| `record investigation` | always | index | no | declared out: a write by design: a record |
| `cite make` | never | no | checkers | `writfold kb cite make demo-service src/lib.rs 1-1` leaves `HEAD` and `git status` unchanged |
| `observe` | always | index | no | declared out: a write by design: an observation in the run |
| `snapshots check` | never | no | no | `writfold kb snapshots check --store missing --report r.json --owed o.txt` leaves `HEAD` and `git status` unchanged |
| `snapshots check --out` | the file named | no | no | declared out: writes check.json at the path the caller names, which a crawl gate retains |
| `checker list` | never | no | checkers | `writfold kb checker list` leaves `HEAD` and `git status` unchanged |
| `propose` | with --tracked | yes | no | `writfold kb propose ticket HBR-900 --title Effects --session effects` leaves `HEAD` and `git status` unchanged |
| `proposals list` | never | yes | no | `writfold kb proposals list` leaves `HEAD` and `git status` unchanged |
| `proposals show` | never | yes | no | `writfold kb proposals show p1` leaves `HEAD` and `git status` unchanged |
| `proposals accept` | always | yes | no | declared out: a write by design: it replays a record call |
| `proposals drop` | with --tracked | yes | no | `writfold kb proposals drop p1` leaves `HEAD` and `git status` unchanged |
| `report draft` | never | yes | no | `writfold kb report draft --about harness --kind bug --title t --expected e --got g` leaves `HEAD` and `git status` unchanged |
| `reports list` | never | yes | no | `writfold kb reports list` leaves `HEAD` and `git status` unchanged |
| `reports show` | never | yes | no | `writfold kb reports show 6fd127da8bd32979` leaves `HEAD` and `git status` unchanged |
| `reports drop` | never | yes | no | `writfold kb reports drop 6fd127da8bd32979` leaves `HEAD` and `git status` unchanged |
| `reports sent` | never | yes | no | `writfold kb reports sent 6fd127da8bd32979 --ref x` leaves `HEAD` and `git status` unchanged |
| `gate run` | always | index | gate command | declared out: a write by design: a receipt in the run |
| `gate status` | never | index | no | `writfold kb gate status` leaves `HEAD` and `git status` unchanged |
| `gate verify` | never | index | gate command | declared out: needs a receipt; it re-runs the recorded argv in a scratch work tree |
| `gate attest` | always | index | no | declared out: a write by design: a statement |
| `gate waive` | always | index | no | declared out: a write by design: a waiver |
| `gate set-aside` | always | index | no | declared out: a write by design: a set-aside statement |
| `gate cover` | always | index | no | declared out: a write by design: a cover row |
| `gate lines` | never | index | no | `writfold kb gate lines` leaves `HEAD` and `git status` unchanged |
| `deliver modes` | never | index | no | `writfold kb deliver modes` leaves `HEAD` and `git status` unchanged |
| `deliver prepare` | always | index | no | declared out: a write by design: a candidate |
| `deliver check` | always | index | script gates | declared out: a write by design: payload.md and a check receipt |
| `deliver attest` | always | index | no | declared out: a write by design: a statement |
| `deliver waive` | always | index | no | declared out: a write by design: a waiver |
| `deliver withdraw` | always | index | no | declared out: a write by design: a withdrawal |
| `deliver payload` | never | index | no | `writfold kb deliver payload` leaves `HEAD` and `git status` unchanged |
| `deliver posted` | always | index | no | declared out: a write by design: a posted statement |
| `deliver match` | never | index | no | `writfold kb deliver match --from README.md` leaves `HEAD` and `git status` unchanged |
| `deliver status` | never | index | no | `writfold kb deliver status` leaves `HEAD` and `git status` unchanged |
| `handoff check` | never | index | no | `writfold kb handoff check --policy HEAD --candidate HEAD` leaves `HEAD` and `git status` unchanged |
| `handoff receive` | always | index | gate command | declared out: a write by design: the receiver's run and its receipts |
| `catalog diff` | never | index | no | `writfold kb catalog diff assets` leaves `HEAD` and `git status` unchanged |
| `catalog check` | never | index | no | `writfold kb catalog check` leaves `HEAD` and `git status` unchanged |
| `plan set` | always | index | no | declared out: a write by design: the run graph |
| `plan use` | always | index | no | declared out: a write by design: the run graph |
| `plan status` | never | index | no | `writfold kb plan status` leaves `HEAD` and `git status` unchanged |
| `plan revise` | always | index | no | declared out: a write by design: the run graph |
| `plan compare` | never | no | no | `writfold kb plan compare fix#1/converge --gate unit --round 3 --run run-example --at HEAD` leaves `HEAD` and `git status` unchanged |
| `plan again` | always | index | no | declared out: a write by design: the run graph |
| `plan advance` | always | index | no | declared out: a write by design: the run graph |
| `plan skip` | always | index | no | declared out: a write by design: the run graph |
| `plan repin` | always | index | no | declared out: a write by design: the run's pin, or a premise adoption |
| `hook session-start` | never | yes | no | `writfold kb hook session-start` leaves `HEAD` and `git status` unchanged |
| `hook user-prompt-submit` | never | yes | no | `writfold kb hook user-prompt-submit` leaves `HEAD` and `git status` unchanged |
| `hook pre-compact` | never | yes | no | `writfold kb hook pre-compact` leaves `HEAD` and `git status` unchanged |
| `hook post-compact` | never | yes | no | `writfold kb hook post-compact` leaves `HEAD` and `git status` unchanged |
| `hook stop` | never | yes | no | `writfold kb hook stop` leaves `HEAD` and `git status` unchanged |
| `hook session-end` | never | yes | no | `writfold kb hook session-end` leaves `HEAD` and `git status` unchanged |
| `hook pre-tool-use` | never | yes | no | `writfold kb hook pre-tool-use` leaves `HEAD` and `git status` unchanged |
| `hook post-tool-use` | never | yes | no | `writfold kb hook post-tool-use` leaves `HEAD` and `git status` unchanged |
| `hook post-tool-use-failure` | never | yes | no | `writfold kb hook post-tool-use-failure` leaves `HEAD` and `git status` unchanged |
| `hook subagent-start` | never | yes | no | `writfold kb hook subagent-start` leaves `HEAD` and `git status` unchanged |
| `hook subagent-stop` | never | yes | no | `writfold kb hook subagent-stop` leaves `HEAD` and `git status` unchanged |
| `hook interrupt` | never | yes | no | `writfold kb hook interrupt` leaves `HEAD` and `git status` unchanged |
<!-- effects:end -->

## Migrating an existing KB (`kb migrate`)

Run `writfold kb migrate [--dry-run]` once per KB:

- In a repository of the KB's own it writes `.writfold/kb.toml` with `commit = "each-write"`, `proposals = "tracked"`, and `push = "never"`; in a repository that holds code it writes `commit = "none"`.
- It moves each run's `"worktree"` path out of tracked `writfold-run.json` into the local binding `<git dir>/writfold/worktrees/<run-id>`, so no tracked file holds a machine-specific absolute path.
- It replaces the legacy `.writfold/proposals/.tracked` marker with `proposals = "tracked"` in `.writfold/kb.toml`.
- It rewrites no checkpoint entry, no receipt, no plan event, and no run state; all readers read both older and newer forms.

What to keep in mind once `commit = "each-write"` is on:

- Nobody runs `git add` or `git commit` in the KB for Writfold's own writes.
- A push by itself is a decision made once in `.writfold/kb.toml` (`push = "never"` by default).
- All machines working on one KB should run one version (an older binary ignores `checkpoints/` and `runs/<YYYY-MM>/`).
- A KB inside a code repository keeps `commit = "none"` so commits remain a person's.

## A copied or restored KB

Git's index stores each file's inode and change time. A copy or a restore changes both, so every `git status` that may not write the index compares the content of every file, and every `writfold kb` command and guard hook does that with it ([#1475](https://github.com/writfold-dev/writfold/issues/1475)). `writfold kb index status` then says `git-stat: stale`, comparing what Git compares (`core.checkStat`, `core.trustctime`, as the repository's own configuration has them). Run `git update-index -q --refresh` there once; any `git status` or `git add` does the same. The harness does it when a session starts, where the Git directory can be written and no `index.lock` is there, and says so. The session waits two seconds for it at most; one that takes longer is left to finish, and a line says so: a Git write meanwhile can find the index locked.

## Git filters and line ends

`writfold kb` reads which KB files changed, and hashes them, with every filter that the Git configuration names switched off, `required` ones too, so reading a KB runs no program ([#1440](https://github.com/writfold-dev/writfold/issues/1440)). A KB file under a filter (`.gitattributes`) is therefore compared as it lies on disk. One that was written again since its checkout can show as changed (`+dirty`) when only the filter would have made it equal; it is never read as other content than the file holds. Keep KB files out of filters. Line-end conversion (`core.autocrlf`, `text`, `eol`) is Git's own and stays as before.
