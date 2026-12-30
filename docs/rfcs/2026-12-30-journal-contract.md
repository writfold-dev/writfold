---
rfc: "2026-12-30-journal-contract"
title: "The journal as a contract: versioned lines, wall-clock times, single-stored output, result classes, and one streaming reader"
status: accepted
implementation: complete
authors:
  - writfold
created: 2026-12-30
updated: 2026-12-30
issue: https://github.com/writfold-dev/writfold/issues/1406
milestone: "v0.7.0-dev.7"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The journal as a contract

## Problem

Programs outside the harness engine already read the session journal (`sessions count`, `show`, `wait`, `agents`, and upcoming `approvals` and `kb why PATH:LINE`), and calling programs append to a driven sitting through its inbox. Until now, the journal had no stated contract version apart from the binary version, no line sequence numbers to distinguish a gap from a quiet session, no rule for unknown or must-understand lines, no UTC wall-clock timestamps, duplicated command output in `output` chunks and `returned`, no closed result failure class or question right on the lines themselves, and no single streaming reader giving the past and then live appends.

This RFC specifies the journal contract for `#1406`, `#920`, and `#1514`.

## Proof obligations

This RFC changes no proved decision logic in `crates/writfold-core` and adds no new Lean kernel (`#1514` explicitly states it changes no proved code; `#920` and `#1406` govern the wire/IO journal format, encoding/decoding, streaming reader, and read-only inspection surfaces).

What stays tested (unproved):
- Journal envelope encoding and decoding (`seq`, `at`, `contract`, `must_understand`, `chunks_digest`, `class`, `asked`, `external`).
- Single-storage deduplication of command output chunks and `returned` reconstruction with SHA-256 digest verification.
- Engine replay invariance with respect to wall-clock `at` timestamps (verified by replaying the same journal with rewritten `at` timestamps and asserting identical `Engine` state and `View`s).
- Streaming reader (`StreamReader`: past lines -> `StreamItem::Live` -> live appended lines, gap detection, skipped-unknown counting, `must_understand` refusal).
- Idempotent external appends (both `journal::external::append_idempotent` and `send --id` answering `"already recorded"` without appending duplicates).
- Result failure `class` propagation from tools into `returned`/`given` lines, `asked` lines carrying question `right`, and coverage of every released call's text or digest across all tools and outcomes.
- Read-only `show SESSION [--calls]` transcript rendering and compatibility with all `old_journals` fixtures.

## Design

### 1. Contract version apart from binary version (`#1406`)

- The journal format carries an integer contract number independent of `CARGO_PKG_VERSION`.
- This build writes contract `1` (`WRITE_CONTRACT = 1`) and reads contracts `0..=1` (`MIN_READ_CONTRACT = 0`, `MAX_READ_CONTRACT = 1`), where `0` denotes pre-contract journals that lack `contract` and `seq`.
- `session_start` and `resumed` lines carry `"contract": 1` on their outer JSON envelope alongside their existing `version` (and optional `commit`) build stamp.
- `writfold agent journal --contract` (and `--json`) prints what contract version this build writes and which range it reads.

### 2. Consecutive sequence numbers (`seq`) and UTC wall-clock times (`at`) (`#1406`, `#920`)

- Every line appended by contract `1` carries `"seq": N` on its outer JSON object, starting at `1` and incrementing by `1` per line across resumes and out-of-band host appends (`reconciled`, `abandoned`, `cleared`, `external`).
- A reader checks consecutive `seq` values when present; a jump (`got != expected`) is recorded as a gap (`StreamItem::Gap { expected, got }` / `Read::seq_gaps`) so readers can tell a lost line from a quiet session. Pre-contract lines without `seq` decode without reporting gaps.
- `prompt`, `calls` (and `call`), `returned`, `usage`, and `done` lines carry `"at": "YYYY-MM-DDTHH:MM:SSZ"` (UTC RFC-3339 to the second) on the outer JSON object.
- The engine never reads `at`: `Event` carries no wall-clock field, so replaying the same journal with any `at` values yields the exact same `Engine` state and `View`s.
- `show` and `--prompt /usage` read session and request wall-clock durations from `at` timestamps when present.

### 3. Skipping unknown lines and stopping on `must_understand` (`#1406`)

- A reader skips any valid JSON object whose line kind (top-level key or `applied` event key) it does not know, incrementing `skipped_unknown` and emitting `StreamItem::Skipped`.
- If an unknown line carries `"must_understand": true`, the reader stops immediately with `Refused::RequiresContract { line, required, kind }`, naming `requires_contract` (or `contract`) so the operator knows which contract version is needed.
- Malformed JSON or a known line kind with an invalid payload remains `Refused::Damaged(line, why)`.

### 4. Idempotent external appends (`#1406`)

- Any append from outside the engine (calling-program mail via `send --id`, or external answers/notes via `journal::external::append_idempotent` / `Log::append_external`) carries a sender-chosen `id`.
- If that `id` is already recorded in the target stream (inbox or journal), nothing is appended and the caller is answered `"already recorded"` (exit `0`).

### 5. One streaming reader (`#1406`)

