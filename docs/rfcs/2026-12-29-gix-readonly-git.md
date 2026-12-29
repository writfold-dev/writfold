---
rfc: "2026-12-29-gix-readonly-git"
title: "In-process read-only Git inspection via pure-Rust gix subcrates"
status: accepted
implementation: in-progress
authors: [Antigravity]
created: 2026-12-29
updated: 2026-12-29
issue: "https://github.com/writfold-dev/writfold/issues/1894"
milestone: "v0.6.0-dev.91.9"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: In-process read-only Git inspection via pure-Rust gix subcrates

## Decision log

- **2026-12-29 (accepted):** Owner green light on #1894 (27 December 2026) and
  accepted by default per `docs/rfcs/README.md`. Implementation starts in
  `crates/writfold-runtime` behind the existing Git read boundary.

## Summary

Even after `#1760` caches verified commit trees and index listings within one
command, `writfold-runtime` still spawns native `git` subprocesses for
read-only inspection (`ls-tree`, `ls-files`, `rev-parse`, `cat-file`,
`ls-files --debug`). Each subprocess pays fork/exec, environment scrub,
subreaper supervision, and text-output parsing overhead.

This RFC adopts the minimal pure-Rust **`gix-*` (gitoxide)** read-only
subcrates inside `crates/writfold-runtime` behind the existing Git read
boundary:

- `gix-odb` (`0.88.0`, pure-Rust loose + pack + alternates object store over `zlib-rs`)
- `gix-object` (`0.67.0`, commit / tree / blob decoding)
- `gix-index` (`0.59.0`, `.git/index` v2/v3/v4 + split-index + `ASSUME_VALID` / `SKIP_WORKTREE` + stat metadata)
- `gix-ref` (`0.70.0`, `HEAD` and ref resolution, loose + `packed-refs`, linked worktrees)
- `gix-hash` (`0.29.0`, `sha1` + `sha256` object IDs)

No network, transport, protocol, credential, signal-hook, async runtime, or C
toolchain crates are pulled in. Native `git` remains the executor for writes,
merges, worktree mutations, filtered work-tree `hash-object`, `status`, and
fallback cases (such as unsupported repository extensions or partial clones).

## Proof obligations and what stays tested

This change introduces **no new or changed decision logic** in `writfold-core`:
all gate, freshness, and index decisions remain proved in Lean over
`writfold-core` untouched. Git repository IO and object/index decoding stay
tested-only per `AGENTS.md`:

- **Differential parity tests** (`crates/writfold-runtime/tests/gix_parity.rs`):
  run both the in-process `gix` reader and native `git` against the same
  repositories and assert exact byte-for-byte / entry-for-entry equality across:
  - ordinary regular files, executable files (`0o100755`), symlinks (`0o120000`),
    nested directories, and gitlinks / submodules (`0o160000`),
  - packed objects (`git gc`) and loose objects,
  - linked worktrees (`git worktree add`, where `git_dir` has a `commondir`
    pointing to the shared `objects/` and `packed-refs`),
  - `.git/index` flags (`--assume-unchanged`, `--skip-worktree`, merge stages
    1–3, split-index),
  - `stale` index metadata (`ctime`, `mtime`, `ino`, `size` comparison on fresh
    and copied trees),
  - `rev-parse` commit verification and `cat-file` multi-blob reads.
- **Fail-closed fallback:** if `gix` encounters an unsupported repository
  feature (e.g. an unknown extension, promisor/partial clone, or SHA-256 index
  quirk), the boundary either returns the same typed `GitError` or falls back
  to the supervised native `git` reader without weakening any check.

## Scope of in-process reads (`crates/writfold-runtime/src/git/gix_read.rs`)

All functions sit strictly behind `crates/writfold-runtime/src/git/` with zero
public API breakage for `writfold-index` or `writfold-kb`:

1. **Recursive tree listing (`gate_ls_tree`, `store_ls_tree`, `pinned_tree_and_links`, `resolved_tree`):**
   - Resolves `commit` in `gix-odb` (handling linked worktrees via `commondir`
     resolution for `objects/`), verifies object kind is `Commit` (peeling
     check matching `rev-parse --verify <id>^{commit}`), walks the root tree
     recursively in strict Git binary path order, and yields `GateEntry`,
     `SizedEntry`, or `(Vec<TreeBlob>, Vec<String>)` (recording gitlink paths
     separately for `pinned_tree_and_links`).
   - Non-UTF-8 paths are refused identically (`GitError::Malformed` /
     `GitError::UnsupportedProfile`).
