---
rfc: "2026-12-30-why-path-line"
title: "kb why PATH:LINE: commit-seal provenance, rewritten history, and decision/gate join"
status: accepted
implementation: complete
authors:
  - tarek
created: 2026-12-30
updated: 2026-12-30
issue: https://github.com/writfold-dev/writfold/issues/1405
milestone: v0.7.0-dev.7
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: `kb why PATH:LINE`: commit-seal provenance, rewritten history, and decision/gate join

## Decision log

- 2026-12-30: Accepted under the owner's default-acceptance rule (21 November 2026, `AGENTS.md`). Implemented in `v0.7.0-dev.7` (`#1405`).

## Problem

Writfold can answer why a decision was taken (`writfold kb why <id|text>`) and whether a gate is met (`writfold kb gate status`), but it cannot answer why a specific line of code exists: which run, which session and call, which decisions, and which gate receipts produced `PATH:LINE`.

The building blocks already exist: the native harness tracks file reads/edits and shell-written files per call, seals local commits through its host `commit` tool (`#853`), and records runs, steps, decisions, and gate receipts in the Git-backed KB.

## Proof obligations

All decision logic for joining a line to a provenance hunk and classifying attribution status lives in pure, IO-free kernels in `crates/writfold-core/src/provenance.rs`, extracted via Charon/Aeneas and proved in Lean before wiring.

1. **Kernels (`crates/writfold-core/src/provenance.rs`):**
   - `hunk_covers(start: u32, end: u32, line: u32) -> bool`: whether a 1-based inclusive hunk range `[start, end]` covers `line`.
   - `attribution_status(commit_matches: bool, content_matches: bool, has_hop: bool, index_stale: bool) -> Attribution`: returns `Current`, `MovedByContent`, `MovedByHop`, `Unrecorded`, or `StaleIndex`.
   - `known_author(status: Attribution) -> bool`: whether an attribution status carries a witnessed provenance record (false for `Unrecorded` and `StaleIndex`).
2. **Theorems (`proofs/Calculus/Provenance.lean`, conformed in `proofs/Writfold/Conform/Provenance.lean`):**
   - `covers_within_bounds`: `hunkCovers start end line = true ↔ start ≥ 1 ∧ start ≤ line ∧ line ≤ end`.
   - `zero_line_never_covered`: `hunkCovers start end 0 = false`.
   - `empty_range_covers_nothing`: `end < start → hunkCovers start end line = false`.
   - `stale_index_wins`: `attributionStatus cm bm hh true = .staleIndex`.
   - `moved_names_hop_or_content`: `(attributionStatus cm bm hh stale = .movedByContent → bm = true) ∧ (attributionStatus cm bm hh stale = .movedByHop → hh = true)`.
   - `unrecorded_only_when_no_match`: `attributionStatus cm bm hh stale = .unrecorded ↔ stale = false ∧ cm = false ∧ bm = false ∧ hh = false`.
   - `unrecorded_never_claims_person`: `knownAuthor .unrecorded = false`.
   - `stale_never_claims_known`: `knownAuthor .staleIndex = false`.
   - Calibrated core mutants in `laws/core_mutants.py` breaking each theorem.
3. **Tested-only parts:**
   - Git blame (`git blame --porcelain -L LINE,LINE -- PATH`) and unified diff hunk parsing (`git diff-tree -p -U0`).
   - JSON encoding/decoding in `writfold-records` (`writfold-provenance/1`).
   - SQLite table storage and incremental refresh in `writfold-index` (`provenance_records`, `provenance_hunks`).
   - Rendering and citation formatting in `writfold-kb`.
4. **Sort and law registration:**
   - New sort `Calculus.Thing.provenance` in `proofs/Calculus/Entity.lean` (`role = .entity`, `keeping = .createNew`, `evidence = false`, `names = [run, subject]`, `rank = 1`, `life = .none`).
   - `[[sort]]` row in `laws/laws.toml` mapping `"writfold-provenance/1"` to `Calculus.Thing.provenance`.
   - `[[link]]` rows for `provenance.hunk_covers`, `provenance.attribution_status`, and `provenance.known_author`, plus verified wiring witnesses in `laws/wiring.toml`.

## Design

### 1. Record schema and storage location