- `journal::stream::StreamReader` is the single read-only reader for external tools (`wait`, `show`, `agents`).
- Reading opens the file without taking a lock, yields all complete lines currently on disk as `StreamItem::Line` / `StreamItem::Skipped` / `StreamItem::Gap`, then emits `StreamItem::Live`, and when following yields each newly appended complete line as it arrives without re-reading earlier bytes.

### 6. Single-stored command output (`#920`)

- Decision: **keep the `output` chunk lines** (so live streaming, mid-command crash recovery, and replay into `Scene` show the exact rows as they came) and **deduplicate `returned`**.
- When `Event::ToolReturned` is journaled and the concatenated `output` chunks for that call appear verbatim inside `outcome.text`, the `returned` line omits `"text"` and writes:
  - `"chunks_digest": "sha256:<hex>"` (SHA-256 of the concatenated `output` chunks),
  - `"head"` (when non-empty, e.g. `"stderr:\n"`),
  - `"tail"` (when non-empty, e.g. `"\nexit 0\nchanged nothing on disk\n"`),
  - `"text_digest": "sha256:<hex>"` (SHA-256 of the full `outcome.text`).
- Tools without `output` chunks (such as `read`, `search`, `kb`) keep `"text"` on `returned` alongside `"text_digest"`.
- Both `judged` and `StreamReader` accumulate `output` chunks per call, verify `chunks_digest` (and `text_digest` when present), and reconstruct the full `Outcome::text` transparently. Old journals with `"text"` on `returned` decode identically.

### 7. `show SESSION [--calls]` transcript mode (`#920`)

- `writfold agent show` retains `#1843`'s fleet counters (`show <file> --json`, `show --session ID --kb DIR`, bare `show`).
- `writfold agent show SESSION [--calls] [--transcript] [--kb DIR]` prints the session transcript read-only directly from `StreamReader` (starting no `Engine` and calling no `Model`), rendering prompts, model text, tool calls, output, refusals, and status as `--prompt` would have printed them. With `--calls`, each call also prints its arguments and receipt (`# coverage=... source=... record=...`, and `class=` when recorded).

### 8. Closed result `class`, question `right`, and model text on every released call (`#1514`)

- Every `returned` line and refusal/result `given` line carries `"class"` from the closed 12-value list, set where the result is produced:
  `ok`, `edit_no_match`, `edit_ambiguous`, `edit_unread`, `edit_stale`, `not_found`, `timeout`, `nonzero_exit`, `sandbox_denied`, `refused_rule`, `refused_operator`, `other_error`.
- `sessions count` reads `"class"` directly (including counting `sandbox_denied` for `sandbox_refusals`) and falls back to text heuristics only for older journals without `"class"`.
- Every question box raised to the operator (`View::Asked`) writes an `asked` line `{"asked":{"request":R,"agent":A,"call":C,"right":"..."}}` carrying the closed right/rung name (`ask`, `change`, `network`, `commit`, `folders`, `outside`, `web`, `publish`, `deliver`, `other`). `sessions count` reads `asked` lines directly without replaying the engine, falling back to replay only for older journals.
- Every released call (`released` line) has either a `returned` line (holding `text` or `chunks_digest` + `text_digest`) or a `given` line carrying `call`, the words the model received (`text` or `refused`), and `text_digest` — covering normal results, rule refusals, operator refusals, harness refusals, `ask`, `spawn` (including child reports), `mail`, refused `edit`, refused `worktree`, interrupted calls, and failed attachments (`NotAttached`).

### 9. The four places where session activity is recorded (`#1406`)

The clean-slate RFC noted four places that record what happened in a session:

| Place | Disposition | Reason |
|---|---|---|
| **Session journal** (`<git-dir>/writfold/journal/session-<id>.jsonl`) | **Stays — primary private contract** | Single append-only event stream for the native harness, its crash-safe intent/recovery protocol, and all external readers (`show`, `wait`, `count`, `agents`, future `approvals` and `kb why`). |
| **Session ledger** (`<git-dir>/writfold/sessions/<session>.jsonl`) | **Stays (host-neutral boundary); native rows are a projection** | Core's guard engine (`writfold-kb`) reads the ledger from both the native harness and external hosts (such as Claude Code hooks) that have no Writfold journal. For the native harness, ledger rows mirror released calls; the ledger stays so Core stays independent of any single harness. |
| **Guard log / census marks** (recorded inside the session ledger / `kb guard` site records) | **Becomes a view for native sessions; stays in the ledger for external hosts** | Native harness verdicts (`verdict` lines) and site census marks already live in the journal; external hosts without a journal still write guard/census lines to the session ledger. |
| **Run records** (`<kb>/runs/<run>/...`: plans, checkpoints, gate receipts, delivery records) | **Stays — tracked Git authority** | Run records are shared, tracked Git text in the KB that survive machine changes and are cited across sessions. The journal is private, untracked, and machine-local; run records must stay tracked in Git. |

## Decision log

- **2026-12-30**: Accepted by default per `AGENTS.md` (owner policy since 21 November 2026); implemented for `v0.7.0-dev.7` (`#1406`, `#920`, `#1514`).
