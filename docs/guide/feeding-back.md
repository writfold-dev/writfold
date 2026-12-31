# Feeding the knowledge base

> **Status:** built in v0.3.0-dev.1; `record investigation` and check receipts built in v0.5.0-dev.9; proposals, the backfill and reflection checks, required steps spliced into every run and the `writfold:evaluate` skill built in v0.4.0-dev.1; concluding an investigation built in v0.5.0-dev.1; a decision's `accepted`, `applied` and `verified` states built in v0.5.0-dev.2; tracked proposals built in v0.5.0-dev.3. `kb delta`, closing runs and `runs --idle` built in v0.6.0-dev.1.

Reading the knowledge base (KB) is half of the loop. The other half is what each stage of the work writes back, so that the next session starts from more than this one did. This page follows one piece of work through the four stages and says, for each thing written: which verb writes it, where it lands, and who commits it.

## The rule for every write

A write changes files in the KB's work tree and stops there. It never stages, commits or pushes. The answer ends with:

```text
# note: written to the work tree; commit it to share it
# coverage=complete records=31/31 shown=2 omitted=0 kb=4ba5227faf95+dirty:3 index=refreshed:3 cursor=none q=bcaf6baf8b52
```

Until it is committed and pushed, a record exists on this machine only. From v0.6.0-dev.38 session start says so (`KB has … ; they exist on this machine only until you commit and push.`), and a stop rule can require `kb.published` so a session does not end with records nobody else can read ([hooks](hooks.md)). On another machine, a citation of a record that never arrived reads `!dangling`.

`+dirty:3` is the count of uncommitted KB files. You, or the agent when you ask it to, review the diff and commit the KB like any other repository. Until then the records exist on this machine only.

Each write is atomic: after a kill at any step the file holds its old bytes or its complete new bytes. A write is refused (exit 3) when the ID or path already exists, when the file changed since it was read, when the run is closed or when an asset it names is unknown.

## Stage by stage

