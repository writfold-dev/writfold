---
rfc: "2026-12-02-brief-home-and-run-artifacts"
title: "A repository that is its own KB is home; stale judges run artifacts"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-03
issue: "https://github.com/writfold-dev/writfold/issues/328"
milestone: "v0.6.0-dev.53"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A repository that is its own KB is home; stale judges run artifacts

Two defects found with v0.6.0-dev.52 on the How it works demo, a code
repository (`harbor`) that is its own knowledge base:

1. `writfold kb brief` at the repository's root answered `reason=no-home`,
   exit 2. Its home rule had two sources, the project directory the
   working directory is in and the one project of the assets whose locator
   is the enclosing repository, and at the root of a KB neither names
   anything. That is law R's question: which project "home" refers to.
2. `writfold kb stale` reported `checked=0` while a checkpoint's
   `--artifact scratch@COMMIT:PATH` sat in the run. The token is an
   ordinary code citation, but it lives in `runs/<run>/artifacts/*.json`,
   and the index took citations only from Markdown. The tour promises
   "attached stores judged at their pin, and run artifacts in them" beside
   `kb stale`; law U rules out the silence.

## Proof obligations (calculus first)

Only part 1 changes a decision. Part 2 changes what the index reads, not
how a citation is judged: the artifact tokens go through the store
citation rule `stale` already applies (`referent::settle`, the pinned
store kernels), unchanged.

1. **Kernel.** `writfold_core::home::home(directory: bool, assets: usize,
   inside: bool) -> Home`, `Home` one of `Directory`, `Asset`, `Kb`,
   `Ambiguous`, `Nothing`. A project directory decides; else exactly one
   asset project; two or more are ambiguous; else the KB when the working
   directory is inside it; else nothing.
2. **Theorems** (`proofs/Writfold/Home.lean`): `home_spec` (the table),
   `directory_wins`, `kb_only_without_candidates` (the KB stands in only
   inside it and with no other candidate), `ambiguous_never_kb`,
   `outside_unchanged` (outside the KB the rule is the earlier one).
   Mutants: `home-ambiguous-falls-to-kb`, `home-kb-anywhere`,
   `home-directory-ignored`, each breaking `home_spec` (the last also
   `directory_wins`).
