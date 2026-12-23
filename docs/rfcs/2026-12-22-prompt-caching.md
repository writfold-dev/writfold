---
rfc: "2026-12-22-prompt-caching"
title: "Prompt caching with the provider: measure first, then keep the start of a request stable"
status: accepted
implementation: in-progress
authors: [Claude]
created: 2026-12-22
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/911"
milestone: "v0.6.0-dev.90"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Prompt caching with the provider

Accepted under the owner's standing approval. It adds to the
[OpenAI provider RFC](2026-12-19-provider-openai.md). OpenAI is the first
and only provider it speaks of.

## Summary

In fifteen real sessions the provider reported cached input tokens on one
request in 120. The cause is not known. OpenAI's documentation says caching
is automatic, and it does not say whether the ChatGPT sign-in route caches
or reports it. This RFC quotes what is documented, lists what is not, and
decides three things: the first step is a measurement on a real account;
the harness replays a conversation whole, which the documentation asks for
and the harness does not do today; and `/usage` shows what was read from
the cache and what was written to it.

## Motivation

From a drive of the harness on 22 December 2026 (#911), counted in its
journals: 120 `usage` lines, 119 with `"cached": 0`, one with 9,472 cached
of 10,289 input tokens. About 647,000 input tokens, 1.5% of them cached.
The requests were append-only with a stable start of 2,000 to 40,000
tokens, on `gpt-6.3-astra` through a ChatGPT plan sign-in.

Cached input is billed at a twentieth of the input rate on that model, and
a cached start is answered sooner. An agent that sends its whole
conversation with every step pays for this more than any other program
does.

## What OpenAI documents

Read on 22 December 2026. The quotations are exact.

From [Prompt caching](https://developers.openai.com/api/docs/guides/prompt-caching):

1. On by default: "Prompt caching is enabled by default for supported
   OpenAI models."
2. A whole prefix: "Cache reuse requires the entire rendered prefix to
   match."
3. A minimum: "The minimum cacheable prompt length is 1,024 tokens for
   GPT-5.6 and later and varies by request settings for earlier models."
4. Where a prefix ends, without any field set: "When
   `prompt_cache_options.mode` is `implicit`, OpenAI places a breakpoint at
   the end of the latest eligible message." The eligible messages are user
   messages, "the last tool response in a consecutive group of tool
   responses" and "the last developer message in the initial consecutive
   group of developer messages".
5. What a later request is matched against, in implicit mode: "The first 2
   and latest 50 explicit breakpoints, the implicit breakpoint, up to 20
   earlier eligible message endings, and the endpoint of the initial
   consecutive block of developer messages."
6. Top-level instructions are outside the cache on the models we use:
   "Models starting with GPT-6.2, including Astra and Sol, append these
   instructions after `input`, beyond eligible cache breakpoints." And:
   "OpenAI bills those instruction tokens at the uncached input-token rate
   on every request, even if you repeat identical instructions. To make
   reusable instructions eligible for caching, put them in a `developer`
   message at the beginning of `input`."
7. A key is not needed for routing on these models: "On GPT-5.6 and later,
   OpenAI handles cache routing automatically; the key is not needed to
   optimize caching." On earlier models a stable `prompt_cache_key` helps
   routing. In both cases: "Keys influence routing; they do not pin
   requests to a machine or guarantee a cache hit."
8. A hit depends on the machine: "A request can reuse a cached prefix only
   if it reaches a machine holding a matching entry that has not expired."
9. Writing costs more than plain input: "For GPT-5.6 and later, cache
   writes cost 1.25× the standard, uncached input-token rate for the
   default 30-minute lifetime." Reads cost 0.1× on most of these models and
   0.05× on GPT-6.3 Astra.
10. Both are reported: "Track `usage.input_tokens_details.cached_tokens`,
    `usage.input_tokens_details.cache_write_tokens`, the write counts by
    lifetime, input-token counts, latency, and realized cost."
11. What changes the prefix: the page's table names `model`, `tools`,
    `parallel_tool_calls`, `text.format`, `reasoning.effort`,
    `text.verbosity`, `image.context_compression` and `context_management`
    (compaction).
12. No promise: "The minimum lifetime governs eligibility for cache-read
    pricing. It does not guarantee that every request reuses stored KV
    tensors or has lower latency."

From [Reasoning](https://developers.openai.com/api/docs/guides/reasoning):

13. With `store: false`, which the harness sends: "When you create a
    response in stateless mode, reasoning items in the response's `output`
    array include an `encrypted_content` property by default."
14. What to send back: "pass back the reasoning items returned with the
    function calls along with the tool outputs. This lets the model
    continue reasoning after a tool call." And for earlier turns: "To use
    `all_turns` with `store: false`, preserve every output item, append the
    next user message, and replay the complete history".

From [Preview limitations](https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations)
of Sign in with ChatGPT for open-source apps, the route a plan uses:

15. "Set `store: false` and `stream: true`. Send `input` as an array
    containing the context needed for each request. Use `instructions` or
    developer messages; explicit `{type: "message", role: "system"}` items
    are rejected."
16. "Omit `background`, `conversation`, `max_output_tokens`,
    `max_tool_calls`, `metadata`, `moderation`, `multi_agent`, `prompt`,
    `prompt_cache_retention`, `safety_identifier`, `temperature`,
    `top_logprobs`, `top_p`, `truncation`, and `user`."
17. "Omit `previous_response_id` over HTTP and send the required history in
    `input`."

## What is not documented

- Whether the ChatGPT sign-in route uses the prompt cache at all, and
  whether its responses report `cached_tokens` and `cache_write_tokens` as
  the API-key route does. The preview page names caching once, in the list
  of fields to omit (`prompt_cache_retention`).
- Whether that route accepts `prompt_cache_key`, `prompt_cache_options` or
  `prompt_cache_breakpoint`. None is in its list of unsupported fields, and
  none is mentioned as supported.
- Whether a request that leaves out the reasoning items of earlier
  responses can still match a prefix that was written with them in the
  model's context. Item 5 suggests the prefix up to the last user message
  or tool result should still match.
- Which `reasoning.context` `gpt-6.3-astra` uses by default. The response
  reports the effective mode.
- Why one request of the 120 did hit. Its journal shows nothing that sets
  it apart: it followed a question the operator answered, as two requests
  before it did with no hit.

## What was measured

On 22 December 2026, on the ChatGPT plan route with `gpt-6.3-astra` (#911,
with a test since removed: `apps/writfold-agent/src/provider/tests/probe.rs` at
`94462820`). Each variant sent one
conversation of about 7,260 input tokens twice and then, after a tool round,
its continuation twice, three seconds apart.

| Variant | Cached, in each of four requests | Written |
|---|---|---|
| as the harness builds it | 0, 0, 0, 0 | 0 |
| instructions as the first developer message | 0, 0, 0, 0 | 0 |
| that, and every output item replayed | 0, 0, 0, 0 | 0 |
| with a `prompt_cache_key` | 0, 0, 0, 0 (the field is accepted) | 0 |
| with `prompt_cache_options` | refused: status 400, `invalid_parameter` | |

An exact repeat of a request seconds later reported nothing cached and
nothing written. So the shape of our request is not the cause on this route.
Not known: whether the route caches without reporting it, why one request
in 120 did report a hit, and what an API key gets (there was none to try).

## What the harness sends today

`apps/writfold-agent/src/provider.rs`, `body`: `model`, top-level
`instructions` (about 500 characters), `input` (the project's instructions
as a developer message, then the conversation), `tools`,
`parallel_tool_calls`, `stream`, `store: false`, and `reasoning.effort`
when one is chosen. On a plan the tools are grouped in one namespace
(`provider/plan.rs`). The conversation
(`provider/history.rs`) holds prompts, the model's text, calls and their
outputs. It does not hold the reasoning items a response returned, nor an
assistant message's `phase`, so neither is sent back.

By items 13 and 14 that is a fault whatever the cache does: after a tool
call the model is asked to go on without the reasoning it did before the
call.

## Decisions

1. **Measure before changing the request** (#911). A probe sends a fixed
   conversation three times on each route the operator has and prints the
   token counts, with one change at a time: the instructions moved, every
   output item replayed, a `prompt_cache_key`, `prompt_cache_options`. It
   prints counts only. Its table goes on the issue and into this RFC's
   "What is not documented".
2. **Count writes as well as reads.** The `usage` journal line and `/usage`
   hold `cache_write_tokens` beside `cached_tokens`. `/usage` shows the
   cached share of the input, and shows it only when the provider reported
   the counts.
3. **Replay the conversation whole.** Every output item of a response is
   kept in order and sent back: reasoning items, which are opaque to the
   harness, and an assistant message's `phase`. The journal holds them, so
   a resumed session sends the bytes the live one would have. A cut and a
   rewind drop them with their turn. This is done for the model's sake
   first (item 14); whether it also helps the cache is for the probe to
   show.
4. **The stable words are first in `input`.** The harness's instructions
   become the first developer message, before the project's, and top-level
   `instructions` is not sent (item 6; both routes accept a developer
   message, item 15). The saving is small, about a hundred tokens a
   request; it is done because it costs one line.
5. **The start of a request does not change within a session** unless the
   operator asked for it: the tool definitions and their order, and the
   first developer messages. `/model` and `/compact` change it (item 11)
   and that is accepted.
6. **Not sent, until the probe says otherwise:** `prompt_cache_key` (item
   7), `prompt_cache_retention` (item 16), `prompt_cache_options` and
   explicit breakpoints. The default, implicit mode with a 30-minute
   lifetime, is what a loop of tool calls wants.
7. **If no route caches**, decisions 2 and 3 are still built, the rest is
   dropped, and the guide says in one sentence that a plan's requests are
   not cached.

## Proof obligations

Nothing here decides what is met, refused or allowed, so nothing is proved
in Lean. The provider's cache is outside anything we can prove.

One property is ours, and it is what every decision above leans on. It is
stated and tested before the request is changed:

- **Append-only.** For one agent, with no cut, rewind or model change
  between two requests, the `input` of the earlier request is a prefix of
  the later one, item by item and byte by byte, and `tools` is equal. A
  property test over generated sessions (prompts, calls, outputs, mail,
  messages typed during a turn). Mutants: an item rewritten in place; a
  tool definition that moves; a developer message that changes.
- **A resumed session sends the same bytes.** The existing replay test,
  extended to the opaque items.

No model in TLA+: there is no interleaving to check. The order of items is
the order the engine released them, which `spec/HarnessSteer.tla` and
`spec/HarnessBatch.tla` already cover.

## Compatibility and reversibility

The journal gains a line kind for an opaque output item, and `usage` a
field. No earlier journal is read with them. Removing decision 3 removes
the item kind.

## Alternatives

| Choice | Why not |
|---|---|
| Send a `prompt_cache_key` and call it done | The documentation says it is not needed for routing on these models; the first guess is probably wrong |
| `previous_response_id` in place of replaying | It needs `store: true`; the plan route forbids it over HTTP (item 17), and the harness sends the whole conversation so that a replay gives the same bytes |
| Explicit breakpoints after every tool result | More to get wrong, and implicit mode already ends a prefix there (item 4) |
| Estimate the saving and show it | The harness holds no prices and shows no estimate |

## Evidence and tests

The probe's table; the property test; a recorded session of ten requests
whose last nine report cached tokens on at least eight, on a route the
probe found to cache.

## Rollout

#911 (the probe) first, with a real account; it can share a sitting with
#879, which asks the same account what a plan's responses state about
limits. Then #912 (decisions 2 to 5). Both in v0.6.0-dev.87.

## Unresolved questions

Those of "What is not documented". Each is a row of the probe's table.

## Decision log

- 22 December 2026: accepted under the owner's standing approval. Measure
  first; replay every output item; no cache field is sent until the
  measurement asks for one.
- 22 December 2026: measured on the plan route: nothing cached for any
  variant, an exact repeat included. #912 builds the counts and the share;
  the order of the request waits for a measurement with an API key.
- 22 December 2026 (groomed): a later drive on the same route reported
  cached tokens on 12 requests of 121 (8% of input), in no pattern the
  request explains. So the route caches sometimes and reports it. What is
  ours to hold is built without an account in #912: the counts, the share,
  the gap since the agent's last request on each `usage` line, and the
  append-only property. Replaying every output item and moving the stable
  words first wait for a measurement with an API key (#990).
- 23 December 2026: decision 3 is built in #912 without waiting for a
  measurement, for its first reason (item 14). The items are sent back only
  to the provider, account and model that made them, which a digest beside
  each response says; on another, or a refusal, they are dropped, and a
  refused request is sent once more without them. Decision 4 (the words
  first in `input`) stays with #990.
