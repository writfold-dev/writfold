---
rfc: "2026-11-20-links-from-trailers-and-at-commit"
title: "Links from commit trailers and tracker references, and answers as of a commit (M4b)"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-11-20
updated: 2026-12-03
issue: https://github.com/writfold-dev/writfold/issues/31
milestone: "v0.6.0"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Links from commit trailers and tracker references, and answers as of a commit (M4b)

M4b in the [mission](../writfold/mission.md) roadmap (item 11), and the parts of [design §9 M4](../writfold/kb-v1-design.md#9-milestones) that are not built. It is planned in the README's "Not built" section.

## Summary

Two read-side additions:
1. **Links from history.** The index derives `link` edges from commit trailers (for example `Refs: PROJ-123`) and from tracker references in commit messages and record bodies.
2. **Answers as of a commit.** `--at COMMIT` makes `brief`, `context`, `why`, `uses` and `impact` answer as of a KB commit.

Until v0.6.0-dev.61 the binary refused the flag. `--at` is built as amended in [As built (v0.6.0-dev.61)](#as-built-v060-dev61-answers-as-of-a-commit); the links from history are built as amended in [Links from history (v0.6.0-dev.62)](#links-from-history-v060-dev62).

## Motivation

The mission's "why" and "impact" questions often lead through a ticket that a commit names but no record cites. "What did we know when we decided this?" needs the KB as it was. Today an agent has to `git checkout` an old tree and rebuild the index by hand.

## Behaviour

**Links from history:**
- A tracked file `.writfold/links.toml` declares:
  - ticket patterns (regexes with one capture group);
  - trailer keys;
  - tracker URL forms.
- The index adds edges that come from history. They are marked as derived (a `via: trailer <commit>` line), never stored as records.
- `uses PROJ-123` lists the commits and records that name the ticket.

**`--at COMMIT`:**
- Reads every file from that commit's tree into a separate, cached index keyed by the commit. The live index is untouched.
- Citations are still judged against the present repositories, and each answer says so.
- Write verbs refuse `--at`.

## Proof obligations

- **Kernel:** none for the edges, which are derived and do not change any standing. If a standing ever reads a derived edge (for example "ticket linked, therefore covered"), that decision needs a kernel and theorems first, and a new RFC section.
- **Tested and unproved:** trailer and pattern parsing, the history walk, the index cache keyed by commit, and the refusals.

## Compatibility and reversibility

Without `links.toml`, there are no new edges. `--at` is new and read-only. The index gains a derived-edge table, and an older binary ignores it.

## Alternatives

- **Recording links by hand only** (today). Many links exist only in commit messages.
- **An MCP server** (dropped on 15 November 2026).

## Rollout

1. Parse `links.toml` and add the trailer edges.
2. Add the tracker references in bodies.
3. Add `--at`.

Each step ships on its own.

## Unresolved questions

- **Owner:** the tracker vocabulary (design §10 question 7).
- **Owner:** does this wait for the "two-week pause" of real use (mission item 10)?

## As built (v0.6.0-dev.61): answers as of a commit

[#43](https://github.com/writfold-dev/writfold/issues/43). The `--at` half, as built, amends "Behaviour" above in three places: no per-commit cache file, no citation verdict, and eight verbs.

**Proof obligations first.** One statement under the calculus-first rule, in `proofs/Calculus/Referent.lean` (law A), before any wiring:

- `Calculus.asOf ws c s w := settle ws (decide (s = c)) true w`: a verdict whose referent was resolved at snapshot `s`, as shown in an answer as of commit `c`.
- `asOf_elsewhere_unknown`: a verdict resolved at another snapshot is the unknown word. Caught by the core mutant `as-of-any-snapshot`.
- `asOf_at_commit`: a verdict resolved at `c` is shown as said. Caught by `as-of-withholds-all`.
- `asOf_needs_commit`: the headline. An answer as of `c` shows a verdict other than unknown only for a referent resolved at `c`. Derived from the two above.

No kernel is added and none changes. The law is `settle` with "resolved at the commit asked about" as its resolution. Its one use today is a constant: no verdict source records the KB commit it was judged at, so `Session::shown` withholds every verdict in an `--at` answer. This machine's cache (`cite_checks`) was judged against the cited repository as it is now, and a committed check receipt was judged when it was written. A later source that records the commit would go through the shipped `referent::settle` with that resolution.

**Behaviour as built:**

- **Verbs.** `brief`, `context`, `why`, `find`, `status`, `impact`, `path` and `uses` take `--at COMMIT`, along with `context` and `impact` with `--rel`. `find --where` and `find --each` refuse it, and so does every other verb (a usage error, exit 1). `stale` and the write verbs are among those.
- **Resolution.** `rev-parse --verify COMMIT^{commit}` resolves the name. A name that resolves to no commit, which includes a commit a shallow clone does not hold, is a refusal (exit 3). So is a commit at which the KB root holds no `inventory/assets/`. The current answer is never given in place of either.
- **Reads, no cache file.** The KB's files at the commit come from Git's objects (`ls-tree -r`, `cat-file --batch`, the pinned whole-tree reads). They are written into a scratch directory under the system's temporary directory, indexed in memory as a KB outside Git is, and removed when the answer is rendered. There is no checkout. The work tree, Git's index, the KB's index file and its cached verdicts are neither read nor written; a test compares them, and the temporary directory, before and after. The RFC planned a cached index keyed by the commit. It was not built: one in-memory build per call costs what a rebuild costs, and nothing derived from a past commit is stored beside the user's index.
- **Citations.** The RFC said citations "are still judged against the present repositories, and each answer says so". As built, none is judged and no verdict is shown, so an as-of answer never mixes today's check into a past state; `writfold kb stale` remains the present-day check. Each answer carries the note `as of <commit>: answered from that commit's KB files; no citation verdict is shown …`, and its trailer reads `kb=<commit> index=at`. The pin's digest differs from any live snapshot's, so a cursor never crosses between them.
- **Today's parts.** The scratch KB is outside Git, so the parts of an answer that are about today (the current run, recent commits, the behind-remote line) are not shown.

**Tested, not proved:** resolving the name, listing and reading the tree, writing and removing the scratch copy, the refusals, and the flag's parsing (`crates/writfold/tests/kb_at.rs`, `kb_at_receipts.rs`, `args_tests.rs`). Removing the check in `Session::shown` fails `kb_at_receipts.rs`, where a committed receipt would otherwise show its verdict. Known limits: a symbolic link in the tree is written as a file holding its target, and a submodule is skipped.

## Links from history (v0.6.0-dev.62)

[#31](https://github.com/writfold-dev/writfold/issues/31). Built as written here. This section replaces "Links from history" under "Behaviour" and the first two rollout steps. The tracker vocabulary is the default of the 29 November comment on #31 (owner question 8 of #226, the standing rule): trailer keys `Refs` and `Closes`; reference forms `#N`, `owner/repo#N` and ticket-shaped words; all data in `links.toml`.

**Proof obligations first.** Two statements in `proofs/Calculus/History.lean` before any parser, as the grooming of #344 asked:

- **A derived edge is never a live link.** A `Derived` edge (a commit that touched a record's file names a tracker item) is held beside the records (`Held.derived`), never among them (`Held.records`). `derived_never_a_record`: whatever history adds, the records a vocabulary reads, and so the links `Instance.live` is said of, are the same. Caught by the core mutant `derived-counted`, which states each derived edge as a link. Derived from it: `ends_ignore_derived` (the count, `each_from`), `out_ignores_derived`, `in_ignores_derived`, `fit_ignores_derived`.
- **"No tracker item" needs the whole history (law U).** The walk behind a record is a universe (`Walk`): the commits read are judged; the history past a shallow clone's boundary, the history past the walk's limit, and each counted trailer whose value names nothing readable are left over (`Walk.members`). `tracked w := search (whole w.members) w.found`.
  - `tracked_witness`: a tracker item found is found in any walk. Caught by `tracker-ignores-witness`.
  - `whole_walk_none`: a walk with nothing left over that found nothing says none. Caught by `tracker-never-none`.
  - `no_tracker_needs_whole`: the headline; "none" only over a whole walk. Caught by `tracker-never-none`.
  - `shallow_never_none`, `cut_never_none`, `unread_never_none`: a shallow clone, a cut walk or an unread trailer never says none. Caught by `shallow-walk-whole`, `cut-walk-whole` and `unread-trailer-ignored`.

**No new kernel.** The Rust says the second statement through the proved `account::whole` (the members, one per commit read and one per left-over part) and `account::search`, both already linked to `Calculus.whole` and `Calculus.search`. A tracker reference resolves to a KB record through the index's existing resolution (law R): one record, or none, or several (`ambiguous`, never a choice). The first statement holds by construction in the Rust: nothing derived from history is written to the index or read by the vocabulary.

**Tested, not proved:** reading `links.toml`, which trailer lines count and the reference forms, the history walk (`git log`), the shallow check, the limit, and the rows.

**Behaviour:**

- **`links.toml`.** An optional `.writfold/links.toml` in the KB root (schema `writfold-links/1`): `trailers`, the counted trailer keys (default `["Refs", "Closes"]`, matched without regard to case), and `forms`, regular expressions a whole reference must match (default `#N`, `owner/repo#N` and ticket-shaped words such as `ABC-123`). `kb lint` checks it. A file that cannot be read leaves every tracker answer unknown, with a note naming the fault; it never refuses the verb.
- **Which lines count.** The subject line never counts. A paragraph of the message counts as a trailer block when each of its lines is a trailer: `Key: value`, or `Key value` for a counted key whose value is all references (so `Refs #31` counts and prose that starts with "Closes" does not). In a block, a line with a counted key is a counted trailer; its value is split at commas and spaces, and each part that matches a form, after a GitHub issue or pull URL is read as `owner/repo#N` and a ticket-shaped word is upper-cased, is a reference. A counted trailer with no reference in its value is unread. A key that is not counted adds nothing.
- **The walk.** `git log --follow` over the record's file from `HEAD`, or from the commit of an `--at` answer, up to `WRITFOLD_KB_HISTORY` commits (default 1000). A shallow clone, a walk that stops at its limit and each unread trailer leave the walk partial. A KB outside Git has no history: the answer is unknown.
- **`status <id>`.** One `tracker` row per reference found (section `trackers`), naming the record it resolves to, with up to three `via: trailer <commit> <Key>: <subject>` lines. The trailer gains `tracker=found|none|unknown`; with `unknown`, a note says why (a shallow clone, the limit, unread trailers, no Git, an unreadable `links.toml`). The exit code is unchanged.
- **`why <decision>`.** Each decision row gains up to three `tracker:` lines (`<ref> via trailer <commit> <Key>`), or one `tracker: unknown (<why>)` line when nothing was found over a partial walk.
- **`uses <reference>`.** A target in one of the forms lists the commits whose counted trailers name it (section `trailers`), each with the records at the paths it touched (`touched:` lines), over the KB root's history with the same limit; the trailer gains `tracker=`. A reference that is also a record (a ticket) gets these rows after its referrers.
- **Never stored.** Nothing derived from history is written to the index: each answer reads Git, so an index rebuilt on another machine is unchanged, and the same history gives the same rows. Session start does not walk history.
- **As of a commit.** With `--at COMMIT` the walk starts at that commit (the trailer half #43 left to this issue).

**As built, tested:** `crates/writfold-kb/src/history/` (the walk, `links.toml`, the trailer reader with seeded property tests), `crates/writfold-runtime/src/git/kb_history.rs` (one `git log -z --name-only` spawn), `crates/writfold-kb/src/verbs/tracker.rs` (the rows), and through the binary `crates/writfold/tests/kb_trackers.rs`: the rows with their commits in `status`, `why` and JSON; another clone gives the same rows; an uncounted key, the subject and prose add nothing; `uses` of a reference and of a ticket; `--at`; `none` over a whole walk and `unknown` for a shallow clone, a cut walk, an unread trailer and a KB outside Git (removing the shallow member from the walk fails it); no trailer among `uses` or `impact` of the record and `index verify` clean; `links.toml` declaring a key and a broken one. Not built: tracker URL forms beyond GitHub's issue and pull URLs (a team declares other forms as regular expressions over the reference as written), `#N` and `owner/repo#N` are not read as the same item, and a commit message holding the bytes 0x1E or 0x1F is misread.

## Decision log

- 2026-11-20: written from the mission roadmap and design §9 when the RFC process was adopted.
- 2026-11-21: owner decision ([#40](https://github.com/writfold-dev/writfold/issues/40), question 6): split. `--at COMMIT` (read-only, no kernel) is planned for v0.6.0; trailer and tracker links wait for the tracker vocabulary and stay Later.
- 2026-12-03: the `--at` half accepted under the standing rule (owner, 21 November 2026) when work started on [#43](https://github.com/writfold-dev/writfold/issues/43), and amended as built in v0.6.0-dev.61 (no cache file, no citation verdict, eight verbs; law `Calculus.asOf_needs_commit`). The links from history are not accepted by this line: they stay blocked on the tracker vocabulary ([#31](https://github.com/writfold-dev/writfold/issues/31)).
- 2026-12-03: the links from history accepted under the standing rule (owner, 21 November 2026) when work started on [#31](https://github.com/writfold-dev/writfold/issues/31) (v0.6.0-dev.62), on the default vocabulary of the 29 November comment; proof obligations first (`proofs/Calculus/History.lean`: a derived edge is never a live link; "no tracker item" needs the whole walk, law U). No index table: each answer reads Git.
- 2026-12-03: links from history built in v0.6.0-dev.62 as accepted above; `implementation: complete`.