2. **Batch blob reads (`pinned_blobs`):**
   - Opens one `gix_odb::Handle` (with `commondir/objects` support), reads each
     requested `GitObjectId`, verifies object kind is `Blob` (returning
     `GitError::ObjectType` otherwise), and returns exact blob bytes in request
     order without spawning `cat-file --batch` subprocesses.
3. **Index reading (`gate_index` and `stale::kb_index_stale`):**
   - Reads `<git_dir>/index` directly via `gix_index::File::at` (supporting
     standard and split indexes).
   - Maps `Entry::flags` (`ASSUME_VALID` → `assumed`, `SKIP_WORKTREE` →
     `skipped`, `stage_raw()` → `stage`) and `Entry::mode` / `Entry::id` to
     exact `IndexEntry` parity with `git ls-files -s -v -z --full-name`.
   - Reads `Entry::stat` (`ctime.secs`, `mtime.secs`, `ino`, `size`) directly
     for `stale` comparison without spawning `git ls-files --debug -z`.
4. **Ref resolution (`rev-parse` helper):**
   - Resolves `HEAD` and full refs via `gix_ref::file::Store` where read-only
     commit resolution is requested.

## Dependency audit and static musl budget

- **Direct dependencies added to `writfold-runtime`:**
  `gix-odb`, `gix-object`, `gix-index`, `gix-ref`, `gix-hash` (all pure Rust,
  MIT OR Apache-2.0, pinned in workspace `Cargo.toml`).
- **Compression:** `gix-zlib` `0.4.1` uses pure-Rust `zlib-rs` (no `cc`, no
  system `libz`, static `x86_64-unknown-linux-musl` compatible).
- **Network / TLS:** zero (`gix-transport`, `gix-protocol`, `rustls`, `ureq`,
  `curl` are not in the dependency graph). `tauten.v2.toml` keeps
  `writfold_runtime` network-free (`effects = ["fs.read", "fs.write", "clock", "env", "process"]`).
- **Graph allowlist (`tools/writfold-xtask/src/graph.rs` & `writfold-dependencies.txt`):**
  - `gix-odb` / `gix-pack` use `parking_lot` (`lock_api`, `scopeguard`,
    `parking_lot_core`, `redox_syscall`, `windows-targets`, `windows_*`) for
    in-process pack-slot synchronization. `graph.rs` previously bucketed those
    under `terminal_closure` because `crossterm` was their only consumer.
  - This RFC introduces `gix_closure` in `graph.rs`, admitting those pure-Rust
    synchronization primitives for `writfold-runtime` and its downstream Core
    crates while keeping `crossterm`, `signal-hook*`, `mio`, and `unicode-width`
    strictly restricted to `writfold-agent`.
  - Every new transitive external crate is listed in
    `tools/writfold-xtask/src/writfold-dependencies.txt` and recorded in
    `THIRD-PARTY-NOTICES` via `scripts/third_party_notices.py`.
- **Binary size budget:** static musl `writfold` binary growth bounded to
  ≤ 3 MiB from the five pure-Rust `gix-*` subcrates (far below pulling full
  `gix` with transport/async/diff/encoding tables).

## Safety & failure modes

- **Cancellation:** long recursive tree walks and batch blob loops check the
  caller's `cancelled: &AtomicBool` periodically and return `GitError::Cancelled`
  (or `ProcessError::Cancelled`) promptly.
- **Linked worktrees:** `git_dir` for a linked worktree contains a `commondir`
  file; `gix_read` resolves `objects/` and `packed-refs` through `commondir`
  while reading `HEAD` and `index` from `git_dir`, matching Git's repository
  layout specification.
- **Untouched writes:** `kb_commit`, `kb_index_add`, `kb_ref_transaction`,
  `gate_worktree_add/remove`, `kb_sync_*`, and `gate_hash_paths` (which may
  run configured clean filters) remain on supervised native `git`.