3. **Tested, not proved.** Finding the candidates (the index's project
   records and assets, the clone's declared or first remote URL), the notes
   (`tests/brief_home.rs`); reading an artifacts file's `tokens` into the
   index, and their line numbers (`tests/stores.rs`,
   `stale_judges_a_run_artifact_in_its_store`).
4. **Law.** `home::home` implements `Calculus.resolve` (law R):
   `home_implements` in `proofs/Writfold/Conform/Referents.lean`, over the
   candidates directory (level 2), each asset project (level 1), the KB
   (level 0). The stronger level decides alone (`resolve_above`), so the KB
   is never a fall-back from an ambiguous level.
5. **Referent.** The word is the home project of `brief` and session
   start; chosen by `home::home`; the universe is the KB's project records
   and assets and the enclosing repository's remotes; no home is printed as
   `answer=unknown reason=no-home` with a note naming what would give one.

## Behaviour

- At the root of a repository that is its own KB, or anywhere inside a KB
  outside a project directory, `brief` with no project is a KB-wide brief,
  answered (exit 0), with a note saying so. A project directory, or an
  asset of this repository with one project, still wins.
- No home outside the KB: the note names the repository's URL and the
  declaration that gives it a home (`record asset … --locator URL
  --projects P`); two asset projects are named.
- `stale` counts and judges the `tokens` of `runs/<run>/artifacts/*.json`
  (schema `writfold-artifacts/1`). The extractor version is
  `writfold-kb-extract/4`, so every index is rebuilt once.
- `docs/` in a repository that is its own KB stays `project:docs`: the
  layout's rule (every other top-level directory is a project) is
  unchanged and is now written down.

## Amendment (#339): the KB-wide brief's header and open runs; what `stale` found fresh

Found with v0.6.0-dev.53 on the same demo, after the home above
([#339](https://github.com/writfold-dev/writfold/issues/339)): at the root
of `harbor` the KB-wide brief was headed `project project:docs`, its first
row, because the header of a KB-wide brief was the list of every project
record and `docs/` is a project by the layout's rule; it listed only the
newest run, so the second open run was left out without being counted;
and `kb stale` with nothing stale printed only its trailer.

### Proof obligations (calculus first)

1. **Kernel.** `writfold_core::brief::listed(open, limit) -> usize` and
   `left(open, limit) -> usize`: besides the newest run, whose last
   checkpoint the brief shows as before, it lists `listed` of the `open`
   open runs in scope, at most `limit`, and counts `left` in a note.
2. **Theorems** (`proofs/Writfold/Brief.lean`): `listed_spec` (`min open
   limit`), `left_spec`, `listed_bounded`, `accounted` (listed and left
   out add up to every open run: none is dropped uncounted),
   `left_zero_iff` (nothing is left out exactly when every open run fits),
   `listed_newest` (over the caller's newest-first list the listed are its
   first ones and the left out are exactly the rest). Mutants:
   `brief-listed-past-limit` (breaks `listed_spec`), `brief-left-uncounted`
   (breaks `left_spec`).
3. **Law.** `brief.left` implements `Calculus.remainder` (law U):
   `brief_left_implements`, `brief_left_counted` in
   `proofs/Writfold/Conform/Universal.lean`. `brief.listed` is declared
   out: min arithmetic, with the remainder linked.
4. **Tested, not proved.** Which runs are open (`runs::state`, as `runs
   --open` reads it) and their order (newest activity first, the order of
   `runs --open`); the header row; the rows and the notes; the fresh note
   of `stale` (display over verdicts already decided by
   `referent::settle`). `crates/writfold/tests/kb_brief_self.rs` runs all
   three through the binary.

### Behaviour

- **Header.** A KB-wide brief (`--all`, a KB home, no home, an unknown
  project) is headed by one row `kb . KB-wide brief: N project(s)`: kind
  `kb`, ID `.` (the KB's root, which every row's path is relative to), in
  the `header` section. Each project record's row follows it, as before,
  so the brief is never headed by a project and a reader still sees what
  to narrow it to; JSON readers that take the project rows of `brief
  --all` (`writfold watch`) read them unchanged. A brief for a project is
  headed by that project's row, as before. Dropping the project rows was
  considered and rejected: it would break those readers and leave no list
  of what a project argument may be.
- **Open runs.** After the newest run and its last checkpoint entry, the
  `checkpoint` section lists the other open runs in scope (a project's,
  for a project brief), newest activity first, one row each
  (`run ID [open] TASK (checkpoint WHEN) @runs/ID/checkpoint.md:N`, no
  entry lines: `resume ID` has them), at most 5. Past that a note says
  ``N more open run(s) left out of the brief (it lists 5, newest first);
  `writfold kb runs --open` lists them all`` (`--project P` for a project
  brief), as `resume --packet` notes the rows it left out. Rows the budget
  cannot hold still move after every section and are counted in
  `omitted=`, as before.
- **Fresh citations.** `stale` adds one note when any citation it checked
  is fresh: `F of N checked citation(s) found fresh: TARGET @PATH:LINE, …`,
  naming the first three and `(+K more)`. Rows, counts and the trailer are
  unchanged, so JSON gains only the note. `--offline`, which checks few
  kinds, adds no such note.

### As built (v0.6.0-dev.59)

As above. On `harbor` (second clone, two open runs), `writfold kb brief`
was:

```
project project:docs project:docs @docs/research/batch-writes.md:1
run run-…-d742f7 [open] Rotate the signing key (checkpoint …) @runs/run-…-d742f7/checkpoint.md:2
  note: start @runs/run-…-d742f7/checkpoint.md:4
```

and is:

```
kb . KB-wide brief: 1 project(s)
project project:docs project:docs @docs/research/batch-writes.md:1
run run-…-d742f7 [open] Rotate the signing key (checkpoint …) @runs/run-…-d742f7/checkpoint.md:2
  note: start @runs/run-…-d742f7/checkpoint.md:4
run run-…-b4b0be [open] Batch ledger writes (checkpoint …) @runs/run-…-b4b0be/checkpoint.md:10
```

On the first clone, with the store mapped, `writfold kb stale` printed only
its trailer and now prints first
`# note: 1 of 1 checked citation(s) found fresh: code:scratch:replay/timing.txt:1-3 @runs/run-…/artifacts/….json:6`.

## Decision log

- 2026-12-02: drafted and accepted under the standing acceptance (owner,
  21 November 2026); implemented on the branch for #328.
- 2026-12-03: amended for #339 (the KB-wide brief's `kb` header row, its
  open runs counted through the proved `brief::listed`/`brief::left`, and
  `stale`'s fresh note); accepted under the standing acceptance and
  implemented on the branch for #339.