- **Schema:** `"writfold-provenance/1"`.
- **Storage location:** Beside run records at `runs/<YYYY-MM>/<run>/provenance/<commit>.json` (or legacy `runs/<run>/provenance/<commit>.json`), create-only. Keeping provenance under the run directory preserves the Git-text-as-truth rule, keeps commit history untouched, allows multiple runs/clones to merge without conflict, and fits `writfold-records::layout::split_run_path`.
- **Fields:**
  ```json
  {
    "schema": "writfold-provenance/1",
    "commit": "<40-hex commit SHA>",
    "repo": "<repository name>",
    "run": "<run id>",
    "step": "<optional step id>",
    "session": "<optional session id>",
    "stands_for": "<optional earlier 40-hex commit SHA for rewritten history>",
    "truncated": false,
    "hunks": [
      {
        "path": "src/foo.rs",
        "start_line": 38,
        "end_line": 45,
        "digest": "sha256:<hex>",
        "attribution": "attributed",
        "calls": [
          { "session": "s-1", "call": 4, "agent": "main" }
        ],
        "note": null
      }
    ]
  }
  ```
- **Granularity:** Hunks at commit seal time, not per-character keystrokes. `kb why PATH:LINE` explicitly states that attribution is hunk-level at commit seal time.
- **Size cap and compaction:** A single commit seal caps recorded hunks at 512 hunks and 262,144 bytes serialized. If a large commit exceeds the cap, excess hunks are omitted and `"truncated": true` is recorded so `why` warns that the provenance record was truncated at the cap rather than claiming completeness.

### 2. Recording at commit seal (`apps/writfold-agent/src/tools/commit.rs`)

When the native harness seals a commit in a KB-backed session:
- Parse the commit's added/modified hunks (`git diff-tree -r --root -p -U0 --no-renames <commit>`), computing each hunk's `(path, start_line, end_line, sha256(normalized_hunk_bytes))` plus per-line digests/content.
- Match each path against the session's recorded file-write attributions (edits tracked by `(session, call_id, agent)` and `run` command inventory writes attributed to the shell command's `(session, call_id, agent)` when the inventory names the path).
- Any hunk whose path was not written by a tracked call of the session is recorded with `"attribution": "unattributed"`, `"calls": []`, and `"note": "person or unseen command"`.
- Write the create-only `runs/<YYYY-MM>/<run>/provenance/<commit>.json` file (governed KB write / create-only record).

### 3. Commits made outside the harness

A commit created outside the harness has no `writfold-provenance/1` record. `kb why PATH:LINE` NEVER claims a person wrote it; it emits the exact message:
`"no record: this does not show a person wrote it"`.

### 4. Rewritten history (amend, rebase, squash, cherry-pick)

When `kb why PATH:LINE` resolves the blamed commit `C` and original line `L`:
1. **Exact commit:** look up indexed provenance hunks for `(commit = C, path)` where `hunk_covers(start, end, L)`. If found (and index is fresh), status is `Current`.
2. **Content digest match:** if `C` has no direct record, compute the SHA-256 digest of the blamed hunk / line bytes and search indexed provenance hunks for a matching `digest` on `path` (or any path if renamed). This recovers provenance across amend, rebase, cherry-pick, and squash whenever the bytes are preserved; status is `MovedByContent`.
3. **Commit-stand-in hop:** if a `writfold-provenance/1` record for `C` carries `"stands_for": C0`, follow the hop chain (bounded against cycles) to `C0`'s provenance hunks; status is `MovedByHop`, and the answer explicitly names the hop (`C -> C0`).

### 5. `writfold kb why PATH:LINE` and stale index

- When the argument to `writfold kb why` matches `PATH:LINE` (where `LINE` is a positive integer after the final `:`, and `PATH` is not a KB record ID prefix like `proposal:` / `inv:` / `sig:` / `runbook:` / `dossier:` / `correction:` / `project:` / `ev:` / `rel:` / `doc:`), `why` routes to the line-provenance join.
- The join combines three cited sources:
  1. **Git blame:** commit SHA, original path/line, author/date/subject.
  2. **Provenance record (via `writfold-records` and `writfold-index`):** run, step, session, call number, agent, attribution status (`Current`, `MovedByContent`, `MovedByHop`, `Unrecorded`, `StaleIndex`), hunk range, and hop chain if moved.
  3. **KB decisions and gate receipts:** decisions citing or referencing `PATH` and gate receipts whose scope covers `PATH`, each cited with its KB record path.
- **Stale index:** if `session.index` is `IndexState::Behind`, `attribution_status` returns `StaleIndex` and the answer carries an explicit stale-index warning (`index is behind: provenance, decisions, and gate receipts may be incomplete`).
- **One-way boundary (`#1395`):** `writfold-records` owns the `writfold-provenance/1` decoder and `layout::Kind::Provenance`; `writfold-index` indexes provenance rows into versioned SQLite tables (`SCHEMA` bumped from `11` to `12`); `writfold-kb`'s `verbs` reads only through `writfold-records` and `writfold-index`, never reaching into `run` internals.
