---
rfc: "2026-12-30-tokio-agent-shell"
title: "Tokio async I/O shell for writfold-agent"
status: accepted
implementation: complete
authors: [Antigravity]
created: 2026-12-30
updated: 2026-12-30
issue: "https://github.com/writfold-dev/writfold/issues/1895"
milestone: "v0.7.0-dev.9"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Tokio async I/O shell for `writfold-agent`

## Decision log

- **2026-12-30 (accepted):** Owner green light on #1895 (27 December 2026) and
  accepted by default per `docs/rfcs/README.md`. Implemented inside
  `apps/writfold-agent` with `crates/writfold-core`, `crates/writfold-harness`,
  `crates/writfold-harness-view`, `apps/writfold`, and `apps/writfold-crawl`
  kept strictly synchronous and `tokio`-free.

## Summary

`apps/writfold-agent` previously coordinated concurrent I/O through 37 ad-hoc
`std::thread::spawn` / `thread::Builder` / `writfold_runtime::threads::spawn*`
sites, custom polling loops (`50 ms` transport polls, `20 ms` inbox and signal
polls, `25 ms` task polls, `5 ms` clipboard polls), and blocking `ureq` HTTP
worker threads. As multi-agent parallel streaming (#1837, #1839), background
tasks (#989), external sitting inboxes (#1082), multiple providers, and
network policies converge in `v0.7.0`, ad-hoc OS thread plumbing creates
cancellation latency, detached threads waiting on blocked sockets, and
platform quirks (such as Linux `comm` thread-name inheritance in #1829).

This RFC introduces a structured, rustls-only **`tokio`** I/O shell isolated
strictly inside `apps/writfold-agent`:

- **`apps/writfold-agent/src/runtime.rs`** owns a lazily initialized
  multi-threaded `tokio::runtime::Runtime`, a `JoinSet`-backed supervisor,
  scoped lifetime handles (`Scope`) with cooperative `watch::Sender<bool>`
  cancellation, a pure-Rust `race` combinator (zero `tokio::select!`
  proc-macros, zero `unsafe`), and an oneshot-bridged `blocking` helper.
- **`apps/writfold-agent/src/provider/transport/{wire,body}.rs`** replaces
  blocking `ureq` worker threads with native async HTTP/1.1 + rustls SSE
  streaming over `tokio::net::TcpStream` + `tokio-rustls`, wired directly into
  `Cancels::notify` (`tokio::sync::Notify`) so `Esc`, stop, and deadlines close
  in-flight sockets immediately.
- **Background tasks, inbox watchers, signal handling, folder watches,
  clipboard I/O, DNS lookup, code colouring, and `@`-name matching** run as
  structured Tokio tasks, reducing production thread spawns in
  `apps/writfold-agent/src/` from **37 to 5** strictly justified OS-boundary
  threads.

## Proof obligations and what stays tested

This change introduces **no new or changed decision logic** in
`crates/writfold-core` or `proofs/`: retry admission (`native::retry::admit`),
inbox admission (`native::absent::takes`), cancellation, picture fault
mapping, and compaction thresholds remain proved in Lean untouched.

- **Pure engine & view invariant:** `crates/writfold-core`,
  `crates/writfold-harness`, and `crates/writfold-harness-view` stay 100% pure
  (`effects = []` in `tauten.v2.toml`), synchronous, and runtime-free.
- **Structured concurrency & MIR checks (`cargo-tauten check`):**
  - `TAU-A020` (`deny_join_handle_drop = true`): every spawned Tokio task is
    owned by a `JoinSet` (`Scope` or the process-wide supervisor); blocking
    work awaited from async code uses `runtime::blocking` (oneshot channel over
    `JoinSet::spawn_blocking_on`) so zero `JoinHandle` values are ever dropped
    across `.await` or detached.
  - `TAU-A008`: zero `std::sync::MutexGuard` or `#[tauten::non_suspendable]`
    values cross `.await` (`Scope::close_and_wait` and `Scope::take_tasks`
    move the `JoinSet` out of the mutex before awaiting).
  - `#![forbid(unsafe_code)]` and `TAU-E001`: `tokio::select!` (which expands
    internal `unsafe` blocks and fails `xtask`'s `opaque-macro` audit) is not
    used; `tokio`'s `macros` feature is disabled and replaced by `runtime::race`
    over `std::future::poll_fn`.
- **Bounded models preserved:** `queue.rs` (loom-checked) and `HarnessWake`
  ordering (`Post::send` writes item before `Bell::wake`) stay intact.
- **Tests:** all unit tests (`runtime::*`, `cancels::*`, `provider::*`,
  `folder_told::*`, `colours::*`, `clipboard::*`, `names::*`, `signals::*`,
  `wake::*`) and integration/PTY suites (`scripted`, `sitting_mail`, `stalled`,
  `hangup`, `cut`, `fleet_show`, `journal_contract`, `count`, `provider`,
  `sums`, `web`, `work`, `record`, `look_recipe`, `owner_conform`,
  `panic_restore`, `last_word`, `compose`, `wakes_pty.py`).

## Architecture

### Retained OS-boundary threads (5 total)

Five dedicated threads intentionally remain outside Tokio:

1. `live.rs` (`"session"`): owns `!Send` `CorePolicy` (SQLite `rusqlite` +
   `FileJournal`) and runs the synchronous `Driver` / `Engine` pump.
2. `edge.rs` (`"keys"`): blocks indefinitely on `/dev/tty` `crossterm` events
   and feeds the loom-verified bounded `Queue<Input>`.
3. `writer.rs` (`"writer"`): owns `Inline<Stdout>` and flushes the
   latest-frame slot without ever blocking the owner thread (`HarnessWake`).
4. `faults/hook.rs`: runs inside a panic hook where the async runtime cannot
   be assumed healthy.
5. `terminal.rs::give_back`: runs during forced signal exit right before
   `emulate_default_handler` / `process::exit`.

### Migrated I/O shell subsystems (32 spawns eliminated)

| Subsystem | Previous mechanism | Tokio shell replacement |
|---|---|---|
| `provider/transport` (`wire.rs`, `body.rs`) | `threads::spawn_named("transport")` + `ureq` + 50 ms poll + `thread::sleep` | Async HTTP/1.1 + `tokio-rustls` + `runtime::race` + `Cancels::notify` |
| `provider.rs` | `threads::spawn_named("provider")` | `runtime::spawn_blocking` (supervised `JoinSet`) |
| `inbox/{watch,sitting}.rs` | `thread::Builder("inbox-watch")` + `mpsc` + 20 ms `thread::sleep` | `runtime::Scope` + `tokio::time::interval` + `tokio::sync::mpsc` + `timeout` |
| `tools/tasks/manager.rs` | `thread::Builder("task-N")` + 2× `thread::spawn` + 25 ms `thread::sleep` | `runtime::Scope` + async supervise task + `Scope::spawn_blocking` pumps |
| `signals.rs` | `threads::spawn` + `Signals::forever()` + 20 ms `thread::sleep` | Synchronous `tokio::signal::unix::signal` registration + async watcher task |
| `colours.rs` | `thread::spawn` + `JoinGuard` + `std::sync::mpsc` | `runtime::Scope` + `tokio::sync::mpsc` + `runtime::blocking` |
| `folder_told.rs` | `thread::Builder("folder")` + caller-owned stop pipe | `Watcher` owning stop pipe + `runtime::Scope::spawn_blocking` |
| `live/reports/held.rs` | `thread::spawn` + `JoinGuard` + `std::sync::mpsc` | `runtime::Scope` + `tokio::sync::mpsc` + `folder_told::Watcher` |
| `live/tree.rs` | `threads::spawn_named("tree")` + `thread::spawn` stdout reader | `runtime::Scope` + `tokio::sync::mpsc` + `tokio::time::timeout` |
| `names.rs` | 2× `threads::spawn` + `std::sync::mpsc` | `runtime::Scope` + `tokio::sync::mpsc` + `tokio::time::timeout` |
| `clipboard.rs` | 2× `threads::spawn` + 5 ms `thread::sleep` | `tokio::process::Command` + async stdin/stderr + `tokio::time::timeout` |
| `tools/web/address.rs` | `threads::spawn` + `std::sync::mpsc` | `tokio::net::lookup_host` + `tokio::time::timeout` |
| `tools/web.rs` | `threads::spawn` + `std::sync::mpsc` + `recv_timeout` | `runtime::spawn_blocking` + `oneshot` + `runtime::race` |
| `recall/keep.rs` | `threads::spawn` + `std::sync::mpsc` | `runtime::spawn` + `tokio::sync::mpsc` + `runtime::blocking` |
| `tools/ignored.rs`, `tools/commit/git.rs` | 3× `thread::spawn` pipe pumps | `runtime::Scope::spawn_blocking` + `oneshot` + `Scope::join_all` |
| UI/background one-shots (`live/*`, `present/*`, `usage/codex`, `auth/cli`, `mcp`, `tools/run/*`, `edge/gone`) | 15× `threads::spawn` | `runtime::spawn_blocking` (supervised `JoinSet`) |

## Dependency audit and static musl size measurement

### Exact pins added to `apps/writfold-agent/Cargo.toml`

- `tokio = { version = "=1.55.1", default-features = false, features = ["rt-multi-thread", "sync", "time", "io-util", "net", "process", "signal"] }`
- `tokio-rustls = { version = "=0.26.6", default-features = false, features = ["ring", "tls12"] }`
- `rustls = { version = "=0.23.46", default-features = false, features = ["ring", "std", "tls12"] }` (already locked via `ureq`)
- `webpki-roots = "=1.0.11"` (already locked via `ureq`)

Transitive crates added to `Cargo.lock` on Linux `x86_64-unknown-linux-musl`:
only **4 crates** (`bytes 1.12.2`, `socket2 0.6.7`, `tokio 1.55.1`,
`tokio-rustls 0.26.6`, plus minor patch `mio 1.2.4 -> 1.2.6` and Windows-only
`windows-link 0.101.0`). Zero proc-macro crates (`tokio-macros` excluded),
zero OpenSSL, zero `native-tls`, zero new C build dependencies.

`cargo tree -p writfold -p writfold-crawl -p writfold-core -p writfold-harness -p writfold-harness-view`
confirms **zero** `tokio` or `tokio-rustls` dependencies outside
`writfold-agent`. `tools/writfold-xtask/src/writfold-dependencies.txt` is
unchanged, and `THIRD-PARTY-NOTICES` is updated via
`scripts/third_party_notices.py`.

### Measured static `x86_64-unknown-linux-musl` release binary sizes

Built offline inside pinned `writfold-tools@sha256:4a137ee5f2fcfbe9a76fdf50f7de3861129229118b834839a3b2cf24ceb102c4`
(`cargo build --workspace --release --target x86_64-unknown-linux-musl --locked --offline`):

| Binary | Before (`72a7a3e4b`) | After (#1895) | Delta | Notes |
|---|---:|---:|---:|---|
| `writfold` | 18,391,408 B (17.54 MiB) | 18,407,792 B (17.55 MiB) | +16,384 B (+0.09%) | `THIRD-PARTY-NOTICES` `include_str!` only; zero `tokio` code |
| `writfold-crawl` | 3,867,408 B (3.69 MiB) | 3,883,792 B (3.70 MiB) | +16,384 B (+0.42%) | `THIRD-PARTY-NOTICES` `include_str!` only; zero `tokio` code |
| `writfold-agent` | 34,117,520 B (32.54 MiB) | 34,629,776 B (33.03 MiB) | +512,256 B (+0.49 MiB, +1.50%) | Minimal `tokio` + `tokio-rustls` shell |
