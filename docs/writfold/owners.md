# Concept owners

> Generated from [`owners.toml`](../../owners.toml) by `cargo run -q -p writfold-xtask -- owners --page`. Do not edit by hand.

| Concept | Owner | Seconds | Against |
|---|---|---:|---:|
| `read-a-file` | `crates/writfold-index/src/files.rs` | 0 | 0 |
| `url-origin` | `crates/writfold-sources/src/url.rs` | 1 | 0 |
| `toml-subset` | `crates/writfold-sources/src/defs` | 1 | 0 |
| `gate-receipt` | `crates/writfold-kb/src/gate/receipt.rs` | 1 | 0 |
| `child-process` | `crates/writfold-runtime/src/process` | 0 | 0 |
| `words-that-act` | `crates/writfold-harness-view/src/words` | 0 | 0 |
| `screen-owner` | `crates/writfold-harness-view/src/owner` | 2 | 0 |

## `read-a-file`

- **What:** read a KB or index file without blocking on a pipe or special file
- **Owner:** `crates/writfold-index/src/files.rs`
- **Scope:** `crates/writfold-kb`, `crates/writfold-index`
- **Evidence:** `crates/writfold-index/src/files.rs`
- **Marks:** path `fs::read`, path `fs::read_to_string`, path `fs::File::open`, path `File::open`

## `url-origin`

- **What:** derive the normalized origin of a web URL for allowlists and network boundaries
- **Owner:** `crates/writfold-sources/src/url.rs`
- **Evidence:** `apps/writfold-agent/src/tools/web/tests.rs`
- **Second implementations:**
  - `crates/writfold-harness/src/web.rs` — held by `apps/writfold-agent/src/tools/web/tests.rs` (writfold-harness may not depend on writfold-fetch; both are held equal on a URL corpus)

## `toml-subset`

- **What:** read Writfold's TOML definition subset with exact spans and diagnostics
- **Owner:** `crates/writfold-sources/src/defs`
- **Evidence:** `scripts/toml_subset.py`
- **Second implementations:**
  - `scripts/toml_subset.py` — held by `crates/writfold-kb/tests/toml_subset.rs` (differential harness comparing the Rust subset reader against Python tomllib)

## `gate-receipt`

- **What:** the record that a gate ran on these bytes, which a decision reads
- **Owner:** `crates/writfold-kb/src/gate/receipt.rs`
- **Evidence:** `crates/writfold-kb/src/gate/receipt.rs`
- **Marks:** literal `"gate_definition_digest"`
- **Second implementations:**
  - `scripts/writfold_gate.py` — apart (the runner's own record of one run; nothing reads it to decide)

## `child-process`

- **What:** supervise a child process group, watch it, and end it with TERM before KILL
- **Owner:** `crates/writfold-runtime/src/process`
- **Evidence:** `crates/writfold-runtime/tests/tailed_killed.rs`
- **Marks:** path `kill_process_group`, path `kill_process`

## `words-that-act`

- **What:** tokenize, rank, focus, and decide acting words (`/` skills and `@` files) under the prompt
- **Owner:** `crates/writfold-harness-view/src/words`
- **Evidence:** `apps/writfold-agent/src/edge/words/tests.rs`

## `screen-owner`

- **What:** decide who gets a key, when a box holds the keyboard, and when the next screen deadline is due
- **Owner:** `crates/writfold-harness-view/src/owner`
- **Evidence:** `crates/writfold-harness-view/src/owner/laws_tests.rs`
- **Second implementations:**
  - `crates/writfold-harness-view/src/keyboard.rs` — held by `crates/writfold-harness-view/src/owner/wiring_tests.rs` (step-0 prompt/box state kept intact beside the pure step until #1796 wires the one-owner loop)
  - `proofs/owner/Owner.lean` — held by `crates/writfold-harness-view/src/owner/laws_tests.rs` (standalone Lean 4 formalization of Calculus.Screen (59 theorems, 34 mutants) mirrored by the Rust step)
- **Callers:**
  - `reader` — own: none (reads and stamps terminal events only; owns no screen state)
  - `loop` — own: none (drives the queue and hands frames to the writer; owns no key-routing state)
