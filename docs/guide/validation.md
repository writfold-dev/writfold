# Is what I am reading still true?

> **Status:** built in v0.3.0-dev.1; `kb check` built in v0.4.0-dev.1, with its plan line; kind declarations built in v0.5.0-dev.1; renames with edits followed in v0.5.0-dev.2; `kb repos` and partial-clone detection built in v0.5.0-dev.3. `find --eval`, the guard conformance cases and the re-check of a draft's cited evidence on every read built in v0.6.0-dev.1. `kb lint` (with `--records`) and the `check definitions` row built in v0.6.0-dev.2.

`kb check` checks citations, the index and gate evidence together. Check a delivery draft separately with `deliver check`. For a decision, start with `kb why`. None of these commands fetches from a network.

## Reading an accepted decision

`[accepted]` is the recorded state. A changed design, stale citation and declared dispute can all appear beside it. `kb why` reports all three separately for each live decision (`accepted`, `landing`, `applied`, `verified`); `kb context` does so only for its primary decision. `kb status ID` adds only the acceptance comparison. None changes the decision.

- **`acceptance`** compares the workflow 3 `accepted_revision` with the design in the file. Editing the title, target source, Why or Evidence can give `changed` even if every citation is fresh. Changing only `updated` or the Decision log leaves it `unchanged`. On a mismatch, inspect both revisions and the file's Git history. `unavailable` is not a mismatch: a missing or invalid version 3 pin makes the read partial; [legacy absence](kb-layout.md#knowledge-bases-not-written-by-writfold) alone does not.
- **`evidence`** counts non-illustrative citations in that file, repeats included. `cached fresh` requires a complete scan, at least one citation and a fresh verdict for each. These reads use cached checks and usable receipts; they never start checkers. `none` means no citations. One stale check suffices for `stale`, even beside an inconclusive verdict (`unknown`) or a missing check (`unchecked`).
- **`conflict`** points to a [relationship file](kb-layout.md#records) and line, in either direction, even if `--rel` filters out the neighbour. Check the other ID and its whole-file Git blob, not its design revision. `declared` means someone wrote a `disputes` link with `status` `explicit` or `confirmed`. Writfold neither infers a contradiction from prose nor decides who is right. Silence is not agreement.

A declaration needs two distinct, live `proposal/decision/…` IDs with the same nonempty `target_source`. Compare `project`, `target`, `target_revision`, `scope` and `environment` literally: both absent is fine, one-sided is unknown. A known different scope or a retired link is out. A missing endpoint, missing or `disputed` status, or nonempty `applicability` (even `all`) leaves the dispute unresolved. A successor does not inherit the link. With [`--at COMMIT`](kb-layout.md#answers-as-of-a-commit---at), read acceptance and disputes from that tree, without citation verdicts.

### Recover a warning that did not fit

In an empty disposable Git repository with `WRITFOLD_KB` unset, try two older decisions:

```sh
mkdir -p inventory/assets inventory/relationships
echo '{"id":"ledger","kind":"service"}' > inventory/assets/ledger.json
for name in batch single; do
  mkdir -p "proposals/decision/$name"
  cat > "proposals/decision/$name/proposal.md" <<EOF
---
id: decision/$name
kind: decision
title: $name
status: accepted
target_source: ledger
---

## Why

Use $name writes.
EOF
done
echo '{"type":"disputes","from":"proposal/decision/batch","to":"proposal/decision/single","status":"explicit"}' > inventory/relationships/pair.json
git add inventory proposals
git commit -qm 'Record both decisions and their dispute'
writfold kb context proposal/decision/single --budget-tokens 1
writfold kb context proposal/decision/single
```

Expect exit 2 twice. First, no row fits: look for `conflicts=1`, `conflict_omitted=1`, `coverage=partial` and a note naming `pair.json`. Retry with the normal budget as above or use the trailer's `needs` as `--budget-tokens`. Now look for `declared`, `proposal/decision/batch` and `inventory/relationships/pair.json:1`. Coverage can be complete and still report a dispute.

In this example only, change `explicit` to `inferred` in `pair.json` and run `writfold kb why proposal/decision/single`. Expect `conflict_inferred=1`, exit 0. The link records a guess, not a declaration.

**Check the snapshot.** `index-pin-unavailable` means the shared index moved or its pin could not be verified. Retry the read. Live dispute revisions use the same whole-file Git conversion as pinned record citations, including path-specific line-ending rules; historical ones name the already stored blob.

**Detail is not a page.** A cursor retrieves rows, not a sixth `why` citation or sixth conflict notice. Five fresh `cite` lines can hide a stale sixth: look for `scanned=6 fresh=5 stale=1` and `omitted=1` under `evidence`. Read the file at `next` for all tokens. Run `writfold kb stale 'PATH'` on that file for non-fresh rows (may start checkers and update the cache; `--cached` does neither). `context` selects at most five non-fresh citation rows. Omitted citation detail alone is harmless; an undelivered conflict notice makes coverage partial. Inspect the relationship files in Git for notices past five.

**A cut is different.** Unknown or unchecked evidence, unresolved disputes and cut scans make coverage partial. `cut=yes` means citation counts cover only the scanned part; a stale check or declaration already found still counts. For a work cut, retry by exact ID, for example `WRITFOLD_KB_WORK=200000 writfold kb why proposal/decision/single`. The default is 100,000 each for decision files, raw citations and relationship files across the answer. Raising it does not lift the 4 MiB per-file read limit. See [JSON counts](json.md#decision-readings).

## Citations: `kb stale`

```text
$ writfold kb stale
cite web:https://example.invalid/wiki/harbor [expired] at seen:2026-01-01T00:00Z @harbor/STATUS.md:10 !expired
cite record:ktlo/2026/hbr-101-slow-ledger-flush.md [changed] at 4ba5227faf95 (21) state todo → done @harbor/STATUS.md:11 !changed
cite code:demo-service:src/batch.rs:2-4 [unverifiable] at none repo-not-local @proposals/decision/2026-03-02-batch-ledger-writes/proposal.md:31 !unverifiable
asset harbor-api [active] verified_at 2026-01-05 ttl 30d @inventory/assets/harbor-api.json:10 !past-ttl
investigation inv:2026/2026-06-01-flush-stalls-again [open] opened after sig:fsync-stall was marked fixed @investigations/2026/2026-06-01-flush-stalls-again/README.md:7 !regression
# coverage=complete records=48/48 shown=9 omitted=0 checked=11 stale=4 unverifiable=5 kb=4ba5227faf95+dirty:21 index=fresh cursor=none q=4b50c68a7933
```

(Four of the nine rows are left out here.) `stale` prints one row per citation that is not fresh. Narrow it with `stale <project>` or `stale <path>`.

A fresh citation has no row. When any checked citation is fresh, one note says so, naming the first three and counting the rest (from v0.6.0-dev.59, [#339](https://github.com/writfold-dev/writfold/issues/339)), so a run with nothing stale still says what it checked:

```text
$ writfold kb stale
# note: 1 of 1 checked citation(s) found fresh: code:scratch:replay/timing.txt:1-3 @runs/run-20261203T083947Z-b4b0be/artifacts/20261203T083955Z-316193.json:6
# coverage=complete records=35/35 shown=0 omitted=0 checked=1 stale=0 unverifiable=0 kb=228bb3933d50 index=fresh cursor=none q=4b50c68a7933
```

More than three read `… found fresh: A @p:l, B @p:l, C @p:l (+N more)`. Rows, counts and the trailer are unchanged; in JSON it is one more entry of `notes`. `stale --offline`, which checks few kinds, adds no such note.

`stale` scans the KB's records. A file Git lists under the KB that is not a record kind (a `.txt`, `.yaml` or `.toml` beside the records) and holds a citation token is not scanned: it is counted as `unscanned=N`, the first are named in a note, and the answer is partial (exit 2) until it moves into a record or out of the KB (from v0.6.0-dev.35, #217). Dot-paths such as `.writfold/`, a run's observations, receipts and evidence, and `inventory/cursors/` are out by the layout and are not counted.

| Flag | Meaning | What to do |
|---|---|---|
| `!moved→a-b` | the cited lines are intact at a new range or path | usually nothing; re-cite when convenient |
| `!changed` | the cited lines were edited, or a cited record changed state, or a cited declaration of the vocabulary (a `kind=vocab` token) or part of it no longer has the pinned digest | read the source again before relying on the row |
| `!gone` | the file or lines no longer exist, or a cited vocabulary declaration or part is no longer declared (said only when its directory was read whole) | find what replaced them |
| `!renamed→<name>` | a `kind=vocab` citation whose declaration is now under another name, with the same body | re-cite under the new name |
| `!expired` | a time-limited citation (`ttl`, or its kind's `default_ttl`) ran out | look again and re-cite |
| `!unverifiable` | no local clone of the cited repository (`repo-not-local`), bytes a partial clone lacks (`blob-not-local`), a Git failure in that clone (`git-error: …`); or a token without `seen=`, or without a field its kind declaration requires (the reason names it) | add or replace the clone ([`kb repos`](#local-clones-kb-repos)), or complete the token |
| `!superseded→<id>` | a decision was replaced | follow the arrow |
| `!successor-unknown` | a replaced decision's `superseded_by` chain has a gap, a branch, a cycle or more than 16 links, so no current successor can be told (from v0.6.0-dev.65) | fix the `superseded_by` field the line names |
| `!past-ttl` | an asset's `verified_at` plus `ttl` has passed | verify the asset |
| `!unverifiable` on an asset | its `verified_at` is not a date, or its `ttl` is not `<N>d`, `<N>h` or `none`; the row says which ([#942](https://github.com/writfold-dev/writfold/issues/942)). An asset without `verified_at` is not judged | write the value in one of those forms |
| `!regression` | an investigation opened after its signature was marked fixed | the fix may not have held |

Code citations are checked against local clones only ([below](#local-clones-kb-repos)).

A record citation that pins a revision (`blob=`, from v0.6.0-dev.65, [#256](https://github.com/writfold-dev/writfold/issues/256); [kb-layout](kb-layout.md#a-citation-of-a-record-at-a-revision)) also reads `!changed` when the record's file moved under the same state, and its row keeps the record's state apart from the reading's currency:

```text
cite proposal:decision/2026-03-02-batch-ledger-writes [changed] at c49b4bbacf2d revision 1e78d437 → 350b3858 @harbor/STATUS.md:15 !changed
  record: proposal/decision/2026-03-02-batch-ledger-writes [accepted] @proposals/decision/2026-03-02-batch-ledger-writes/proposal.md:5 !stale
  old: 1e78d437 at d5db758bda80: writfold kb status proposal/decision/2026-03-02-batch-ledger-writes --at d5db758bda80
```

`[accepted]` is the record's state; `!stale` says the reading no longer holds. A proposed record that has not moved reads `record: … [proposed]` with no flag. `old:` is where the cited text can still be read; `old: … [unresolved]` when no commit of this clone holds it.

A cited file that is no longer at its path is followed (built in v0.5.0-dev.2). An unchanged file found at another path is `!moved→<path>:a-b`. A file renamed with edits is found by Git's rename detection from the cited `rev=` to the checked commit, and is `!moved→<path>:a-b` only when the cited lines are found intact in the new file; otherwise it is `!gone` with the detail `renamed to <path>; span not found`. A renamed file is never reported fresh, even when the cited lines kept their numbers. A token without `rev=`, or whose commit is not in the local clone, stays `!gone` and the detail says why. At most 64 distinct cited commits are followed per `stale` run; citations of the rest are `!gone` with `rename-unchecked`.

The read verbs (`brief`, `why`, `context`) show the same flags from cached verdicts and count them in the trailer (`stale=N`), so a stale source is visible without running `stale` first. The session-start hook prints one line counting the same cache ([hooks](hooks.md#what-session-start-injects)). Only `stale` rewrites the cache: a moved repository head, or a new or changed kind declaration, shows in the read verbs after the next `stale`.

Kinds other than `code`, `gate`, `record` and `proposal` are checked by time, and a token without `ttl=` never expires unless its kind declares a default. Declare a kind's lifetime, an `immutable` rule or required fields in `.writfold/sources/<kind>.toml` ([kb-layout](kb-layout.md#a-citation-token)). A declaration that cannot be read makes `stale` exit 3 naming the file; `kb check` shows that on its `stale` row. `stale --offline` reports a token as `due` by the same lifetime, and never an `immutable` one.

A kind declared `checked` is asked of an external checker, `writfold-check-<name>` on `PATH`, and only `stale` (without `--offline`) runs it: one process per kind per run. Every other reader, `gate status` and `kb check`'s gate row among them, uses the verdict `stale` cached, or a newer usable committed check receipt (`brief`, `context`, `why` and session start too, from v0.6.0-dev.13). A checker that is absent, fails or times out leaves its tokens `unverifiable` with the reason, never fresh; the trailer counts `checker-absent=` when one is missing. See [checkers](checkers.md) (built in v0.5.0-dev.2).

### Local clones: `kb repos`

`stale` finds the clone for a citation's `repo=<name>` by the first of these rules that names a Git repository (a work tree or a bare repository):

1. **map**: the file `writfold/repos` inside the KB's Git directory (`.git/writfold/repos`; never committed). One `<name> <path>` per line: the name, whitespace, then the rest of the line as the path. Lines starting with `#` and blank lines are skipped. Use absolute paths: a relative one is read from the working directory of the command.
2. **search-root**: `$WRITFOLD_KB_REPOS`, a `:`-separated list of directories. For `repo=org/svc` each root is tried as `<root>/org/svc`, then `<root>/svc`; for `repo=svc`, `<root>/svc`.
3. **path**: a `repo=` that is an absolute path.
4. **url**: a `url=` field of the form `file://<path>` (the first such token of that repository).

A `repo=` that is empty or contains `..` is never resolved.

`writfold kb repos [--missing] [--json]` (built in v0.5.0-dev.3) prints one row per repository named by a code or gate citation: `local`, `partial`, `ambiguous` or `missing`, the number of tokens naming it and the first of them, then the clone's details. It reads the clone's `config` and `FETCH_HEAD` files and spawns Git a few times per found repository (to resolve each remote's default branch, see *Which commit is judged* below); a missing repository spawns nothing.

```text
$ writfold kb repos
repo demo-service [local] tokens=6 @harbor/evidence/flush-latency.md:3
  resolved: map @/home/me/src/demo-service/.git
  target: origin/main 1f0c9a3b7d2e
  fetched: 2026-11-12T08:30:04Z
repo ghost [missing] tokens=2 @lantern/notes.md:4
  url: https://example.invalid/org/ghost.git
# note: a missing repository's citations are unverifiable: name its clone in <git dir>/writfold/repos or clone it under a $WRITFOLD_KB_REPOS root
# coverage=complete records=48/48 shown=2 omitted=0 repos=2 missing=1 partial=0 kb=4ba5227faf95 index=fresh cursor=none q=471299c02e39
```

| Line | Meaning |
|---|---|
| `url:` | the `url=` of one of the repository's tokens, when any has one |
| `resolved:` | the rule that found the clone (`map`, `search-root`, `path`, `url`) and its Git directory |
| `target:` | the commit `stale` checks against, the ref that gave it and, when the clone has several remotes, what each names (`upstream/main 9e7dc58202b5 (origin names another repository; upstream names it)`); or `none` with the reason (`target-ambiguous: …`) |
| `fetched:` | the modification time of the clone's `FETCH_HEAD`, or `none` when it has never fetched |

`--missing` keeps only the `missing` rows; the trailer still counts every repository (`ambiguous=N` among them). The exit code is 2 when any repository is missing or ambiguous and 0 otherwise. In `--json` each row is `{"kind":"repo","id":<name>,"status":…,"text":"tokens=N","path":…,"line":…,"more":[{"label":"url"|"resolved"|"target"|"fetched","text":…,"path":…}]}`; the clone's Git directory is the `path` of the `resolved` entry.

**Which commit is judged** (built in v0.6.0-dev.26, [#179](https://github.com/writfold-dev/writfold/issues/179), [RFC](../rfcs/2026-11-27-citation-target.md)). A citation is judged at one commit of the clone, chosen by a proved rule (`writfold_core::target::choose_in`), not by the name `origin`:

0. A repository declared in the KB (`.writfold/repos/<slug>.toml`, built in v0.6.0-dev.28, [#197](https://github.com/writfold-dev/writfold/issues/197)) is its declared `url` (or a `mirrors` entry) and nothing else: only a remote at one of those URLs is a candidate, whatever a token's `repo=` and `url=` say, and a clone with no remote there is ambiguous, never judged at its own `HEAD`. A declared `ref = "release"` is that branch of the remote; a branch that is not there is ambiguous. The choice is `writfold_core::target::choose_in` (proved; with `declared = false`, it follows rules 1–4 below). `kb repos` prints `(declared: .writfold/repos/<slug>.toml; <remote> is its url)` and has a row for a declared repository even when nothing cites it yet.
1. A `ref=` on the clone's line in the local map decides, declared or not: `org/service /src/service ref=refs/remotes/upstream/main`. A `ref=` that does not resolve is ambiguous; it is never replaced by a guess.
2. A clone with no fetched remote (a fresh `git init`, a bare or mirror clone) is judged at its `HEAD`.
3. Otherwise only the remotes that name the cited repository are candidates, the strongest naming first: the URL equals the token's `url=`; the URL's path ends in a qualified `repo=` (`org/service`); its last segment equals an unqualified `repo=`; or the clone was named for it (by the map or a path) and this is its only remote. A remote whose URL names another repository, such as your fork, is never a candidate.
4. A candidate's default branch is its `refs/remotes/<remote>/HEAD`, else the branch that the other remotes' `HEAD`s name (`git remote add` sets no `HEAD`). A candidate without one, or two candidates at different commits, is ambiguous.

An ambiguous clone's citations read `unverifiable (target-ambiguous: …)`, never `gone`, and `kb repos` shows it `[ambiguous]` with what each remote names. A citation whose cited commit is ahead of the chosen target (the target is an ancestor of `rev=`) reads `unverifiable (target-behind: … fetch)` where it would have read `changed`, `moved` or `gone`; `fresh` is kept (`writfold_core::referent::settle`). A clone with one fetched remote that names the repository, or none, is judged at the same commit as before.

**Partial clones.** A clone made with `--filter` (its config sets `extensions.partialClone` or a remote's `promisor`) lacks blobs, and KB reads never fetch. `kb repos` shows it as `partial`. Since v0.6.0-dev.28 ([#182](https://github.com/writfold-dev/writfold/issues/182)) `stale` decides its code citations by blob id, which a blobless clone holds in its trees: the cited blob at the cited path is `fresh`, and a cited blob found at another path is an exact rename. Another blob is decided from its bytes when they are in the clone; otherwise the citation reads `unverifiable (blob-not-local: …)`, never `changed` or `gone` (`writfold_core::verdict`, proved: a fetch only ever refines the answer). A cited path absent at the target whose blob is nowhere in its tree reads `path-not-followed`: a full clone follows it through history as a rename with edits. Since v0.6.0-dev.29 ([#215](https://github.com/writfold-dev/writfold/issues/215)) the clone's `kb repos` row counts them (`blobs: 3 decided, 2 need contents (1 to fetch)`), and `kb repos --need-blobs` prints `<clone git dir>\t<blob id>` for each blob a verdict still needs. Writfold spawns no network Git; fetch them yourself, for example

```sh
writfold kb repos --need-blobs | while IFS="$(printf '\t')" read -r dir blob; do
  git --git-dir "$dir" cat-file blob "$blob" >/dev/null   # fetches from the promisor remote
done
```

and run `stale` again. A clone without the target's trees reads `tree-not-local`. Gate citations, which need only commits, are checked as before. Detection reads the config file only; a promisor setting that comes through an `[include]` is not seen, and then Git's refusal to fetch shows as `git-error: …` instead. Any Git failure in one clone makes only that repository's citations `!unverifiable` with `git-error: <exit and first stderr line>`; the other repositories are still checked.

**Which clone to make.** Use a full clone, bare or not. A shallow clone (`--depth`) holds every file at its newest commit but not the history behind it. What the bytes at the target decide reads the same as in a full clone: a token with `blob=` at an unchanged path, and a token with `span=` whose file holds another blob (the span is searched there). What needs the cited commit (a token with neither `blob=` nor `span=`, a path renamed with edits or deleted since) reads `unverifiable` `history-not-local`, never `changed` or `gone`, until `git fetch --unshallow`. `kb repos` marks such a clone `history: shallow`. A token with `blob=` claims the whole file: when the file at the target holds another blob and is longer than the span search limit, so its span is not searched, it reads `changed (unsearched: file too long)` even if the span itself is unchanged. That is the `blob=` claim's own answer, kept on purpose ([#216](https://github.com/writfold-dev/writfold/issues/216)); cite a shorter file or a narrower path where that matters. Since v0.6.0-dev.17; earlier binaries reported those citations changed or gone. A partial clone (`--filter=blob:none`) decides by blob id what needs no bytes (above), and reads `blob-not-local` for what does. For a clone that only feeds `stale`, `git clone --mirror` is the simplest: `git fetch` keeps its branches and `HEAD` current (a plain `--bare` clone has no fetch refspec, so fetching does not move its branches).

**The trusted-KB shortcut.** When every `url=` in the KB is one you would clone anyway, this script clones every missing repository into the first search root and fetches every resolved clone (it needs `jq`, and a `url=` on at least one token of each repository). It fetches whatever the KB's text names, so on a KB you did not write, or a machine with limited storage, plan the clones first (next section).

```sh
#!/bin/sh
set -eu
root=${WRITFOLD_KB_REPOS%%:*}
writfold kb repos --missing --json --budget-tokens 100000 |
  jq -r '.rows[] | [.id, ((.more[] | select(.label == "url") | .text) // "")] | @tsv' |
  while IFS="$(printf '\t')" read -r name url; do
    if [ -n "$url" ]; then git clone --mirror -q "$url" "$root/$name"; else echo "no url= for $name" >&2; fi
  done
writfold kb repos --json --budget-tokens 100000 |
  jq -r '.rows[].more[] | select(.label == "resolved") | .path' |
  while read -r dir; do git --git-dir="$dir" fetch -q --prune origin || echo "fetch failed: $dir" >&2; done
```

Run it from the KB with `WRITFOLD_KB_REPOS` set, then on a timer, for example `*/30 * * * * cd ~/kb && WRITFOLD_KB_REPOS=~/src/cited ~/bin/writfold-repos-sync` in `crontab -e`. Writfold itself never clones or fetches.

### Which clones to provision

On a new machine a KB can index cleanly while most of its code citations have no clone. Decide which clones this handoff needs, by the evidence they settle, before cloning anything. `docs/guide/recipes/clone-coverage.py` walks the stages; `apps/writfold/tests/kb_clone_coverage.rs` runs it on a disposable KB citing three repositories (the output below is from that setup, `$DEMO` its directory).

1. **Inventory** (no network, no Git write). Every repository the KB cites, its state here, and its token count. A `url=` is shown for review, never fetched. A partial clone is not `missing`: `kb repos --missing` alone does not list it.
2. **Shortlist** (no network, no Git write). Missing and partial repositories, not stores, in this order: those named by gate citations first, since a gate needs that evidence, then by descending token count. A token count ranks candidates. It does not promise fresh citations: a clone turns `repo-not-local` into a real verdict, which may be `changed`. Stop at your storage or time budget; there is no fixed number. A pinned store with a usable recorded verdict ([stores](stores.md), `recorded_max_age`) answers without a clone. An ordinary repository judged at a moving head cannot, and a recorded verdict never says that head is still fresh.
3. **Provision** only what you approved. `provision APPROVED --into DIR` reads `<repo> <origin>` lines you wrote, mirrors each into `DIR`, names it in the KB's local map, and reports the storage it took. It never updates or prunes an existing clone. `--depth 1` is a sound cheap first stage when the citations carry `blob=` or `span=`. The rest read `history-not-local` until that one repository is deepened (`git fetch --unshallow`).
4. **Compare** citation verdicts before and after, by verdict and reason. "Still unverifiable" is a row of its own, with its reason.

```text
$ python3 clone-coverage.py inventory
repo             status    tokens  url (shown for review, not fetched)
alpha            missing        4  https://example.invalid/alpha.git
beta             missing        3  https://example.invalid/beta.git
gamma            partial        2  https://example.invalid/gamma.git
# repos=3 missing=2 partial=1
# a partial clone is not `missing`: `kb repos --missing` does not list it
$ python3 clone-coverage.py shortlist
 # repo             status    tokens  why
 1 beta             missing        3  named by a gate citation
 2 alpha            missing        4  token count
 3 gamma            partial        2  token count
# review this list; write the approved `<repo> <origin>` lines yourself
$ python3 clone-coverage.py verdicts --save ../before.json
     2  fresh
     7  unverifiable repo-not-local
$ python3 clone-coverage.py provision ../approved.txt --into ../clones --depth 1
alpha: $DEMO/clones/alpha.git 220 KiB (depth 1)
# provisioned 220 KiB on disk; named in $DEMO/kb/.git/writfold/repos
$ du -sk ../clones/alpha.git ../full/alpha.git
220	../clones/alpha.git
948	../full/alpha.git
$ python3 clone-coverage.py compare ../before.json ../after.json
before  after  verdict and reason
     2      6  fresh
     7      3  unverifiable repo-not-local
```

Here `approved.txt` names only `alpha`. `beta` stays missing on purpose, so its three citations, the gate citation among them, still read `repo-not-local`. `alpha`'s four `blob=` citations read fresh from a shallow mirror taking a quarter of a full one's storage. `gamma`'s two `blob=` citations read fresh from its partial clone by blob id (since v0.6.0-dev.28).

## The index: `kb index status | verify | rebuild`

The index is a local SQLite file derived from the tracked files. Every read compares it with the KB's current commit and dirty files and refreshes it in place; the trailer says `index=fresh`, `index=refreshed:N` or `index=rebuilt`. There is no sync step to remember.

```text
$ writfold kb index verify
table files [equal] rows=48 sha256=e631412d26b3
table records [equal] rows=29 sha256=9eb0eb8bbeb8
table citations [equal] rows=12 sha256=88ac93420510
table edges [equal] rows=64 sha256=fccad85980c8
check fts-integrity [ok]
check sqlite-integrity [ok]
check trigram-index [equal] documents=48 entries=21930
check substring-probes [equal] texts=32
# coverage=complete records=48/48 shown=14 omitted=0 kb=4ba5227faf95+dirty:21 index=fresh cursor=none q=a5a6a505dff3
```

(Eight table rows are left out, and the figures of the last two rows are illustrative.)

- `index status` shows the pin and counts per record kind. Files Git ignores are outside the index's universe by the KB's own `.gitignore`: `ignored=N` in the trailer and a note naming the first (from v0.6.0-dev.35, #218).
- An in-place refresh (any read after an edit) rewrites only the links of the files whose references changed; a changed record, alias or duplicate resolves every link again. `index status` shows which, as `last-refresh: files=N graph=skip|delta|whole edges-deleted=N edges-written=N` (from v0.6.0-dev.14).
- `index verify` builds a second index from scratch and compares every table. Use it when an answer looks wrong. Both sides are streamed, one row at a time (from v0.6.0-dev.14; on a generated 2-million-edge KB its peak memory fell from 2.5 GB to 19 MB), and it needs disk beside the index for a copy of it and a second index. The live index is read-locked only while it is copied, so other processes read and refresh it while verify rebuilds and compares. `check fts-integrity` is FTS5's own `integrity-check` of the word index; `check sqlite-integrity` asks SQLite of every page of the file and compares each of its indexes with its table (from v0.6.0-dev.91.6); `check trigram-index` compares the entries of the trigram index with the rebuild's, document by document, and checks its structure. A rebuild makes those entries with the same function, so `check substring-probes` does not rest on it: from v0.6.0-dev.90.4 a few texts taken from the stored files are searched plainly in every one of them and asked of the trigram index, and a file the index does not name is printed with the text. Verify writes nothing to the live index unless it replaces it, and replaces it only if nothing was committed to it since the copy. A difference replaces the index only while the KB and the live index are both still where they were compared; if either moved meanwhile, nothing is replaced, a row that does not match reads `[moved]` and not `[differs]`, and the answer is partial (exit 2): run it again ([RFC](../rfcs/2026-11-21-streamed-verify-same-pin-repair.md)).
- `index check` (from v0.6.0-dev.90.2) derives every file again, builds no full-text index, and compares every row of every table with the index, then runs `integrity-check` on a copy of the word index. It takes a fraction of a verify and repairs nothing: a difference is exit 1 and names `index verify`. It does not compare the entries of the trigram index or run the substring probes, and says so in a `check trigram-index [skipped]` row with the last commit at which they were equal to a rebuild and the files re-derived since. An older version that refreshes the same index does not count them, and the row then says so until the next verify or rebuild. `kb check` runs this.
- While it runs, `kb index check` needs free space of about two and a half times the size of the index, and `kb index verify` about 2.7 times, all of it in the directory of the index: the copy, the rebuild and SQLite's sorter files (up to 0.8 of the index). Set `SQLITE_TMPDIR` to put the sorter files elsewhere. When the disk is full the command stops with `database or disk is full in <directory>` and changes nothing.
- Run `index check` on a schedule, for damage no read meets. SQLite's own check calls such an index sound, because each table is: a row lost from one table, and a row that holds other text than its file (from a lost row of the table of names, which lets a refresh leave old text behind). From v0.6.0-dev.90.5 ([#1263](https://github.com/writfold-dev/writfold/issues/1263)) a command that reads also counts the rows of `fts`, `tri` and the table of names before it answers, and rebuilds when they differ; a refresh that finds no row for a file it must replace rebuilds too. What is left for `index check` is what counts cannot see: a row with other text, and losses that leave the counts equal. It does not compare SQLite's own indexes with their tables: a disagreement there, both well formed, is found by `index verify` alone (`check sqlite-integrity`), so run that too, less often.
- `index rebuild` replaces the index. Deleting the file has the same effect; the next read rebuilds it.

### The allocator of the musl build (#1211)

The released `writfold` allocates with jemalloc 5.4.0 (the `tikv-jemallocator` crate) under C's own names, so SQLite's allocations and Rust's go to it. musl maps and unmaps as buffers come and go, and a cold `index rebuild` spent about a quarter of its CPU time in the kernel for it. Measured on 24 December 2026 on a loaded machine, release musl binaries, user plus system CPU, on generated KBs of 10, 66 and 215 MB:

| | musl's malloc | jemalloc |
|---|---|---|
| cold `index rebuild`, 66 MB | 22.0 s | 17.3 s |
| cold `index rebuild`, 66 MB, each file's trigrams once (#1235) | 16.7 s | 11.5 s |
| `index verify`, 66 MB | 30.2 s | 22.8 s |
| `hook pre-tool-use` | 0.96 ms | 1.00 ms |
| `--version` | 0.52 ms | 0.67 ms |
| peak memory of one `find`, 66 MB | 9 MB | 12 MB |
| peak memory of `index verify`, 66 MB | 107 MB | 149 MB |

The price is memory: jemalloc keeps what is freed until the process ends. Settings that give it back at once lose most of the gain (a rebuild 10% faster, not 23%), so the build keeps the thread cache and takes only the one-arena, small-cache profile of `.cargo/config.toml`. jemalloc reads `MALLOC_CONF` from the environment and `/etc/malloc.conf`, so either changes these settings for a run.

`scripts/release build` refuses a `writfold` that does not report jemalloc's settings when `MALLOC_CONF=stats_print:true` asks. Everything C allocates reaches it: musl's `malloc`, `free`, `calloc`, `realloc` and `posix_memalign` are not linked, and what musl hands to a caller (`strdup`, `getline`, `realpath`, `scandir`) is allocated through those names. musl keeps a private allocator for objects only it frees. `writfold-agent` and `writfold-crawl` keep musl's.

## Gate evidence: `gate status` and `gate verify`

`gate status` recomputes every gate's standing from definitions, receipts and the present bytes. Nothing is stored, so there is nothing to refresh:

```text
$ writfold kb gate status
gate unit [stale] mechanical pass exit=0 at harbor-api@4be03f7897b6+dirty:2 scope=01cc14a55a8f paths=2 @runs/run-…/gates/unit-20261112T211036Z-f5f8fb.json:1 !stale
  why: changed in scope: src/audit.rs, src/ledger.rs
  next: writfold kb gate run unit
```

`gate verify <receipt>` re-runs the recorded command at the recorded commit in a temporary worktree and answers `agree`, `disagree`, `inconclusive` or `unverifiable`. A receipt taken on uncommitted bytes is unverifiable, and says so:

```text
$ writfold kb gate verify runs/run-…/gates/unit-20261112T211036Z-f5f8fb.json
verify unit-20261112T211036Z-f5f8fb [unverifiable] the receipt's subject had 2 dirty in-scope paths; no commit reproduces it @runs/run-…/gates/unit-20261112T211036Z-f5f8fb.json:1 !unverifiable
```

More in [gates](gates.md).

## Handing a change over: `handoff check`

`handoff check --policy REV --candidate REV` is what a receiver runs before taking a change: it reads the required gates (`.writfold/handoff.toml`) and their definitions at the policy revision, and accepts only a current mechanical pass for each, never a waiver or attestation, a plan's skip, or evidence it could not all read. Read-only; nothing is run. Taken on 21 November 2026 on a scratch KB:

```text
$ writfold kb handoff check --policy b12dadf --candidate HEAD
handoff unit [refused] no-evidence: not run; next: writfold kb gate run unit --run run-20261121T185715Z-32b6ea !no-evidence
  instructions: .writfold/gates/unit.toml at b12dadf8d0a1
# coverage=complete records=12/12 shown=1 omitted=0 required=1 refused=1 handoff=refused …
$ writfold kb gate run unit
$ writfold kb handoff check --policy b12dadf --candidate HEAD
handoff unit [accepted] satisfied by a current mechanical pass
  instructions: .writfold/gates/unit.toml at b12dadf8d0a1
  evidence: receipt taken at b12dadf8d0a1 @runs/run-20261121T185715Z-32b6ea/gates/unit-20261121T200816Z-bfc9d9.json:1
# coverage=complete records=13/13 shown=1 omitted=0 required=1 refused=0 handoff=accepted …
```

Exit 0 when accepted, 2 when refused. Every refusal is listed in [gates](gates.md).

### Rehearsing a cutover

A read-only pass shows that a KB indexes and answers. It does not show that a required gate ran, or that a change can land under the receiver's rules. `docs/guide/recipes/cutover-rehearsal.sh DIR` walks one change through every step, in a disposable directory, with two roles and two clones each. `apps/writfold/tests/kb_cutover_rehearsal.rs` runs it; the output below is from one such run (paths shortened).

1. **The author** records a decision, fills its research, alternatives and acceptance gates, and moves it to `proposed` and then `accepted`. The author commits the candidate on a branch and works in a run under the `ship` plan (`build`, `test`, `lint`). Then the author runs `build`, runs `test` under a definition weakened in the work tree (never committed), and skips `lint`. The author's own summary reads well:

```text
$ writfold kb gate lines
Gates for service@a8af71869aaf (writfold kb gate, run run-…-11bbd8): 2 of 3 satisfied, 1 skipped; plan complete-with-exceptions
build: satisfied pass exit=0 runs/run-…-11bbd8/gates/build-….json
lint:  skipped
test:  satisfied pass exit=0 runs/run-…-11bbd8/gates/test-….json
```

2. **The receiver**, in its own clones, judges that evidence at the trusted policy revision, whose `.writfold/handoff.toml` requires all three. The receiver refuses it:

```text
$ writfold kb handoff check --policy 93e0a32 --candidate a8af718 --run run-…-11bbd8
handoff build [accepted] satisfied by a current mechanical pass
handoff test [refused] definition-changed: the run's receipts were made under another definition than .writfold/gates/test.toml at 93e0a32e2e91; next: run the policy's definition on the candidate: writfold kb gate run test --run run-…-11bbd8 !definition-changed
handoff lint [refused] no-evidence: not run; next: writfold kb gate run lint --run run-…-11bbd8 !no-evidence
# … required=3 refused=2 handoff=refused …
```

3. **The receiver runs every required gate itself**, into its own run. It runs on the candidate's files, but with the policy revision's `.writfold/` checked out over the candidate's (`git checkout POLICY -- .writfold`): a gate is run from the definitions the receiver trusts, never from ones the candidate brings. Then it checks its own run:

```text
$ writfold kb handoff check --policy 93e0a32 --candidate a8af718
handoff build [accepted] satisfied by a current mechanical pass
handoff test [accepted] satisfied by a current mechanical pass
handoff lint [accepted] satisfied by a current mechanical pass
# … required=3 refused=0 handoff=accepted …
```

4. **Landing** is the ordinary Git workflow (here a fast-forward of `main`). Then the decision is set `applied --commit service@<landed>` and `verified --evidence gate:test`:

```text
decision proposal/decision/2026-11-22-report-status-in-app-txt [applied] Report status in app.txt
decision proposal/decision/2026-11-22-report-status-in-app-txt [verified] Report status in app.txt
```

What each step establishes, and what it does not:

| Step | Establishes | Does not establish |
|---|---|---|
| `gate lines` (author) | what the author's run recorded, against the author's work tree | that the definitions were the receiver's, or that a skipped gate is not needed |
| `handoff check` on the author's run | that the author's receipts are current mechanical passes under the policy's definitions | anything the author did not record; it runs nothing |
| `handoff check` on the receiver's run | that every required gate passed on these inputs, run by the receiver | that the change is right where no gate looks |
| `applied` | the named commit is in the history of a local clone's `origin/HEAD` (else `HEAD`) | that any gate ran, or ran on that commit |
| `verified` | one passing check was cited when it was written | every required gate, or a later re-check: the line stays after the gate goes stale |

Four claims are easy to blur. These are the commands that are evidence for each:

| Claim | Evidence today |
|---|---|
| The agent saw the instructions | `read:` lines and instruction digests in receipts show what was offered, not that it was read; no mechanical evidence |
| A gate ran on these inputs | a receipt (`gate verify` re-checks it), judged current by `gate status` or `handoff check` |
| The receiving boundary required a pass | `handoff check` against the policy revision, run by the receiver; wiring it into a pre-receive hook or a required status check is [#64](https://github.com/writfold-dev/writfold/issues/64) |
| A person reviewed a judgment gate | an attestation names who attested; it is a statement, never a pass, and `handoff check` refuses it |

No guard, hook or `verified` decision is proof that every required gate ran: only the receiver's `handoff check` on its own run says that, for the gates `handoff.toml` names.

## Answers that stop early: the work limit

`impact`, `uses` and `context` read at most `WRITFOLD_KB_WORK` edges (default 100,000). One that stops there says so in a note and reads `coverage=partial` (exit 2): the rows shown are right, and more exist. Raise the limit for one command when the whole answer is needed.

## Delivery drafts: `deliver check` and `deliver status`

A draft's checks are tied to its bytes. Editing `candidate.md` makes its receipts stale, and `deliver status` shows the draft as blocked until `deliver check` runs again. From v0.6.0-dev.1 a passed `claims.cited-fresh` check is also re-checked on every read: once a cited record or code span moves, the draft reads blocked until the evidence returns or the check runs again. More in [delivery-modes](delivery-modes.md#cited-evidence-that-moved).

## Lookups: `find --eval`

> Built in v0.6.0-dev.1.

The KB helps only when the first lookup hits. `writfold kb find --eval [FILE]` measures that: each line of `FILE` (default `.writfold/queries.jsonl`, a tracked file reviewed like any other text) is one phrase and the records it should find:

```text
{"query": "quay work", "expect": ["quay-worker"], "note": "part of a name"}
{"query": "failure modes", "expect": ["dossier:harbor-api"]}
```

`expect` holds one or more record IDs (or `doc:<path>`), any of which counts. Each query runs through the same code as `find` and is a `hit@1`, a `hit@5` (an expected record in the first five rows) or a `miss`, with the rank and the tier that found it; a miss names what ranked first instead. An `expect` ID that is not a record is flagged `!unknown-id` and counts as a miss. The trailer counts `queries`, `hit1`, `hit5`, `miss` and one `by-<tier>` count per tier, which is recall per tier. Exit 0 only when every query hits within five; otherwise 2. A missing or empty file is `answer=unknown reason=no-queries`, exit 2: an evaluation with no queries is not a pass. A line with an unknown key, an empty `expect` or that is not JSON is refused with its line number, exit 3. Nothing is written. Run it in CI to keep a team's known phrases finding their records; a phrase that misses belongs in the file, where it fails until a tier or an alias finds it.

**Real misses** (from v0.6.0-dev.63). `writfold kb propose alias TARGET --phrase P` ([feeding back](feeding-back.md#aliases-from-a-reported-miss-propose-alias)) shows, for every pair you report, the line to add here: `{"query":"P","expect":["TARGET"],"note":"real miss: caller identified target"}`. Adding it is your edit; nothing writes this file. A phrase whose alias you then accept hits by construction, so count such lines apart from wording the KB was never taught.

**By class** (built in v0.6.0-dev.11). A `note` that names a class before its first `:` (after an optional code such as `N01`: `"N01 naming gap: split brain is not the record's name"` is class `naming gap`) is counted per class, one note each, `class naming gap: hit@1 8/8, first five 8/8`, and in JSON as the trailer key `classes`. Notes without a `:` change nothing.

**The control set** (`fixtures/kb/find-control`, since v0.6.0-dev.11): 28 phrases and 12 records written for the semantic spike, apart from the `find` prototypes. It is the baseline later `find` changes state their delta against. On v0.6.0-dev.11: 14 hit@1 and 17 in the first five of 28. Lexical control 4/4 and 4/4, naming gap 8/8 and 8/8, meaning-only paraphrase 1/12 and 1/12, negation trap 1/2 and 2/2, overlap trap 0/2 and 2/2. With Porter stemming (later in v0.6.0-dev.11, [#21](https://github.com/writfold-dev/writfold/issues/21)): 13 hit@1 and 18 in the first five; meaning-only paraphrase 0/12 and 2/12, the other classes unchanged. The one hit@1 lost was a paraphrase that had matched by a shared word form; the research measured +11 hit@1 of 84 on its constructed set, which this set cannot repeat. The 84 constructed phrases of the [find research](../rfcs/2026-11-17-find-next.md) were not kept, so this set stands in for them.

**Measured** (15 November 2026, release binaries of v0.5.0-dev.9 and v0.6.0-dev.1, process start included, `--json`): on a scratch copy of the fixture KB a `find` took 9.6 to 10.9 ms with this release against 9.7 to 11.1 ms with v0.5.0-dev.9 (four phrases, 30 calls each); on a generated KB of 3,000 records (1,500 tickets and 1,500 assets with two aliases each; derived index 7.4 MB) 21.8 to 37.1 ms against 12.3 to 30.8 ms (five phrases, 20 calls each). The added cost is the name tiers' pass over every record's names. That 50 ms held only for records with almost no body.

**Measured again** (17 November 2026, fixed in v0.6.0-dev.4): on 3,000 generated tickets with a title and three sections of 20 to 55 words each, plus one asset (derived index 22.7 MB), release musl binary, process start included, `--json`, 30 sequential calls each, median / p95: exact ID (`SYN-1234`) 58.3 / 59.9 ms, a short phrase with 50 hits (`ledger flush`) 47.9 / 49.2 ms, a long free-text phrase that only `text-any` answers (`restore lost information after disaster`) 92.1 / 103.4 ms, a miss with suggestions (`zzqx unmatched phrase`) 72.5 / 73.6 ms. Before the fix (v0.6.0-dev.3 musl) the same calls took 135.1 / 145.2, 184.0 / 195.2, 263.2 / 269.9 and 172.2 / 178.9 ms: the `typo` tier ranked every body that shared a trigram with the query. Now `typo` compares IDs and titles only, the later tiers stop once 50 rows are shown, and options too far in length are never compared. So on this shape every `find` takes under 100 ms at the median and under 105 ms at p95; a glibc build of the same code took 40 to 60 ms. The generator and timing script of that round were not kept in the repository; `scripts/kb_timing.py` (below) replaces them.

**The speed check of a release** (from v0.6.0-dev.91.4, [#1373](https://github.com/writfold-dev/writfold/issues/1373)). `scripts/release timing COMMIT` runs `python3 scripts/kb_timing.py BINARY` on the release build, and `scripts/release publish` refuses a binary that fails it. What fails it is counted work: `scripts/kb_counts.py` runs each command of `scripts/kb_budget.json` under `strace` on the generated KB (3,000 seeded tickets of the shape above, a guard rule and one open run) and counts the programs the command started, which are Git processes, and the 4 KiB pages it read from its derived index, each after one call that is not counted. The counts do not move with the load of the host. A row past its budget fails and is named; so does a row that the budget does not name. The recorded budget is the measured processes, and the measured pages with 2% (at least 2 pages) above. A change that means to do more work records the new counts (`python3 scripts/kb_counts.py BINARY --write`) in a commit that says why. The host needs `strace` 5.3 or later; without it the check fails. The preflight refuses such a host before anything is built, and counts a release binary of the commit that is already there.

**The latency** (from v0.6.0-dev.32, [#222](https://github.com/writfold-dev/writfold/issues/222)) is measured in the same run and printed, and refuses nothing: the four `find --json` shapes above, 30 calls each after one warm-up, and `kb hook session-start` from inside the project's directory, warm (index current) and cold (index file deleted before each call). A median past its mark is named: `find` 150 ms for an exact ID, 120 ms for a short phrase, 150 ms for a long phrase, 180 ms for a miss; session start warm 150 ms. The quality gate runs `--self-test`, which checks on a stand-in and on planted traces that only a count can fail the command.

Measured on 28 November 2026 with the v0.6.0-dev.31 release binary (a 32-thread WSL2 workstation that was doing other work), median / p95 over 30 calls, on 3,000 tickets: exact ID 87.6 to 102.4 / 95.8 to 146.4 ms, short phrase 60.8 to 86.1 / 73.2 to 119.1 ms, long phrase 56.0 to 90.9 / 91.8 to 120.6 ms, miss 112.1 to 140.4 / 120.9 to 252.7 ms, on 1,800 tickets 82.1, 78.1, 85.8 and 89.3 ms; the v0.6.0-dev.26 binary on the same host and shape 84.5, 70.9, 78.5 and 109.1 ms, so dev.26 to dev.31 added no measurable cost to `find`. Session start with the project's brief: 31.7 / 41.4 ms warm, 571 ms cold. The v0.6.0-dev.32 release binary (with `find --context` and the packet in session start): `find` 86.8, 66.2, 89.3 and 72.0 ms, session start 32.3 / 43.4 ms warm and 576 ms cold, all within the budget. The generator's vocabulary is smaller than the dev.4 one, so more bodies share words; numbers from the two generators are not compared. The budgets leave about half again over these medians for a busy host.

## Runs: reconciling a count by ID

A count of runs from Writfold and a count from the tool it replaces can differ for reasons that have nothing to do with which runs exist. Compare IDs, at the same commit, never first pages. `docs/guide/recipes/reconcile-runs.py` does this at a KB root. It reads every page of `writfold kb runs --json` (following the cursor) and lists what Git holds at `--commit` (default `HEAD`). Given `--other FILE` (one `<id> <state>` per line from the other tool), it also prints the IDs only one side knows and the states that differ. It writes nothing and exits 1 when anything disagrees. `apps/writfold/tests/kb_run_reconcile.rs` runs it on a fixture with every cause below.

| Cause | How it shows up | Visible in `kb runs`? |
|---|---|---|
| More rows than one answer holds | `omitted=`, `cursor=` in the trailer; the recipe prints the pages it read | yes |
| Different commits or a dirty tree | `kb=<commit>[+dirty:N]` in the trailer; the recipe notes a mismatch with `--commit` | yes |
| A `runs/<id>/` directory without `manifest.json` | `no_manifest=N` and `coverage=partial` in the trailer of `kb runs` and `kb runs --idle`, with a note naming each directory; `kb index status` lists it as unreadable ("no manifest.json") | yes, since [#98](https://github.com/writfold-dev/writfold/issues/98) |
| A `manifest.json` outside `runs/<id>/` | a `kb runs` note ("only runs/<id>/manifest.json is a run"); a `not-a-run` row in `kb index status`. Coverage is unchanged: the file was read | named, since #98 |
| A manifest that does not parse | `unreadable=N`, `coverage=partial`; `kb index status` names it with the parse error | counted, not named |
| Two manifests with one `run_id` | the same; `kb index status` says `duplicate id`; the first path wins | counted, not named |
| A state other than `open` or `closed`, or a closure the other tool records elsewhere | shown as written (`[done]`) and flagged `vocab=unknown`, counted as `vocab_unknown=N`; `--open` leaves out only `closed`, and a note says so (#98). Writfold reads only the sidecar's `closed` and the manifest's `state` | flagged; `--open` keeps it |
| `--open`, `--project` | the command line | yes |

## Exit codes

| Code | Meaning |
|---|---|
| 0 | complete; for `gate status`, `gate lines` and `deliver status`, everything is satisfied, attested or waived (for `gate lines` with a plan, also a plan that reads `complete` or `complete-with-exceptions`; a skipped step's gates do not count); for `kb check`, every area is clean |
| 2 | partial, unknown or stale, a changed design or declared dispute, or something is still owed; for `kb repos`, a cited repository has no local clone. The answer is still usable: read the trailer |
| 3 | refused: an ambiguous target, a write conflict, no current run |
| 1 | an error, including a usage error |

## The files you wrote: `kb lint`

`kb lint [PATH…] [--repo DIR] [--deny-warnings] [--json]` reads every gate definition, guard rule, plan template and `required.toml` of the KB root and the repository in view, reports every fault of each file and the references between them, and exits 0 (no errors), 2 (an error, or a warning under `--deny-warnings`) or 1 (a usage or IO error). It reads files only, so it works before the first run and suits a pre-commit hook or CI. It also reads delivery modes, deny lists, the delivery guard, kind declarations and `.writfold/queries.jsonl`; `kb lint --records` reads the records instead. The output and the codes are on [errors](errors.md#kb-lint).

## All at once: `kb check`

`kb check [<project>|<path>]` runs `stale` (for the scope given, else the whole KB), `index check`, when a run is current `gate status` for it, and `lint`, and prints one row per area with that command's own trailer. An area that is not clean gets a `next:` line with the command that shows the detail:

```text
$ writfold kb check
check stale [attention] # coverage=complete records=28/28 shown=8 omitted=0 checked=9 stale=8 unverifiable=0 kb=d5db758bda80 index=rebuilt cursor=none q=4b50c68a7933 !attention
  next: writfold kb stale
check index [clean] # coverage=complete records=28/28 shown=14 omitted=0 kb=d5db758bda80 index=fresh cursor=none q=5c170da7a1f6
check trigram-index [skipped] its entries are compared, and substring probes run, by index verify only; last equal to a rebuild at kb=d5db758bda80, 0 files re-derived since
  next: writfold kb index verify
check gates [skipped] no current run
  next: writfold kb gate status
check definitions [clean] # coverage=complete files=0 clean=0 invalid=0 errors=0 warnings=0
# coverage=complete records=28/28 shown=5 omitted=0 checks=3 not_clean=1 kb=d5db758bda80 index=fresh cursor=none q=2523ace45f1f
```

A `check definitions` row (built in v0.6.0-dev.2) carries `kb lint`'s trailer, with `next: writfold kb lint` when it is not clean, and `check guards` counts the guard rule files that do not parse. It exits with the worst of the codes: 0 only when all are clean, then 2, then 3, then 1. It writes nothing but the scratch files of `index check`. Delivery drafts are not included; `deliver status` reports them.

When the current run holds a plan, a fourth row, `check plan`, carries `plan status`'s trailer: `attention` when a done step is `!stale`, an event is invalid, or a merge left the plan out of order. In the last case the row also carries the flag, `!out-of-order`, `!two-plans` or `!repeated`, and the trailer counts `disorder=` ([run graph](run-graph.md#two-sessions-and-two-clones)).

## Guard decisions: the conformance cases

> Built in v0.6.0-dev.1.

What a guard rule decides is also stated as data: `fixtures/guard-conformance/<suite>/cases/<case>/` holds the hook's input (`event.json`), the world it runs in (`world.json`: repositories, worktrees, the KB's rules, its run and its gates) and the decision expected (`expected.json`). `cargo test` builds each world in a temporary directory, sends the event through the real hook entry point with a fixed clock and compares, naming every case that differs; the unit gate runs it. The seed suite, `writfold`, states how a command is read, which repository a command is judged in, an empty set of owed gates, `repos` and `paths` exclusions, an unreadable KB, `ask`, and the Stop nudge's once-per-session and once-per-turn rules. A suite written elsewhere is accepted by converting it into this format, with its source revision and licence pinned and each difference from its own expectation recorded with the reason; the format and the rules of import are in the suite's [README](../../fixtures/guard-conformance/README.md).