| Stage | What is written | Verb | Where it lands | Who commits |
|---|---|---|---|---|
| Research | a citation token for lines of code | `cite make <repo> <path> <a-b>` | printed only; paste it into a record | whoever commits that record |
| Research | a link between two assets, with its evidence | `record link <type> <from> <to> --evidence …` | `inventory/relationships/` | you |
| Research | an asset (built in v0.6.0-dev.42, [#277](https://github.com/writfold-dev/writfold/issues/277)) | `record asset <ID> --kind K --name TEXT [--owner O] [--lifecycle STATE] [--locator L] [--projects a,b] [--aliases a,b] [--notes TEXT]` | `inventory/assets/` | you |
| Research | a ticket | `record ticket <ID> --title …` | `ktlo/<year>/` | you |
| Research | an investigation, `open`, with empty Question, Hypotheses, Checked against, Scope and limits and Conclusion sections (built in v0.5.0-dev.9) | `record investigation --title T [--trigger TEXT] [--tickets a,b] [--assets a,b] [--alerts a,b] [--signatures a,b] [--summary S] [--question TEXT]` | `investigations/<year>/<date>-<slug>/` | you |
| Plan | a run: task, project, repository, branch, worktree, base commit | `checkpoint --new-run --project P --task T --note TEXT` | `runs/<id>/` | you |
| Plan | a decision, as a draft | `record decision --title … --target-source …` | `proposals/decision/<date>-<slug>/` | you |
| Execute | a checkpoint entry | `checkpoint --note TEXT` | `runs/<id>/checkpoint.md` | you |
| Execute | a gate receipt | `gate run <id>` | `runs/<id>/gates/` | you |
| Execute | a statement | `gate attest`, `gate waive` | `runs/<id>/statements/` | you |
| Execute | a checklist item's cover row (v0.5.0-dev.1) | `gate cover <gate> <item> …` | `runs/<id>/covers/` | you |
| Execute | an observation: one look at an outside source and how it went (built in v0.5.0-dev.3) | `observe --source KIND --locator TEXT --status STATUS [--for GATE.ITEM]` | `runs/<id>/observed/` | you |
| Execute | a check receipt: what a checked kind's checker said, readable by clones without it (built in v0.5.0-dev.9) | `stale --record` | `.writfold/checks/<kind>/` | you |
| Deliver | the exact draft, and a receipt per check | `deliver prepare`, `deliver check` | `runs/<id>/deliveries/<id>/` | you |
| Wrap up | a state change | `status <id> --set STATE` | the record's front matter, or the run's `writfold-run.json` | you |
| Wrap up | a proposal: a `record` call not yet made | `propose ticket\|decision\|link\|investigation …` | the local queue, `<git dir>/writfold/proposals/`, or with `--tracked` the work tree's `.writfold/proposals/` | nobody until accepted; `proposals accept` then writes the record |

Three things are local and never committed: checkpoint drafts kept by the Claude Code hooks, until `checkpoint --from-draft <session>` turns one into an entry ([hooks](hooks.md)); pending proposals, until one is accepted (below), unless they are tracked; and command output tails from `gate run`.

## Research: from a search to a record

Search the code with any tool you like. For the lines a conclusion rests on, `cite make` prints a citation token pinned to the commit, path, line range and the span's digest; it writes nothing:

```sh
writfold kb cite make harbor-api src/ledger.rs 3-5
```

Runs recorded before 16 November 2026 may also hold retrieval receipts (`runs/<id>/retrievals/`) and edit receipts (`runs/<id>/edits/`), written by tools removed on 21 November 2026. Since v0.6.0-dev.19 nothing reads them: `resume` does not list them, a checklist row citing one reads `unresolved`, and they do not count towards `research.backfilled` (pre-alpha: no readers for retired formats, [#105](https://github.com/writfold-dev/writfold/issues/105)).

What the agent concludes, it writes down, with the evidence attached:

```sh
writfold kb record link depends-on quay-worker harbor-db \
    --evidence harbor-api@4be03f7897b691715114a229ab1acc307f5de90f:src/ledger.rs:3-5
writfold kb record ticket HBR-102 --title "Replay too slow" --assets harbor-api,harbor-db
```

A token pasted into any tracked Markdown file is found by the index and re-checked by `kb stale` from then on.

**Writes under a vocabulary** (built in v0.6.0-dev.42, [#277](https://github.com/writfold-dev/writfold/issues/277)). When `.writfold/vocabulary/` declares kinds, relations or lifecycles, the writes that make an asset or a relationship judge it as a read would, and refuse (exit 3, nothing written, the declaration's file and line cited) what a read would flag `!vocab=misfit` or `!vocab=untyped` (the whole story, with real output, is in [vocabulary](vocabulary.md)):

```sh
writfold kb record link hosts harbor-db harbor-api
# refused: hosts takes from = cluster, and harbor-db is a database (.writfold/vocabulary/relations/hosts.toml:4)
writfold kb record asset dock-2 --kind cluster --name "Dock 2"
# asset dock-2 [active] Dock 2 @inventory/assets/dock-2.json:5
writfold kb record asset tide-2 --kind dashboard --name "Tide 2"
# refused: kind "dashboard" is not declared (cluster, database, service, team); add .writfold/vocabulary/kinds/dashboard.toml or use a declared kind
```

`record link TYPE` takes the built-in ten types and the declared relations; `--status` takes the relation's lifecycle states when it names one, else the built-in five. `record asset` writes the first state of the kind's lifecycle (else `active`) unless `--lifecycle` says one, and refuses an undeclared kind, a missing `required` key and a state outside the list. With no vocabulary every kind is written and nothing else differs. The file written is the one a hand-written asset or relationship is.

## Plan and execute: the run

```sh
writfold kb checkpoint --new-run --project harbor --task "Retry ledger connections" \
    --note "Plan: wrap every open(url()) in with_retry; gate unit; PR comment for harbor#42."
writfold kb checkpoint --note "Retry applied in ledger.rs and audit.rs. Next: commit and post."
```

The first command starts the run and makes it the current one; later `checkpoint`, `gate` and `deliver` calls use it without `--run`. A note equal to the previous entry is refused, so re-running after a crash never duplicates an entry.

**One open run per key** (built in v0.6.0-dev.38, [#244](https://github.com/writfold-dev/writfold/issues/244)). `--new-run --key K` names the work a run is for (one line, 1 to 200 characters, no control character, compared byte for byte; written to the run's `writfold-run.json` as `key`). With no open run carrying the key, the run is created. With one, no run is created: it becomes this session's current run, the note is appended unless its last entry already holds it, and the answer says `run … is already open for key K; no run was created` (exit 0), so a retried or repeated start is safe. With two or more (two clones each opened one, then merged) it is refused, exit 3, naming each as `!duplicate-key`; close all but one. A closed run with the key does not count and is named in a note. The check is made again under the write lock before the run directory is renamed into place, so two writers at once make one run ([`spec/RunKey.tla`](../../spec/RunKey.tla)). The decision is the proved `runs::keyed` (law R). `writfold kb runs --key K` lists the key's runs, and run rows carry `key=`. Without `--key`, a note names an open run with the same project and task text and how to continue it (`resume RUN --here`).

Every run write needs a run. `checkpoint --note`, `gate run|cover|attest|waive`, `observe` and `deliver` without `--run` use the current run; with no current run they are refused (exit 3, nothing written) with `no current run: pass --run ID, or start one`. A closed run is refused the same way. The current run is this session's (`$WRITFOLD_SESSION`), else this work tree's, else the clone's shared one, so parallel sessions on one clone each write to their own run ([hooks, the current run](hooks.md#the-current-run-per-session-and-per-work-tree); built in v0.6.0-dev.6). `writfold kb resume <run> --here` makes an existing open run current for this session and work tree without writing a tracked file.

**Continuing on another machine ([#420](../rfcs/2026-12-14-run-bound-commands.md)).** A clone carries the run history, not your local pointers. `kb resume` says what selected the run: your explicit name, the local pointer, newest activity in the inferred project (even if closed), or the newest non-closed run. For a closed result, list the alternatives with `writfold kb runs --open`. A read does not attach you to any of them. Use `writfold kb resume ID --here` to do that deliberately.

The run-specific commands in the handover, gate, plan and delivery rows include `--run ID`, even for the current run. Keep it when copying a command. In the same KB and repository, an intervening pointer change cannot send that write to a different run. If the named run is now closed the write is refused. This does not select a different KB or pin the working directory. Replace `WHO`, `TEXT` and other placeholders; read a two-part suggestion as two commands, not a shell script.

**The handover packet** (built in v0.6.0-dev.19, [#109](https://github.com/writfold-dev/writfold/issues/109)). `writfold kb resume [<run>] --packet [--budget-tokens N]` gives `resume`'s rows for a fresh session, ordered and cut to the budget. Required rows come first: the run, its plan position, gates not met, deliveries not ready, unconfirmed drafts, the newest checkpoint and anything that did not read. Then come the optional rows: gates already met, coverage and rechecks, artifacts and proposals. The packet is the longest prefix that fits, and the trailer adds `required=N required_omitted=N optional_omitted=N packet=complete|partial`. A required row that does not fit is `answer=unknown reason=budget` (exit 2). An input that did not read makes the packet `partial`. The cut and the verdict are proved ([RFC](../rfcs/2026-11-24-resume-context.md)); gathering the required rows is tested.

**From dev.75 ([#418](../rfcs/2026-12-14-whole-checkpoint.md)):** The newest checkpoint is one row, including every nonblank line, not just the first twelve. If it does not fit, the note names the original KB file and heading line. Raise `--budget-tokens` or read the entry there. Plain `writfold kb resume <run>` pages whole rows; a cursor cannot split one oversized checkpoint. Gates count as met under their own `accept` policy: a waiver marked `!not-accepted` is still owed. `packet=complete` means the packet contains the required rows, not that all gates passed.

## Record states

| Kind | What `status --set` writes in v1 |
|---|---|
| ticket | any state of its vocabulary |
| investigation | created `open` by `record investigation` (built in v0.5.0-dev.9); `open`, `monitoring`, `abandoned`, and `concluded` once the write-up is complete (below) |
| decision | `draft`↔`proposed`, `proposed`→`accepted` (needs `--by`), `proposed`→`rejected` (needs `--by`), `accepted`→`deferred`, `accepted`→`applied` (needs `--commit`), `applied`→`verified` (needs `--evidence`), any→`superseded` (needs `--superseded-by`) |
| run | `open`, `closed` |
| asset, relationship | with a vocabulary, when its kind or relation names a lifecycle: along that lifecycle's table, below (built in v0.6.0-dev.42, [#278](https://github.com/writfold-dev/writfold/issues/278)); otherwise refused |

**Changing a state along a lifecycle** (built in v0.6.0-dev.42, [#278](https://github.com/writfold-dev/writfold/issues/278)). `status ID --set WORD [--note TEXT] [--by WHO]` on an asset (its `lifecycle`) or a relationship (its `status`) whose kind or relation names a lifecycle in `.writfold/vocabulary/lifecycles/`:

| The change | `status --set` |
|---|---|
| an edge in `edges` | written; `--note` and `--by` are a usage error |
| an edge in `past` | needs `--note` (`--by` optional): written with `"writfold_change": {"from", "to", "at", "note", "by"}` beside the word |
| an edge in both | either way: with `--note` it is on the record |
| out of a `final` state, or any other change | refused (exit 3); the refusal lists the changes the table has from the present state and cites the lifecycle file's line |
| to the word the record has | nothing written: exit 0, `already WORD` |

```sh
writfold kb status harbor-api --set retired
# refused: active -> retired is taken only on the record: add --note TEXT [--by WHO] (.writfold/vocabulary/lifecycles/service.toml:5)
writfold kb status harbor-api --set retired --note "the vendor shut the API down" --by tarek
```

The edit replaces the one JSON value against the digest of the bytes read and keeps every other byte (key order, indentation, line ends). A later clean change leaves `writfold_change` as it is, so the file holds the last change made on the record; earlier ones are in Git history. A record a catalog manages is refused (its input is its authority), as is one with no state key. `kb vocab check --since REV` is how a hand edit or a catalog patch that left the table is seen: neither is ever refused ([vocabulary](vocabulary.md#hand-edits-and-catalog-patches-since)).

**`landing` and `regressed`.** These two decision states are words Writfold reads and never writes. `status --set landing` and `--set regressed` are refused: no row of the table above leads to either (`decision::step` returns nothing for them), and nothing moves a record out of them except `superseded`. A record that already says `landing` or `regressed`, because a person or another tool wrote it, is shown as written, never rewritten. Write them by hand if your process needs them; Writfold will not contradict you, and will not take part.

`proposed` requires the decision's Research, two Alternatives and an Acceptance gates table to be filled. `--by` is recorded as given; the Git commit that adds the change is the record of who made it. Every decision change sets `updated` and `last_actor` and adds a line to the Decision log.

The three later states (built in v0.5.0-dev.2) each need one thing, and are refused with exit 3 and nothing written without it. No state can be skipped: `applied` only follows `accepted`, `verified` only follows `applied`.

```sh
writfold kb status decision/2026-11-11-replay-in-batches --set accepted --by ops-review
writfold kb status decision/2026-11-11-replay-in-batches --set applied --commit demo-service@4f2a91c
writfold kb status decision/2026-11-11-replay-in-batches --set verified --evidence gate:unit
```

| State | Needs | Writes |
|---|---|---|
| `accepted` | `--by WHO`, and the same review readiness `proposed` checks, again | `decided_by` and `acceptor` (the actor), `accepted_revision` (the design revision at acceptance; later state changes and Decision log entries leave it alone). See [reading an accepted decision](validation.md#reading-an-accepted-decision) for the comparison and older records. |
| `applied` | `--commit REPO@SHA`: a full commit ID or a unique prefix of at least four hex digits, in a local clone of `REPO` (found as `kb stale` finds cited repositories), and in the history of that clone's `origin/HEAD`, else `HEAD` | the full `REPO@<commit>` appended to `landed`; `executor` when `--by` is given |
| `verified` | `--evidence REF`: a gate receipt of the run (a path under `runs/<run>/gates/` or a receipt name) or `gate:<id>`, that grounds now as a passing check; `--run` and `--repo` pick the run and subject as `gate status` does | `verifier` when `--by` is given, and the evidence, its standing and the subject commit in the Decision log line |

A `verified` line, such as `- 2026-11-12: verified; evidence gate:unit satisfied (runs/<run>/gates/unit-….json) on demo-service@3c1d09a8e4b2`, is a fact about the moment it was written: Writfold does not re-check it later, so a decision stays `verified` after its gate goes stale. An attested or waived gate is not a passing check and is refused, as is a stale receipt or one from another run. `landing` and `regressed` are read but never written.

`record investigation` writes `investigations/<year>/<date>-<slug(title)>/README.md` and an empty `evidence/` beside it, as one directory; the record's ID is `inv:<year>/<date>-<slug>`. Its front matter is `id`, `title`, `trigger` (default `manual`), `tickets`, `alerts`, `assets`, `status: open`, `signatures`, `created`, `updated` and `summary`; its body holds the sections `concluded` checks, empty except `Question` (`--question`), so filling them is all concluding needs. The same title on the same day is the same ID and is refused (exit 3), as is an unknown asset. A `--tickets` entry that is not a ticket ID, a `--signatures` entry that is not a slug and a multi-line title are usage errors (exit 1). Tickets and signatures need not exist yet: an investigation often comes first. `propose investigation …` takes the same arguments.

`concluded` (built in v0.5.0-dev.1) is refused, with exit 3 and nothing written, until the investigation has text under `## Checked against` and `## Scope and limits`, and every hypothesis under `## Hypotheses` has an outcome. A hypothesis is a bullet `- H<n>: <outcome> …` whose outcome is `open`, `supported`, `refuted` or `unk`; a bullet that starts `- H<n>` without one is refused as unreadable. Concluding records that the write-up is complete, not that its findings are true.

### A verification no command can make

Many verifications are a person seeing something happen: a dashboard back to normal, a customer confirming a fix. `verified` needs a passing check, and an attested gate is not one, so such a decision stays `applied`. The pattern until a qualified state exists:

1. Write a [checklist gate](gates.md#checklist-gates) whose items are what must be seen, such as `items = ["latency: p99 back under 200 ms", "alerts: no flush-stall alert for a day"]`.
2. Record each look with `writfold kb observe --source KIND --locator TEXT --status ok --for GATE.ITEM --cite TOKEN` ([observations](gates.md#observations-as-evidence-built-in-v050-dev3)).
3. Cover each item with it: `writfold kb gate cover GATE ITEM supported runs/<run>/observed/<file>.json --by WHO`. Once every required item is `supported` or `not-applicable`, the gate stands `attested`.
4. Add a line to the decision's Decision log by hand, naming the run and the gate: `- 2026-11-15: seen in production; checklist gate:rollout-seen attested in run-20261115T090000Z-a1b2c3`.

`applied` plus an attested checklist is the honest reading of that record: the change landed and people saw it work. `verified` means a passing check, and stays reserved for one.

## Reports about Writfold itself

A fault in a Writfold tool is not the project's to record: it belongs on Writfold's tracker, which is public. `report draft` writes it down on this machine and sends nothing.

```sh
writfold kb report draft --about "kb find" --kind bug \
  --title "find --tickets leaves out the last row" \
  --expected "3 rows, as records=3/3 says" --got "2 rows under shown=3"
writfold kb reports                      # every draft and its state
writfold kb reports show <id>            # the title and body as they would be posted
writfold kb reports drop <id>
writfold kb reports sent <id> --ref URL  # you posted it; Writfold records your word
```

- **Redacted before it is stored.** Keys, private key blocks and sign-ins (by their shape, and by the values of your environment's secret names and of the stored sign-in, which are compared and never stored), paths, the KB's record IDs, aliases and asset names, the folder, branch and remote names of the repositories, your Git name and e-mail, your login, e-mail addresses, host names, addresses and long opaque IDs become placeholders. The filter knows shapes and names, not meanings: read the draft before you post it.
- **Nothing posts a draft by itself.** The `held` setting that is to come ([#892](https://github.com/writfold-dev/writfold/issues/892)) posts without a reader, over a filter that knows shapes and names and not meanings: a private word it does not recognise would be published.
- **One draft per fault.** The ID is a fingerprint of what it is about, its kind and what came back. Drafting it again counts it.
- **`--kind`** is `bug`, `refusal`, `friction` or `docs`. `--source mcp` or `project` marks a fault that is not Writfold's; `show` then offers no way to post it.
- **Sizes.** The title is at most 100 characters, the other fields 600. A longer value is refused, not cut.
- **At most five new drafts a session.**
- **A KB can take none:** `.writfold/reports.toml` with `schema = "writfold-reports/1"` and `draft = false`.

## Proposals

A proposal is a `record` call that has not been made yet. `propose` takes exactly the arguments of `record ticket|decision|link|investigation`, checks them as `record` would, writes no record, and queues the call: locally by default, or in the KB's work tree with `--tracked` (below):

```sh
writfold kb propose ticket HBR-130 --title "Replay is slow after a restart" --assets harbor-api
writfold kb proposals                      # list: id, what it would write, session, run
writfold kb proposals show 16a41fbba45340f7    # adds the equivalent record command
writfold kb proposals accept 16a41fbba45340f7  # runs that record call through the write path above
writfold kb proposals drop 16a41fbba45340f7    # removes it; nothing is written
```

```text
proposal 16a41fbba45340f7 [pending] ticket HBR-130: Replay is slow after a restart @…/.git/writfold/proposals/16a41fbba45340f7.json !proposal !local
  field: created=2026-11-11T00:00:00Z session=s1 run=run-20261101T090000Z-a1b2c3
  accept: writfold kb proposals accept 16a41fbba45340f7
  call: writfold kb record ticket HBR-130 --assets harbor-api --title 'Replay is slow after a restart'
```

- **Local, like drafts, by default.** The queue lives in `<git dir>/writfold/proposals/` and is lost with the clone, deliberately: on an ephemeral machine, review proposals before the work is pushed, or track them (below).
- **One file per call.** The ID is a digest of the call, so proposing the same thing twice leaves one proposal.
- **At most ten per session.** The session is `--session`, else `$WRITFOLD_SESSION`; proposals with neither share one bucket of ten. The eleventh is refused (exit 3).
- **More than ten in one pass.** The cap counts per session label, not per run. A session that goes back over earlier sessions (a review of last week's work, say) passes each proposal's originating session as `--session`: that attributes the proposal correctly, and each label has its own ten. Unlabelled proposals all share one bucket.
- **Linked to the run.** A proposal records `--run`, else the current run, and `resume` and the session-start context list it.
- **Accept is the ordinary write.** It is refused (exit 3), and the proposal kept, when a citation token in it is not fresh under `kb stale`, when the record's ID is already taken, or for any reason `record` itself refuses. The proposal is removed only after the record is written.
- **Who accepts** is a convention: the skill tells the agent to accept only when you ask.

### Tracked proposals (built in v0.5.0-dev.3)

When proposals must outlive the clone (an agent on an ephemeral machine, a reviewer on another machine), track them:

```sh
writfold kb propose ticket HBR-130 --title "Replay is slow after a restart" --assets harbor-api --tracked
git add .writfold/proposals && git commit -m "Propose HBR-130"   # commit it with the rest of the work
```

- **Where.** The same `writfold-proposal/1` JSON goes to `.writfold/proposals/<id>-<session8>.json` at the KB root, where `<session8>` is the first eight characters of the session (`none` without one). It is a dot path, so it is never a record and the index does not change; like a `record` write it is left in the work tree for you to commit.
- **The default, without a flag.** An empty marker file `.writfold/proposals/.tracked`, committed once, makes every `propose` tracked, so agents need no flag. `--local` still forces the local queue; `--tracked` and `--local` together are refused.
- **One queue.** `proposals list|show|accept|drop`, `resume` and the session-start context read both stores. Copies of the same call (the same ID) are one proposal: proposed locally and tracked, or by two sessions in two clones and then merged. A row is flagged `!local` or `!tracked` (tracked when any copy is), and the session-start line says `tracked`.
- **Accept and drop remove every copy**, local and tracked. A removed tracked file is a deletion in the work tree, committed with the accepted record.
- **The cap of ten per session counts both stores**, one per ID.
- Proposing a call the chosen store already holds writes nothing; proposing it into the other store adds a copy (to promote a local proposal to a tracked one, propose it again with `--tracked`).

### Aliases from a reported miss: `propose alias`

> **Status:** built in v0.6.0-dev.63 ([#22](https://github.com/writfold-dev/writfold/issues/22); [RFC](../rfcs/2026-11-21-reviewed-lookup-misses.md#as-built-v060-dev63)).

When a lookup missed and you found the record some other way, say so: the phrase you tried and the record you meant. Nothing else records phrases: not `find`, not a hook, not a citation.

```sh
writfold kb propose alias runbook:ops/restart-harbor --phrase "zebra bounce"
writfold kb proposals show 5290cd5998fa40d2     # the phrase, the first rows, the pin and an eval line
writfold kb proposals accept 5290cd5998fa40d2   # adds the phrase to the runbook's aliases
```

```text
proposal 5290cd5998fa40d2 [pending] alias "zebra bounce" for runbook:ops/restart-harbor @…/.git/writfold/proposals/5290cd5998fa40d2.json !proposal !local
  field: created=2026-12-03T14:49:24Z session=s1
  accept: writfold kb proposals accept 5290cd5998fa40d2
  phrase: zebra bounce
  first: nothing
  pin: 4574bc6aa78b
  eval: {"query":"zebra bounce","expect":["runbook:ops/restart-harbor"],"note":"real miss: caller identified target"}
# note: queued locally (untracked, never in the work tree; lost with this clone). Accept with `writfold kb proposals accept 5290cd5998fa40d2` when the user asks; keeping the eval row is a separate choice
# coverage=complete records=28/28 shown=1 omitted=0 offer=offer kb=4574bc6aa78b index=rebuilt cursor=none q=610d46e3a67c
```

A phrase that already names a record is not queued:

```text
runbook runbook:ops/restart-harbor Restart the Harbor API @runbooks/ops/restart-harbor.md:1
  phrase: HBR-101
  first: HBR-101, doc:runs/run-20261101T090000Z-a1b2c3/checkpoint.md, project:harbor, HBR-99, inv:2026/2026-02-10-flush-stalls
  eval: {"query":"HBR-101","expect":["runbook:ops/restart-harbor"],"note":"real miss: caller identified target"}
# note: "HBR-101" already names HBR-101 exactly: an alias would collide with it; nothing was queued
# coverage=complete records=28/28 shown=1 omitted=0 offer=named kb=4574bc6aa78b index=fresh cursor=none q=4b7450865ae5
```

- **The phrase is looked up again**, against the KB as it is now, as an unscoped `find` with suggestions left out. The pair is queued only when the target is a Markdown record (its `aliases` are front matter), it is not among the first five rows, and the phrase names no record exactly (by ID, ticket, typed ID or another record's alias; one record or several). Otherwise the answer is the target's row and a note saying which (`offer=named`, `found` or `ineligible` in the trailer), exit 2, and nothing is queued. An unknown or ambiguous target is refused (exit 3).
- **Local only.** The proposal goes to the local queue even when `.writfold/proposals/.tracked` exists, and `--tracked` is refused: the phrase reaches no tracked file until you accept it. Its ID is the target and the phrase, so the same pair reported again, from any session, is one proposal. The cap of ten per session applies.
- **Accept rechecks.** `proposals accept` looks the phrase up again and compares the target's bytes with those seen when it was proposed. It writes only if the pair is still a miss, the phrase is still unclaimed and the target is unchanged, and then only the `aliases` line (`aliases: [a, zebra bounce]`, or a new `aliases: [zebra bounce]` at the end of the front matter); every other field stays as it was. Anything else is refused (exit 3) with the reason, and the record and the proposal are kept. If the alias is already on the target alone (a retry after an interrupted accept), the proposal is removed and nothing is written. `drop` writes nothing.
- **The eval line is yours to keep.** Each report shows one line in the [`find --eval`](validation.md#lookups-find---eval) format. Adding it to `.writfold/queries.jsonl` (or a private file) is a separate, deliberate edit; nothing writes it for you, and a report you do not accept can still be kept there.
- The phrase is one line with no comma, bracket or quote. A JSON record such as an asset keeps its `aliases` in its JSON: edit them in Git.
- The decisions are proved: `miss::propose` (`proposal_only_after_miss`, `no_proposal_when_phrase_names_another`, `offer_iff`) and `miss::accept` (`apply_iff`, `retry_iff`), linked to `Calculus.nameable` (law R).

## What was written since: `kb delta`

> Built in v0.6.0-dev.1.

```sh
writfold kb delta --mark NAME                   # remember the KB as it is now (local)
writfold kb delta --since-mark NAME [--json]    # what differs from that
writfold kb delta --since REV [--json]          # what differs from a commit of the KB repository
```

`--since REV` takes anything `git rev-parse` resolves to a commit of the KB repository (`origin/main`, a tag, a hash) and names the full commit in its note. The changed paths are the committed differences from it to `HEAD` plus the dirty and untracked files now; ignored files are never rows and nothing is written. `--mark NAME` writes `<KB Git directory>/writfold/marks/<NAME>.json` (`NAME` as a session ID: letters, digits, `.`, `-`, `_`), holding `HEAD` and each dirty or untracked path with the blob ID its bytes would have; writing one removes marks older than 30 days. `--since-mark` reports a path when its content now differs from its content at the mark, so a file already dirty at the mark is not counted unless it changed again. A base commit that is no longer in the clone is refused, exit 3. The session-start hook takes a mark named by the session ([hooks](hooks.md#a-stop-that-requires-a-write-recipe)).

Each row is one path: `status` is `added`, `modified` or `deleted`; the text is its kind, the record's (`ticket`, `decision`, …, from the index, or from the layout for a deleted file), else the run artefact's (`checkpoint`, `gate-receipt`, `statement`, `cover`, `observation`, `plan-event`, `delivery`), else the configuration's (`gate`, `guard`, `plan`, `kind`, `check-receipt`, `proposal`, `delivery-mode`), else `doc`; the `id` is the record ID or the path; the section is `records`, `run`, `config` or `other`. The trailer counts `changed`, `records`, `run`, `config` and `other`; a note names the base. Exit 0 when at least one path differs; 2 when none, with `# note: nothing in the KB differs from <base>`. It says what differs, not who wrote it: commits pulled after the base are included, and a note says so.

## Closing runs

A run stays open until it is closed: `writfold kb status RUN --set closed` writes `closed` to the run's `writfold-run.json`, and later run writes to it are refused. Nothing closes a run on its own: Writfold records and never schedules, and every gate being met is not the same as the work being done. Close a run when its work is finished, and review the change as a Git diff like any other write. `writfold kb runs --open` lists the runs that are not closed.

**Reopening a run** (built in v0.6.0-dev.41, [#271](https://github.com/writfold-dev/writfold/issues/271)) is a change on the record. `writfold kb status RUN --set open --note TEXT [--by WHO]` on a closed run keeps the close in `writfold-run.json` (`closed`, `closed_note`, `closed_incomplete`, `closed_over`) and adds `reopened`, `reopened_note` and, with `--by`, `reopened_by`; a later close writes the `closed*` keys anew and leaves the `reopened*` keys, so the file holds the last close and the last reopen and Git holds the earlier ones. Without `--note` it is refused (exit 3, nothing written) naming the close and the flag. A run with a key is reopened only when no other open run carries the key, checked again under the write lock; otherwise it is refused and names that run. `close_requires` is not asked on a reopen. `--set` to the state the run already has writes nothing (exit 0, `already closed` or `already open`). `runs`, `resume` and the session-start inbox show `reopened: TEXT (was closed STAMP)`. Reopened, refused or unwritten is the proved `life::change` over `runs::way` (law T, `docs/writfold/laws.md`).

**A close the policy judges** (built in v0.6.0-dev.38, [#245](https://github.com/writfold-dev/writfold/issues/245)). A KB may say what a close needs, in `.writfold/runs.toml`:

```toml
schema = "writfold-run-policy/1"
close_requires = ["gates.met"]
```

`close_requires` takes `gates.met`, `gate:<id>`, `step.met` and `step.settled`, meaning what they mean in a [guard rule](hooks.md#guard-rules): an empty gate set is not met, and a gate that could not run is not met. It refuses `run.current`, `saw:` and `kb.published`, because a close must read the same on every clone. With the file, `--set closed` is refused while a requirement is unmet or unknown (exit 3): `run … is not closed: close_requires (@.writfold/runs.toml:2) owes: gates.met [unmet] …; or close it as unfinished: writfold kb status RUN --set closed --incomplete --note TEXT`. `--incomplete --note TEXT` is the way past, on the record: `writfold-run.json` gets `closed_incomplete: true` and `closed_over` with what was owed. `--incomplete` without a note is refused. Without the file a close is unconditional, as before, and `--incomplete --note` is accepted and recorded. Closed, closed on the record or refused is the proved `passage::pass` (law L, `docs/writfold/laws.md`); `kb policy` lists the file and counts it in its identity, and `kb lint` checks it.

**Closing idle runs in one step** (built in v0.6.0-dev.39, [#246](https://github.com/writfold-dev/writfold/issues/246)). `writfold kb status --set closed --idle 14d --note TEXT [--project P] [--dry-run]` takes the runs `runs --idle 14d` lists and closes each that a single close would close clean under `close_requires`; a run that owes something is skipped and shown with what it owes, and `--dry-run` writes nothing. Each run is its own write. It needs `close_requires` (without a run policy every close is clean, and closing every idle run at once is not offered), and `--incomplete` is refused with it: the way past is taken one run at a time. Nothing closes a run on its own: this is a command a person runs. A state other than `open` or `closed` (a manifest's `done`, say) is kept as written, flagged `vocab=unknown` and still listed: only `closed` is left out.

**Idle runs** (built in v0.6.0-dev.1). `writfold kb runs --idle AGE [--project P] [--plan]` (`AGE` such as `14d` or `36h`) lists the runs that are not closed and whose last recorded write is older than `AGE`, oldest first, each with a line such as `idle: 9d since 2026-11-06T14:02:11Z (gate receipt)`. The last recorded write is the newest of the manifest's `created`, the last checkpoint heading, and the UTC stamp in the name of any file under the run's `gates/`, `statements/`, `covers/`, `observed/`, `plan/` and `deliveries/`, and the `recorded` time inside each policy pin under `policy/` (`(policy pin)`; fixed in v0.6.0-dev.4: a pin's name carries no time, so a run whose last write was a pin read idle longer than it was). A [plan revision](run-graph.md#revise-the-remaining-order) also counts by its recorded time, not its digest filename. Bulk closure rechecks the revision tip selected for each run before writing; an intervening revision stops the batch without undoing earlier closes. All of it is tracked text, so every clone gives the same answer; file modification times are not read. Idle is not inactive and recent is not active: no liveness is claimed. Nothing matching answers `answer=unknown reason=no-record`, exit 2. With `--plan`, the plan position shows which idle runs reached the end of their plan; those are the ones to close, in one loop reviewed as a Git diff:

```sh
writfold kb runs --idle 14d --plan --json |
  jq -r '.rows[] | select(any(.more[]; .label == "plan" and (.text | startswith("complete")))) | .id' |
  while read -r run; do writfold kb status "$run" --set closed; done
```

Then review the change with `git diff` in the KB and commit it.

## Growing the KB and reflecting as ordinary flows

Growing the knowledge base and reflecting on a run are ordinary flows, not built-in step requirements (`research.backfilled` and `run.reflected` are retired). `writfold kb init --example learn` writes starter files you can edit or delete:

- **`.writfold/flows/learn.toml`**: two steps — `grown` (skill `grow-kb`, gate `findings-have-sources`) and `reflected` (skill `reflect`, gate `reflection-written`), writing only under `runs/` and `.writfold/proposals/` so `learn` never undoes earlier code checks.
- **`findings-have-sources`**: an editable mechanical gate passing when the run holds sourced claims (citations to existing files) or an explicit `no findings` line.
- **`reflection-written`**: an editable mechanical gate passing when the run holds a `reflection:` checkpoint entry and either a proposal (record or flow change) or an explicit `no proposal` line.

Findings written by a model (`author: model` — whether through `record`, `propose`, or `proposals accept` by another model session) stay claims until verified by a mechanical gate receipt (`gate run <gate> --record <id>`) or settled by an operator (`author: operator` or kept). They never meet a flow's `record.settled:<id>` requirement, and any settled record goes stale as soon as its cited subject bytes move.

A reflection can propose a change to a flow with `writfold kb propose flow <id> --from <file> [--reason <text>] [--run <run>]`: the proposal waits in `proposals/` without altering `.writfold/flows/<id>.toml`, and only an operator can accept it with `writfold kb proposals accept <id>`.

For a plan step that wants a generic per-step window check, `class = "run-record"` offers `require = ["window.cited"]` ([gates](gates.md#run-record-checks)). The [`writfold:evaluate`](skills.md#the-bundled-skill-writfoldevaluate) skill walks the reflection loop over a plan.
