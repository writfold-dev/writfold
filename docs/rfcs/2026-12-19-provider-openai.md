---
rfc: "2026-12-19-provider-openai"
title: "The model provider: OpenAI's Responses API, its dialect, bounds and data policy"
status: accepted
implementation: in-progress
authors: [Fable]
created: 2026-12-19
updated: 2026-12-22
issue: https://github.com/writfold-dev/writfold/issues/454
milestone: "Harness: backlog"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The model provider: OpenAI's Responses API, its dialect, bounds and data policy

## Summary

The harness has one model provider: OpenAI, through its Responses API, with
an API key from the environment (owner, 18 December 2026; #454). The adapter
is `apps/writfold-agent/src/provider*`, one implementation of the harness's
`Model` port. This RFC states what the code enforces today, so that a second
provider (Kimi, GLM) is another adapter of the same port and a change to any
of these rules is a visible change to this page. It is written from the code;
where something is not yet built it says so.

## Proof obligations before implementation

This RFC adds no decision logic. The two decisions the adapter relies on are
already proved kernels in `crates/writfold-core/src/native`:

1. `retry::admit` (law `retry_only_before_the_response`, `Calculus.Retry`):
   a request is sent again only before any byte of a response body, at most
   `ATTEMPTS` (3) times, and only for a failure where the provider provably
   did not start the work. Its mutants are filed as #541.
2. `compact::plan` (#615): the cut of an agent's conversation. The adapter
   chooses nothing about what is kept; it counts characters and applies the
   plan.

Parsers, transport, redaction and rendering stay tested and unproved, by the
loopback tests named under Evidence.

## Provider and version

- OpenAI, Responses API (`POST {base}/responses`), streaming.
- The default model is `DEFAULT_MODEL` in `provider.rs`, the one OpenAI's
  function-calling guide uses; `--model-id` replaces it. No other model name
  is assumed anywhere.
- Every request is a pure function of what the engine released: the whole
  conversation each time, `store: false`, `parallel_tool_calls: true`,
  `stream: true`, keys in a fixed order. The same events give the same bytes.

## Wire dialect

Server-sent events, read by `sse.rs` (LF or CRLF, comments, multi-line data,
split anywhere) and `stream.rs`. The events that matter:

| Event | Meaning here |
| --- | --- |
| `response.output_text.delta`, `response.refusal.delta` | Text, appended |
| `response.output_item.added` (function call) | A call is open |
| `response.output_item.done` (function call) | The call is complete, with its `call_id`, name and whole arguments; argument deltas are not read |
| `response.completed` | The one clean end; usage is `total_tokens`, else input plus output |
| `response.incomplete`, `response.failed`, `error` | A failure, with the provider's reason |

Anything else is ignored. A tool is decoded by `tools.rs` from the named
tool's schema and exactly its arguments; a call outside the set, with an
unknown or missing argument, an empty call ID or a call that never finished
fails the whole response, and nothing partial runs.

## Terminal events

A response ends in one of two ways. `response.completed` with every opened
call finished gives `Usage`, the text, then `Done` or the calls, in the order
written. Every other end (a failure event, an incomplete one, a stream that
stops inside a frame, a connection lost, no terminal event, a call that never
finished) gives the text so far and `Failed(reason)`, never `Done` and never a
call. The engine turns `Failed` into "the model's response failed: reason"
and the proved interrupt: the turn is **uncertain**, never settled, and the
stop site never sees it as finished. Nothing is sent to another provider.

## Endpoints

The base URL is `OPENAI_BASE_URL`, else `https://api.openai.com/v1`, and is
read from the operator's environment only: a project's files, the KB and
agent profiles cannot name a destination. `Endpoint::check` accepts `https`,
and `http` only for `localhost`, `127.0.0.1` or `[::1]`. Redirects are not
followed. The key is sent to this one origin and nowhere else.

## Credentials

- The key is `OPENAI_API_KEY` from the environment, else the credential stored by `/login` ([harness-login](2026-12-19-harness-login.md)). It is held in
  `Secret`, which has no `Debug` text and no `Display`, and is validated as
  visible ASCII without repeating it in the error.
- It is sent as the `Authorization` header and appears in no body, event,
  journal line, ledger line, view or error. Every message that leaves the
  transport is scrubbed of it and of anything shaped like a key.
- Commands run in the sandbox start from `--clearenv` with only `PATH`,
  `LANG`, `HOME` and the variables a tool root declares; an MCP server starts
  from a cleared environment and gets only the variables its entry names. The
  key reaches neither unless the operator names it.
- A recording (`--record FILE`, #470) writes no header, and redacts the key,
  key-shaped tokens, bearer tokens and every environment value of six or more
  characters from the request and the response. The file is created private
  (0600) and never overwritten. `--replay-provider FILE` is strict: a request
  whose redacted bytes match no unserved exchange fails the step and names
  the first differing field; `--replay-lenient` serves in order and prints
  each difference.

## Data policy

What leaves the machine, per request: the fixed instructions, the tool
definitions, and the conversation: the operator's prompts, the model's own
earlier text and calls, the results of tools the engine released (with their
receipt trailers), refusals, injected notes and mail (marked as data, not
instruction). Nothing else: no file is read for the provider, the KB is
reached only through a tool the model calls under the policy, and `store:
false` asks OpenAI not to retain the response. Before every request the
model-request site (#454) shows the policy the exact bytes and records their
SHA-256 and length in the session ledger (the bytes stay out of it); a
request that cannot be recorded is held and never sent.

## Retry

`retry::admit` decides, and only before the first response byte: a failed
connection, or a status of 429 (not an exhausted quota), 500, 502, 503 or
504. Any other status (a bad key, 400, quota), any failure after a byte, and
any other transport failure is final. At most three requests are made in all.
The wait is the provider's `Retry-After` capped at 30 s, else 1, 2, 4 s; an
interrupt ends the wait. There is no invisible retry after a response began,
so there is no double charge from a replay of a streamed answer.

## Bounds

| Bound | Value | On exceeding |
| --- | --- | --- |
| Connect | 10 s | a connection failure (retryable) |
| Idle on the wire (no byte) | 120 s | the turn fails: "took too long" |
| One response, whole | 900 s | the same, though bytes still arrive |
| Response bytes kept | 32 MiB | the response is refused whole |
| An error body read | 4 KiB | cut |
| Redirects | 0 | the status is the answer |
| Interrupt latency | 50 ms | the request is dropped |
| Context | 400,000 characters | the cut (`compact::plan`), shown to the operator as a Cut event; `WRITFOLD_COMPACT_AT` sets the token count that cuts after a turn, 0 for never |

The three time and size bounds live in `Endpoint.limits` and are shortened
only by tests.

## Dependency review

One blocking HTTPS client, `ureq` 2.12.1 pinned, default features off, only
`tls`: rustls on ring with the bundled web roots, no gzip, no cookies, no
JSON layer, no async runtime. The request runs on a worker thread the caller
polls. `sha2` (the audited crate) is used for digests, `serde_json` for the
wire. The binary `writfold` has none of these: the provider is admitted for
`writfold-agent` only, and Core's closure and its no-network tests (#450)
are untouched.

## Evidence and tests

All over the real client and a loopback socket, no real API:
`provider/tests/adapter.rs` (text, call, failed, truncated, incomplete and
unfinished streams, retry, a bad key, a journal that replays without asking),
`wire.rs` (every split of every fixture, the tool set, the retry bound),
`adversarial.rs` (a second decoder of the submitted bodies that can be shown
to fail, interleaved argument deltas, a silent, stalled, endless and oversize
server, a cut turn through the engine), `tape.rs` (record, strict replay,
redaction) and `compact.rs`.

## Not built yet

- A recorded keyed session as a fixture, and the sanitized fixture matrix
  with an opt-in example: they wait for the owner's first recording.
- A second provider.
- Mutants and links for `retry::admit` (#541).

## Decision log

- 2026-12-19: Written from the code at the time of the model-request site
  (#682) and the adversarial tests (#684). Accepted under the standing owner
  approval; the owner chose OpenAI with an API key from the environment on
  18 December 2026 (#454).
- 2026-12-22: What a request must keep stable for the provider's prompt
  cache, and the reasoning items it must send back, are decided in
  [prompt caching](2026-12-22-prompt-caching.md) (#911, #912). The request
  described here drops the reasoning items of earlier responses; that RFC
  changes it.
