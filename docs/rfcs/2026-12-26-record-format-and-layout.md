---
rfc: "2026-12-26-record-format-and-layout"
title: "The record format and the layout: one model for every record, the files kept as they are, and what a clean slate would cost in evidence"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-27
issue: https://github.com/writfold-dev/writfold/issues/1733
milestone: "v0.6.0-dev.92.1"
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-26-one-vocabulary-one-graph"
---

# RFC: The record format and the layout

Beside [rules over records](2026-12-26-rules-over-records.md). An outside
read of the ontology proposed a clean slate for the KB: every record one
Markdown file with a strict front matter, a record's links as lists in that
front matter, and four folders in place of the present tree. No backward
compatibility is owed, so the proposal is judged on what it would be like
to live with, and the present layout is given no credit for existing.

## Summary

The clean slate is right about the **model** and wrong about the **files**.

- Right: every record, of every kind, is fields, links and cited prose, and
  one vocabulary should judge all of it. The index already holds records
  that way; [one vocabulary, one graph](https://github.com/writfold-dev/writfold/pull/1727)
  makes the vocabulary and `find --where` read it that way. Also right: a
  fact of a record that has one value (`owner`) should be written once, as
  a field that makes the link, and the front matter of Markdown records
  deserves the same strict reader the definitions have.
- Wrong: a record's links as a list in its own file. Measured, two writers
  who each add one link conflict every time, where a file for each link
  never does. And one file for fields and prose makes every pin of the
  record's facts go stale when a sentence changes.

**Chosen:** the present tree and the present three forms, one model over
them, and three changes: **a file's path gives its identity** (a record's
ID, a relationship file's triple); a single-valued `ref` field may make its
link (#1725); the front matter gets a specified, strict reader. No folder
is renamed, so no citation, receipt or old run changes its standing.

The first change carries more than the first draft said. The
[rule core](2026-12-26-rules-over-records.md#the-view-the-reader-builds)
is sound only if a file that did not read is still a known name: then two
files cannot claim one record, and what an unread file could change is
bounded by its path.

## The three layouts

| | Clean slate (the read's) | Present | Chosen |
|---|---|---|---|
| A record | `records/<kind>/<id>.md`: `+++` TOML front matter and cited prose | JSON for assets and relationships; Markdown with `---` front matter for decisions, tickets, investigations, signatures, corrections, runbooks, dossiers | as present |
| A link | a list of IDs in the subject's front matter; a record of a relation kind when the link has a state or evidence | one JSON file for each link, with `status`, `evidence`, `applicability` | one file for each link that more than one writer can add or that carries a state; a declared single-valued `ref` field for a fact of the record itself (#1725) |
| Prose about an asset | the body of its file | `inventory/dossiers/<asset>.md`; `kb context ID` lists it with the asset | as present |
| Folders at the root | `.writfold/`, `records/`, `inbox/`, `runs/` | `inventory/`, `proposals/`, `ktlo/`, `investigations/`, `signatures/`, `corrections/`, `runbooks/`, `runs/`, a folder for each project, `.writfold/` | as present |
| Who judges a record | one vocabulary | the vocabulary for assets and relationships; code for the rest | one vocabulary (#1725) |

## What the clean slate passes over

Each point was measured or run; the merges are those of the many-writers
design beside this one (Git 2.53, `git merge-tree`), the rest on
v0.6.0-dev.91.7.2.

**1. A list in one file is a merge conflict.**

| Two writers each | Result |
|---|---|
| create a file with a name of its own (600 files a run, 5 and 10 writers) | no conflict, ever |
| add an item to an array written on one line | conflict, always |
| append an item to a list written one item a line | conflict |
| insert into a sorted list at the same place | conflict |
| insert into a sorted list, one unchanged line or more apart | merges |
| change two different fields on adjacent lines | conflict |

`depends_on = ["a", "b"]` is the first row that conflicts. A KB written by
several agents at once is the case this product is for; links are what they
add most.

**2. A link is a record in its own right more often than "5 %".** A
relationship has a `status` (`explicit`, `inferred`, `disputed`, `closed`,
`retired`), `evidence` that is cited and goes stale, and an
`applicability`; a counted relation leaves closed links out; a relation may
name a lifecycle for its links; a dispute of a decision is a relationship.
The read keeps "a record of a relation kind" for these, so the clean slate
has two forms of a link as well, with the choice between them made by
whether the link will ever need a state, which is not known when it is
written.

**3. A link in the subject's file makes the subject stale.** A receipt
about a record binds the digest of its file (`record=harbor-api@39b7f6…`),
and so does a plan step's premise and a `kind=record … blob=` citation.
With links as a list in `harbor-api`'s file, a new dependency on it written
by someone else's task moves that digest: a gate that passed for
`harbor-api` is about another record, and a premise reads `!stale`, though
nothing the gate judged has changed. With a file for each link neither
end's file changes.

**4. Prose and fields in one file share one digest.** The same binding
means a corrected sentence in the body makes every receipt and pin of the
record's facts stale. Today an asset's facts and its dossier are two files
and move apart. (A decision already has both in one file, and there it is
meant: a decision's text is what was decided.)

**5. A record is sometimes a folder.** A decision is `proposal.md` with
`gates.json`, `evidence/` and `research/` beside it; an investigation is a
`README.md` with its `evidence/`. `records/<kind>/<id>.md` has no place for
them.

**6. Reading.** A rebuild read 15,000 JSON assets and relationships in
about 1.1 to 1.6 s on a busy machine, and 5,000 decision folders more in a
further 0.9 to 1.5 s: a Markdown record with a body costs roughly three
times a JSON record to index, because its text is searched too. It matters
at a rebuild only; a refresh reads the files that changed.

**7. Front matter as a forge shows it.** GitHub draws a `---` block at the
head of a Markdown file as a table and a `+++` block as text (from memory,
not tested here). People read a KB there.

**8. IDs.** Today an asset's ID is its own, a relationship's is `rel:<stem>`
and a decision's is `decision/<slug>`; a ticket's is the tracker's. Under
`records/<kind>/<id>.md` a link list would have to say the kind of each
target or IDs would have to be unique across kinds. The present prefixes
already make most IDs carry their kind.

**9. Records written by programs.** The KB this was adopted on had assets
an earlier tool wrote, and catalogs write assets in bulk
([vocabulary from adoption](2026-12-22-vocabulary-from-adoption.md)). JSON
has one obvious byte form for a set of fields; the many-writers design
needs equal arguments to give equal bytes, which a format with comments
and free layout makes a rule to keep instead of a property.

## What is better in each

**Better in the present layout:** a file for each link (no conflict, a
state and evidence of its own, neither end made stale); facts and prose of
an asset in two files; folders for records that have attachments; a year in
the path of tickets and investigations, so no folder grows without bound;
JSON for what programs write.

**Better in the clean slate, and taken:**

- *One model.* Taken through #1725: one vocabulary and one graph over every
  kind. The files need not be alike for the judge to be one.
- *A fact written once.* The ontology journey records `--owner team-harbor`
  and then the same fact as a link. Taken through #1725's `ref` field that
  names its relation, for a field with **one** value. A list of refs stays
  checked and makes no link: a many-valued link is a relationship file, for
  the reason in point 1. (Whether #1725 means a list too is an open
  question there; this RFC asks for "one value only".)
- *One strict reader.* The front matter of Markdown records is a notation
  of its own (`key: value`, a list in brackets), read by
  `writfold-sources::frontmatter` with no grammar on the reference page.
  It keeps its `---` and its form; it gets a specification beside the
  TOML subset's, diagnostics with a line and a column, and a test that
  holds the page to the reader, as the definitions have.
- *Prose with the asset.* Already so for a reader: `kb context ID` lists
  the dossier with the asset (ran).

**Better in the clean slate, and not taken:** four names at the root.
In a repository that is its own KB the present tree claims eight names and
reads every other top-level folder as a project. One root folder would be
cleaner there. It is a rename of every record, and its price is the next
section; nothing but tidiness asks for it today.

## A path gives an identity

What v0.6.0-dev.91.7.2 does, on a throwaway KB:

- A relationship file renamed to `whatever.json` is read as the link its
  content says, and `kb lint` is clean. So the name is a convention of
  `record link`, not a law.
- An asset's ID is its file's stem by construction (`record asset` writes
  it so, and refuses an ID that is not lower-case letters, digits and
  `-`). A second file in the folder with the same `id` inside is counted
  as not read; the lint does not say why.
- A file in a folder below `inventory/assets/` is read as a document, not
  as an asset: the folder is flat.
- `record link` joins assets only, and an asset's ID has no `/` and no
  `_`, so today's names split at `__` in one way. That ends with #1727,
  which lets every record be an end: a decision's ID is
  `proposal/decision/<slug>`.

**The law** (ruled on 27 December 2026). For every family of records,
`id_of(path)` is a function of the path alone. What a file says of its own
ID, or of its triple, must agree with its path; a file that disagrees is a
defect that is named, and it is a record of neither. Where two listed
paths give one ID, the lowest path holds it, as today, and the other is a
named defect, an error in lint and not a hint; a stray copy so never
takes a good record away. A file claims the ID its path gives whether or
not it reads, so which one holds it is seen in the listing and never
depends on which file read. So a file that does not read can be in doubt
only about its own ID.

**Two IDs of one family that differ only in case are a defect**, an
error in lint that names both paths. A file system that ignores case
holds one of the two files, so a clone there would lose a record without
a word. Ruling it here, at the ID, is what lets a name keep its capitals
as written: `HBR-101` is `HBR-101` in every path.

| Family | Its ID from the path | Today |
|---|---|---|
| Asset | the stem of `inventory/assets/<id>.json` | so already |
| Relationship | the triple of `inventory/relationships/<type>__<from>__<to>.json`, parts written as below | by `record link`; a hand-written name is free |
| Proposal (a decision) | `proposal/<kind>/<slug>` from `proposals/<kind>/<slug>/proposal.md` or `proposals/<kind>/<slug>.md` | from the `id` key of the front matter |
| Investigation | `inv:<year>/<slug>` from its folder | from the `id` key if there is one, else the folder |
| Ticket | the tracker's ID that begins the stem of `ktlo/<year>/<ticket>-<slug>.md`, in capitals | from the `ticket` key |
| Signature, runbook, dossier, correction, project, evidence | from the stem or the folder | so already |

The keys `id` and `ticket` stay in the front matter as what the file says
of itself, and are compared. A ticket's year and slug are free, so two
paths can give one ticket; while a year folder of `ktlo/` cannot be
listed, a lower path could be in it, so who holds a ticket's ID is in
doubt, and nothing else is.

Aliases are the one way a record claims a name that is not its path's.
They are a family of their own with its own `whole`
([#1789](https://github.com/writfold-dev/writfold/issues/1789)).

**What the update does with a file under another name.** The release that
makes this a law tells it before it reads: `kb lint --records` lists every
file whose path does not give the ID it states, with the name it should
have. `writfold kb lint --records --rename` prints each `git mv` and does
nothing; with `--write` it renames, and refuses a name that is taken. A
file is renamed to what it says, since that is the ID other records cite.
The same listing names every pair of IDs that differ only in case; the
command chooses neither, a person renames one.
Until then such a file is a named defect and its record is not read,
which every answer about it shows as `unknown` with the file's name.

**Names that split one way.** Once any record can be an end, a part of a
relationship file's name may be `HBR-101`, `proposal/decision/x` or
`inv:2026/x`. A part is written as it is, capitals too. `%XX` stands only
for a byte that a path cannot hold, and for an `_` that would let the
name split at `__` in two ways:

| Written as `%XX` | Why |
|---|---|
| `/` `\` `:` `*` `?` `"` `<` `>` `\|` and control bytes | no path holds them on every file system a clone lands on |
| a byte outside ASCII | a file system may rewrite it (normalisation) |
| `%` | it starts an escape |
| `_` at an end of a part or beside another `_` | the parts are joined by `__` |
| `.` as the first byte of the name | a listing may leave the file out |

As they look, a link between two services, one from a ticket to a
service, and one to an investigation:

```text
inventory/relationships/depends-on__harbor-api__harbor-db.json
inventory/relationships/concerns__HBR-101__harbor-api.json
inventory/relationships/concerns__HBR-101__inv%3A2026%2Fx.json
```

Today's names are unchanged. The law on names, three sentences:

1. The triple of a written name is the triple written.
2. A name is read only if it is the written form of its triple, so two
   names never give one triple.
3. Two names that are equal with case folded are of two triples that are
   equal with case folded.

The third is what a file system that ignores case needs, and with the
defect above it says: in a KB without that defect no two relationship
files are one file anywhere. Case is folded for the letters of ASCII;
no other letter stands in a name as written. A
[prototype](2026-12-26-record-format-and-layout/names.py) checks the three
on 323,779 generated triples (77,395 of them differ from another only in
case, and only those share a folded name) and that fifteen malformed
names are refused; the proof is owed by the kernel.

## What a migration does to evidence

Evidence must stay valid or say honestly that it does not. For the chosen
layout the answer is short; for the clean slate it is the table.

**Chosen.** One command, `writfold kb lint --records`, already lists
records that do not read; it gains two findings: a relationship file whose
name is not the written form of its content's triple, and a record file
whose content says another ID than its path; `--rename` moves them, as
above. `record link` has always
written that name, so the first is about hand-written files. Renaming a relationship file changes its
ID (`rel:<stem>`), so the command prints the `git mv` and the records that
name the old ID; nothing is written. No citation, receipt, digest or run
is touched.

**The clean slate**, if the owner prefers it after all, by one command
that rewrites the tree in one commit:

| Evidence | After the migration |
|---|---|
| A `kind=code` citation | Untouched: it cites a code repository |
| A `kind=vocab` citation | Untouched: it cites a declaration by the normal form's digest |
| A `kind=record` or `kind=proposal` citation without `blob=` | Holds if the ID is kept: it resolves by ID and compares the state |
| The same with `blob=` | `changed`, honestly: the file's bytes are other bytes. `old:` names the last commit that holds the cited revision, as today |
| A receipt about a record (`record=ID@digest`) | No longer binds: every gated lifecycle edge needs its gate run again for the record |
| A gate receipt with a `scope` over `inventory/**` | `stale`, honestly: everything in its scope moved; and the gate's own `scope` globs must be rewritten |
| A plan step's premise | `!stale`; a done step keeps its record and can adopt the moved premise on the record (#327) |
| `writfold_change.receipts` in an asset | The paths under `runs/` stay valid if `runs/` stays; the key moves into the front matter |
| Old runs in Git history | True of their commit, as always. `--at` a commit before the migration is refused by the new binary (it has no reader for the old tree, by the rule that nothing is kept only so an earlier release reads) and is answered by the binary of that time |
| The line a row cites (`@inventory/assets/api.json:6`) | Another path and another line; rows are printed fresh, so only text copied into prose is affected |

So a clean slate does not corrupt evidence; it spends it. Every pin of a
record's bytes is honestly reported as moved, and a KB in daily use would
run its record gates again once.

## Proof obligations

- What an unread file leaves in doubt is proved in the draft beside
  [rules over records](2026-12-26-rules-over-records.md#the-view-the-reader-builds)
  (`unread_link_is_one_term`, `unread_record_never_no`,
  `alias_needs_settled`), over a model in which a record file is a slot
  under its ID and a relationship file a slot under its triple. This RFC
  owes that the files are such slots.
- **Kernel:** `records::link_name(type, from, to) -> Name` and
  `records::names(name) -> Option<Triple>`, new and small, in
  `writfold-core`, with `name_round_trip` (the triple of a written name is
  the triple written), `name_is_canonical` (a name is read only if it is
  the written form of its triple, so two names never give one triple),
  `names_distinct_folded` (two names equal with case folded are of
  triples equal with case folded) and `misnamed_is_invalid` (a file whose
  content says another triple or another ID is no record of either).
  Mutants: a misnamed file read as the link of its content; an `_` at the
  end of a part written as itself; a name read back without writing it
  again; an escape read with small hex digits.
- `records::id_of(path) -> Option<Id>` for each family of the table, with
  `id_of_is_path` (the ID depends on nothing but the path),
  `disagreeing_claims_nothing` (a file that states another ID is no
  record, of either ID) and `holder_by_path` (of two listed paths with one
  ID the lowest holds it, read or not) and `case_is_a_defect` (two IDs of
  a family that differ only in case are both named, and neither is
  dropped in silence). These are one definition with the
  law for names under unread files (#1789), which owns "who holds this
  ID". Mutants: a file in a folder below the family's read with its stem;
  the ID taken from the front matter; of two paths with one ID, the one
  that read taken as the holder.
- **Tested and unproved:** the front matter reader and its page; the lint
  finding.
- **Universe:** unchanged; a misnamed relationship file is a remainder
  member of the records, as an unparsable one is.

## Core or harness

Core, all of it: `writfold-records` (the readers), `writfold-kb` (the
lint, the reads), `writfold-core` (the two functions over a name). The harness writes
records through `record` and reads them through the `kb` tool; it holds no
second notion of the layout.

## Cost on the hot paths

Nothing is added to a refresh, a rebuild, a hook call or a turn's start:
the name of a relationship file is compared with a content that is read
already. Budget: a rebuild of the 15,000 records above no slower than
today's, as a test.

## Alternatives

- **The clean slate as written.** Declined for points 1, 3 and 4; its model
  is taken.
- **Markdown with front matter for assets only, links kept as files.** It
  removes the dossier as a file and brings point 4 for assets. No one has
  asked to write an asset's prose in its own file; if the owner wants it,
  it is the smallest part of the clean slate that could be taken alone, and
  it needs a receipt to bind the front matter's digest and not the file's.
- **One root folder** (`records/` over the present names). A pure rename
  with the price in the table above and no gain in what can be said.

## Rollout

1. A path gives an identity: the two functions over a name, `id_of`, the
   two lint findings, and the doubt of an unread file bounded by its path
   ([#1757](https://github.com/writfold-dev/writfold/issues/1757)).
2. The front matter's grammar on the reference page and its strict
   diagnostics ([#1765](https://github.com/writfold-dev/writfold/issues/1765)).

## Unresolved questions

For the owner.

1. **Is the present tree kept?** Default: yes. The clean slate's price is
   the table above, and its gain over the chosen layout is a tidier root.
2. **Does a list of refs make links?** Default: no; one value only. To be
   settled with #1725.
3. **An asset's prose in its own file?** Default: no; the dossier stays.

## Decision log

- 2026-12-26: Drafted beside rules over records, with the merges measured
  for the many-writers design. Left a draft.
- 2026-12-27: After an outside review: the name of a relationship file
  did not turn back into its triple once an ID holds `/` or `__`, which
  #1727 makes possible; the parts are now written so that it does, with a
  prototype. "A name is its triple" widened to "a path gives an identity"
  for every family that can have it, because the rule core's soundness
  stands on it.
- 2026-12-27: Ruled: a name keeps its capitals as written, and a percent
  stands only for a byte a path cannot hold. What a file system that
  ignores case needs is ruled at the root: two IDs of a family that
  differ only in case are a defect, told before the update. The law on
  distinct names is stated with case folded. Of two paths with one ID the
  lowest holds it and the other is an error in lint.
- 2026-12-27: After a second outside reading: the parts of a name are now
  any text (capitals and `:` are in the IDs there are). The first form
  wrote every capital as a percent, which no person could read in a
  diff; the entry above replaces it. Of two paths with one ID the lowest
  holds it, as the law for names (#1789) has it.
- 2026-12-27: Ruled: every family gets its ID from its path; the row for
  families whose ID stood only in the file is gone. A file under another
  name is renamed by one command, told beforehand.
- 2026-12-27: accepted at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards).
  Reason: no folder is renamed, so no citation, receipt or old run changes
  its standing; a file's path gives its identity. First release:
  v0.6.0-dev.92.1; the order is in `docs/writfold/release-plan.md`.
