---
rfc: "2026-12-02-brief-home-and-run-artifacts"
title: "A repository that is its own KB is home; stale judges run artifacts"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-02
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

## Decision log

- 2026-12-02: drafted and accepted under the standing acceptance (owner,
  21 November 2026); implemented on the branch for #328.
