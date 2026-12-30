---
rfc: "2026-12-30-withhold-refused-text"
title: "Withholding refused text so a session goes on"
status: accepted
implementation: complete
authors:
  - antigravity
created: 2026-12-30
updated: 2026-12-30
issue: "https://github.com/writfold-dev/writfold/issues/1598"
milestone: "v0.7.0-dev.8"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Withholding refused text so a session goes on

A request that the provider refuses for what it holds (HTTP 400, 413, or 422)
stays refused on every later turn while the conversation keeps the offending
text. This RFC defines the pure decision kernel, Lean laws, durable journal
line, operator transcript row, and `saw:` / edit-view revocation for
automatically withholding unaccepted text items and retrying the request once.

## Summary

Following the shape of the [pictures RFC](2026-12-26-pictures-as-content.md)
with a narrower trigger and a text-preserving unit:

1. **Trigger:** only an HTTP status that refuses the request itself — **400,
   413, or 422**. Never 415, never 401/403/429 (key/quota/rate limit), never
   5xx, never a cut stream, connection failure, or operator stop.
2. **Unit:** never drop the conversation item itself (which would part a
   function call from its output). Instead, replace the wire text of every
   unaccepted **result**, **attachment** (`@` file), or **note** (steering,
   mail, harness note) with one line stating that it was withheld, why, and how
   many characters: `[withheld: <reason>; <N> chars]`. **Calls** and operator
   **prompts** are never withheld, and anything already accepted by a completed
   provider response is never withheld.
3. **Durability and single retry:** append and **fsync** a `text_withheld`
   journal line for every withheld item before sending the retry, so that a
   resume reconstructs and sends the exact same withheld bytes. Send the
   request once more, **one time only**. If that retry is also refused, end the
   turn without retrying again.
4. **Operator visibility:** emit one `◆` harness transcript row naming each
   withheld item with its character count and the provider's reason. The action
   is automatic so unattended sessions go on without blocking. Originals remain
   untouched in the journal and retained results.
5. **Settled open question — `saw:` and edit licence:** a `read` (or `@`
   attachment) whose text is withheld was never seen by the model. It **must
   not** count for `saw:file.read:` or `saw:file.read.whole:`, and **must not**
   license an `edit` (including whole-file `write`). Withholding revokes the
   session ledger witness via a `withheld` ledger line checked against the
   proved `native::withhold::read_witness_valid` kernel, and marks the agent's
   edit view of that file as `View::Lost` (`LostWhy::Withheld`) until re-read.

## Stated limit

A provider refusal that the new text did not cause — for example, an invalid
model name or an unsupported effort word answered with HTTP 400 — will still
withhold unaccepted text for nothing before the retry fails with the same
status. Provider error bodies do not reliably distinguish payload-content
refusals from parameter refusals across providers and models, so the harness
does not guess by prose matching; the one-retry bound and preserved originals
in the journal cap the cost.

## Proof obligations

All decision logic lives in `crates/writfold-core/src/native/withhold.rs` (pure,
zero effects), extracted with Charon/Aeneas, with laws in
`proofs/Calculus/Withhold.lean` and conformance proofs in
`proofs/Writfold/Conform/Withhold.lean`:

- `classify_status(code: u16) -> HttpStatus`:
  - `classifyStatus_refused_iff`: `Refused` if and only if `code ∈ {400, 413, 422}`.
- `take(unit: Unit, accepted: bool, status_code: u16) -> bool`:
  - `take_iff`: `true` if and only if `unit ∈ {Result, Attachment, Note}`,
    `!accepted`, and `classify_status(status_code) == Refused`.
  - `accepted_never_taken`: accepted items are never withheld.
  - `call_never_taken`, `prompt_never_taken`: calls and operator prompts are
    never withheld.
  - `non_refusal_never_takes`: non-refusal statuses never withhold.
- `retry(status_code: u16, withheld_count: usize, already_retried: bool) -> bool`:
  - `retry_iff`: `true` if and only if `classify_status(status_code) == Refused`,
    `withheld_count > 0`, and `!already_retried`.
  - `retry_at_most_once`: `already_retried == true` always returns `false`.
  - `retry_needs_withheld`: zero withheld items never retries.
  - `retry_needs_refusal`: non-refusal status never retries.
- `read_witness_valid(withheld: bool) -> bool`:
  - `withheld_read_never_witnesses`: `read_witness_valid(true) == false`.
  - `read_witness_valid_iff`: `true` if and only if `!withheld`.

What stays tested-only: HTTP status extraction, JSON payload formatting,
journal fsync IO, session ledger line encoding/parsing, and `Seen` map updates.

## Decision log

- **2026-12-30 (accepted, default acceptance per AGENTS.md):** Accepted and
  implemented for #1598. Settled the open question by revoking both `saw:`
  credit (via a ledger `withheld` line gated by `read_witness_valid`) and edit
  views (`View::Lost` via `LostWhy::Withheld`) whenever a `read` or `@`
  attachment is withheld.
