---
rfc: "2026-12-23-models-from-several-providers"
title: "Models from several providers: one name for a model, one table of what a provider can do, and /login, /model, /usage and children across them"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-23
updated: 2026-12-23
issue: "https://github.com/writfold-dev/writfold/issues/1117"
milestone: "v0.6.0-dev.91"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Models from several providers

Accepted under the owner's standing approval. It builds on the
[login RFC](2026-12-19-harness-login.md) ("a provider is data and one
adapter"), the [child models RFC](2026-12-22-child-models.md) and the
[usage RFC](2026-12-22-usage-limits-and-activity.md), and amends each where
it says so. [What is left on a ChatGPT plan](2026-12-23-what-is-left-on-a-plan.md)
is its first part.

The frames are [`docs/design/providers.md`](../design/providers.md)
(PR [#1113](https://github.com/writfold-dev/writfold/pull/1113)). The
owner has seen them. Where they went further than the first draft of this
text, the frames were taken, and the text below says what they show.

## Summary

The harness speaks to one provider. The owner now has two more
subscriptions (Kimi Code and Z.ai's GLM) and asked for one story: sign in
to several, see what is left on each, choose any of their models for the
session and for children.

- **Words.** A *provider* answers requests. A *sign-in* is how it knows the
  operator: a plan or a key. A *model* is written `provider/id` everywhere.
  An *effort* is one of six words, of which a model takes some or none.
- **One table** says what each provider and model can do. Every screen
  reads it; no screen knows a provider by its name.
- **One more wire form.** Kimi and GLM both speak Chat Completions, so one
  adapter serves both.
- **`/login` is a screen**: the providers with their state, then each
  one's own steps, a check that spends nothing, and sign-out of one.
- **`/model`** lists the models of every provider that is signed in, with
  what is left beside each provider.
- **`/usage`** opens with what is left for every provider that is signed
  in.
- **Children** may run on another provider. The first time a project's
  content would go to a provider, the operator says yes.
- **Three laws**, proved before anything is wired: a key goes to its own
  provider's host only; no agent runs on a provider the operator has not
  allowed here; the name shown is the name sent.

## Motivation

From use of v0.6.0-dev.88, in the owner's words: "I have now glm and kimi
subscriptions to test things out", a `/login` flow for them, and "`/usage`
and `/model` all needs to work with models that are available from
different providers, subagent dispatch can specify the model, thinking
level". The login RFC foresaw a second row and nothing was built for one:
the adapter is named `OpenAi`, the table of models is OpenAI's, `/login`
is a box with two choices, and the child models RFC left a child on
another provider "out of scope until there is a second provider".

An RFC is needed because a second provider is a second company that
receives a project's content, and a second key that must not reach the
first company's host. Those are decisions, and they get laws.

## The words

| Word | Means | Written |
|---|---|---|
| provider | Who answers the requests | An id (`openai`, `kimi`, `zai`) where it is typed; a name (`OpenAI`, `Kimi Code`, `Z.ai (GLM)`) where it is read |
| sign-in | How a provider knows the operator: a **plan** (a subscription) or a **key** (pay as you go). One per provider at a time. A key in the environment wins and is called `environment` | `ChatGPT plan`, `API key`, `Kimi Code plan`, `GLM Coding Plan` |
| model | One model of one provider | `provider/id`: `openai/gpt-6.3-astra`, `kimi/k3.1-pro`, `zai/glm-5.4` |
| effort | How hard a model is asked to think | `none`, `low`, `medium`, `high`, `xhigh`, `max`; a model takes a subset, or none |
| what is left | The share of a window that remains, as its provider stated it | `38% left`, with who said it and when |

### One name for a model

`provider/id`. The same text in `/model`, `--model-id`, a `spawn` call's
`model`, an agent profile, `[model] children`, the journal, an agent's
row, `/usage` and the record of use.

- **The split.** The text before the first `/` is a provider only if it is
  the id of a row of the table. Otherwise the whole text is an id. So an id
  that holds a `/` of its own is still one id.
- **A bare name** (`gpt-6.3-astra`) means the session's provider, wherever
  it is written. In a file it is read at each start against the session
  that starts.
- **Shown in full** wherever a person or a model may copy it. A narrow
  column may drop the prefix of the session's provider, and only that one.
- **Today's names** keep working: they are bare, and the session's
  provider is OpenAI until something else is chosen.
- **This replaces `provider:id`** of the child models RFC, which was never
  built. A slash is what the owner already types in other tools, and ids
  with a colon exist.

## One table

`apps/writfold-agent/src/providers/`: a row for each provider and a row for
each model the harness knows something about. Data only; adding a provider
that speaks a wire form already built is a row and a fixture.

**A provider's row:**

| Field | Says |
|---|---|
| `id`, `name` | `kimi`, `Kimi Code` |
| `wire` | `responses` or `chat` |
| `sign_ins` | Each: a name, plan or key, the base address, the environment variable, how it is entered (browser, or a pasted key), where a key is made, and a notice the operator must answer first, if any |
| `hosts` | Every origin (scheme, host, port) a credential of this provider may be sent to. Nothing else, and no two rows share one |
| `check` | The request that proves a key and spends nothing, or next to nothing |
| `limits` | How it states what is left: `headers` (read from a response), `asked` (a second source), or `none` |
| `pages` | Where the operator sees their usage and their keys |
| `keeps` | What of an answer must be sent back in the next request (reasoning, or nothing) |

**A model's row:** the id, the context length, the efforts it takes and
what is sent for each, whether it takes images, whether it calls tools,
whether it reports cached input. A model the provider lists and the table
lacks is offered with `·` in every column the table would fill: none is
guessed.

No row has a field for a client name or a `User-Agent`. Every request of
every provider says `writfold/<version>`. See "Who we say we are".

### An effort a model does not take

Never silently.

| Who asked | Result |
|---|---|
| The operator, in `/model` | Only the efforts the model takes stand on its row. A typed one outside them is answered with the list and not set |
| The operator switches to a model that does not take the session's effort | The model is set, and the row says `effort xhigh is not taken by kimi/k3; it takes none, so none is sent` (or the nearest lower one it takes, named) |
| A `spawn` call | Refused before the child starts, with the efforts that model takes (as the child models RFC decided) |
| A profile | The session's effort if the model takes it, else none; the spawn's result says which |

Where a provider's wire has no effort field and a switch instead (thinking
on or off), the model's row maps our words to it, and only the words in
the row are offered.

## The second wire form

Today's adapter speaks OpenAI's Responses. It becomes
`provider/wire/responses.rs` behind the same `Model` port, and
`provider/wire/chat.rs` is added: Chat Completions with a stream.

| Part | `chat` |
|---|---|
| Request | The whole conversation each time, as messages; the tools as functions; keys in a fixed order, so the same events give the same bytes |
| Stream | Server-sent `chat.completion.chunk`s to `[DONE]`; text deltas; tool calls gathered by their index; the engine gets the same steps as today |
| Finished | Only when the stream says so. `tool_calls` with at least one call, or `stop` with none. A call has an ID and a name, no two share an ID, and its arguments are whole JSON. Anything else (`stop` with calls, `tool_calls` with none, another or an unknown reason, an error object inside the stream, a stream that ends without a reason) is a failure with the provider's words that keeps the text and runs no call. A connection lost after the reason and before the counts leaves a finished answer whose usage is not reported |
| Tool results | A `tool` message for each call, by its id, directly after the assistant message and in the calls' order; a note or mail that arrived between two results follows the last |
| Reasoning | Not drawn, as today (the other wire draws none either, and the engine has no step for it); the working line runs as it does. Whether it is sent back is the provider row's `keeps`, set from the provider's own pages and proved by a recorded exchange. Never sent to another provider |
| Effort | One the model is not documented to take is refused before anything is sent |
| Usage | The last counts, asked for with the stream where the provider wants that; cached input when the provider reports it, else absent (never zero) |
| Errors | 401 is a sign-in that failed. A 429 is final with the provider's words, unless its `error.code` or `error.type` is one the provider documents as passing (several requests at once, an overload): that one is asked again under the retry law as it stands, only before any byte, within its bounds and after `Retry-After`, and the working line says the wait, which `Esc` ends. The codes are data in the provider's row, each with its page and date |
| Journal | The engine's own events, as today. A resumed session replays them and asks nobody |

The codes that pass, read on 23 December 2026:

| Provider | Passes | Final | Page |
|---|---|---|---|
| Kimi | `rate_limit_reached_error` (but not one that names `TPD`, the day's allowance), `engine_overloaded_error` | `exceeded_current_quota_error`, anything else | `https://platform.kimi.ai/docs/api/errors` (the platform's page; Kimi Code is checked by #1122) |
| Z.ai | `1302`, `1305` | `1308`, `1310`, `1316` to `1321`, anything else | `https://docs.z.ai/api-reference/api-code` |

A used-up allowance is final because waiting a few seconds cannot fill it.
A short limit on requests at once is what several children starting
together meet, and failing each of them for it would break that use.

One adapter serves Kimi and GLM. GLM also has a Responses address; it is
not used first, because the plan's key is documented for the Chat
Completions address and one adapter proved once is less than two. If the
qualification shows GLM's Responses needs nothing new, the row changes
and no code does.

## Who we say we are

Every request carries `User-Agent: writfold/<version>` and no header that
belongs to another tool. Kimi's rules say so in words ("Tampering with the
client identifier (User-Agent) is considered a violation"); it is the rule
for every provider. oh my pi sends another client's headers to Kimi (read
at commit `af0d85b`); nothing of that is copied.

## The providers

Facts from each provider's own pages, read on 23 December 2026. No request
was made with an account for this RFC.

### OpenAI

As built. Sign-ins: `ChatGPT plan` (browser) and `API key`. Wire:
`responses`. Hosts: `api.openai.com`, and `auth.openai.com` for the
sign-in itself. Limits: `headers` for a key; `asked` (the Codex CLI) for a
plan.

### Kimi Code

| | |
|---|---|
| Sign-in | A key from the Kimi Code Console (`https://www.kimi.ai/code/console`, as Kimi's overview page links it), pasted. One sign-in, two places: `https://api.kimi.ai/coding/v1` (outside China) or `https://api.kimi.com/coding/v1` (China). The operator chooses the place before pasting |
| Wire | `chat` |
| Hosts | `api.kimi.ai` or `api.kimi.com`, whichever was chosen, and only that one |
| Models | `k3.2-flash`, `k3.1-pro`, `k3.1-pro-highspeed`, `k3`, `k3-256k`, `kimi-for-coding`, `kimi-for-coding-highspeed`, by the plan's tier. The list the provider answers is the list shown |
| Limits | A rolling five-hour window and a monthly total. No usage address is documented |
| Rules | Other tools are allowed. The client must say who it is |
| Environment | `KIMI_API_KEY` |

### Z.ai (GLM)

| | |
|---|---|
| Sign-ins | Two, and their keys are not interchangeable: an **API key (pay as you go)**, and a **GLM Coding Plan** key. The plan's key is made at `https://z.ai/manage-apikey/apikey-list` (Z.ai's quick start: Personal Coding Plan, Plan Overview). For the other key the screen points at Z.ai's own guide, `https://docs.z.ai/devpack/notice/api-key-management`, since no page read names a billing address |
| Wire | `chat`, at `https://api.z.ai/api/coding/paas/v4` for the plan. The pay-as-you-go address is taken from Z.ai's pages when it is built |
| Hosts | `api.z.ai` |
| Models | `glm-5.4`, `glm-5.3`, `glm-5.3-flash` |
| Limits | Five-hour and weekly credits on the plan. No usage address is documented |
| Rules | The plan is "strictly limited to use within officially supported tools". Writfold is not on that list, and use elsewhere "may result in restricted benefits" (`https://docs.z.ai/devpack/usage-policy`; the notice links it) |
| Environment | `ZAI_API_KEY` |

**The plan's rule is said before a plan key is taken.** `/login` lists the
pay-as-you-go key first. Choosing the plan key opens a notice that starts
on `Not now`:

> Z.ai limits the Coding Plan to the tools it lists. Writfold is not on
> that list, and Z.ai says use in other tools may restrict the plan's
> benefits. It is your account and your decision.

with `Not now`, `Use the pay-as-you-go key instead` and `Use my plan key
anyway`. The harness never names itself as a listed tool, to Z.ai or to
anyone. From a shell, `login zai --method plan` prints the notice and
needs `--i-have-read-the-plan-rule`; a script cannot agree by accident.

### What each provider's `/usage` shows

| Provider, sign-in | What is left comes from | Recommended |
|---|---|---|
| OpenAI, key | The headers of each response | Built (#880) |
| OpenAI, plan | The Codex CLI, asked | Yes ([its RFC](2026-12-23-what-is-left-on-a-plan.md)) |
| Kimi Code | `GET {base}/usages`, which oh my pi reads and Kimi does not document | **Yes, marked** |
| Z.ai, plan | `GET https://api.z.ai/api/monitor/usage/quota/limit`, which oh my pi reads and Z.ai does not document | **Yes, marked, and only after "Use my plan key anyway"** |
| Z.ai, pay as you go | Nothing known | The page |

Why yes for the two undocumented reads, where ChatGPT's was no: they use
the operator's own key at the provider's own host, the host the key
already goes to with every request, and no page of either provider tells
a client not to. ChatGPT's backend is another host than our token is for,
and its provider says not to call it. What it costs: an address that may
change or vanish. So:

- the heading row says `(undocumented)` beside who said it;
- every field is optional, and an answer that cannot be read gives one
  line with the provider's page, never a guess;
- asked when `/usage` or `/model` opens and at most once in five minutes
  for the status box; never before a request;
- `[usage] ask = false` turns every asked source off;
- the shapes are recorded from a real account before the reader is
  written; nothing is taken from another tool's source but the address.

## Behaviour

### `/login`

A screen of its own, as `/usage` is. `Esc` gives the session back as it
was. Several sign-ins at once is the normal case.

**The list.** One row a provider: its name; its state (`signed in`, `not
signed in`, `environment key`, `sign-in ended`, `key refused`); the
sign-in; whose it is (the account as the provider named it for a browser
sign-in; the last four characters for a key; the variable's name for the
environment); when it was last checked; how many models it lists. A mark
stands on the provider the session's model is on. `Enter` opens a row,
`x` signs out of it.

**A provider's own steps.**

- *Browser* (OpenAI's plan): the address is shown and the browser is
  opened when there is one; a masked row takes the address the browser
  ended on when the callback cannot be reached; `Esc` gives up.
- *A pasted key*: where keys are made, then a masked row. No character of
  the key is drawn. Under it: where it is kept, and the one host it is
  sent to.
- *A place first* (Kimi) or *a notice first* (Z.ai's plan), then the key.

**The check.** After a key is entered, or the browser returns, one request
proves it: the provider's list of models, which spends nothing. Where a
provider has no such address the check is one request with one output
token, and the screen says that it spends about ten tokens. Outcomes:

| Answer | Result |
|---|---|
| The list | Stored. A short screen says what the key brought: the models, and what is left of each window if the provider said. Two choices: back to the list, or open `/model`. The session's model is never changed by a sign-in |
| 401 or 403 | `api.kimi.ai refused the key. Nothing was stored.`; the masked row again |
| No answer in ten seconds, or another failure | `Stored, not checked`, with the reason; the list says `not checked` |

**Sign-out of one.** `x` on a row, or `/logout kimi`: a question, then the
credential is removed. OpenAI's plan is also ended at the issuer, as today.
When the session's model is on that provider the question says that the
next request will fail until another model is chosen. A key from the
environment cannot be signed out; the row says where it is set.

**From a shell:** `writfold-agent login [openai|kimi|zai] [--method
plan|key] [--api-key-stdin]`, `logout <provider>`, `status` (one line a
provider). A key is never an argument.

**Keys.** In the existing credential file, one entry a provider, mode
0600. Pasted hidden. Never in a log, a journal, an event, a URL, a
message to a model or the process list.

### `/model`

The list under the prompt, as today, in groups: one group for each
provider that is signed in.

- **A group's heading**: the provider and the sign-in; at the right, what
  is left on its tightest window (`weekly 38% left`), or `left: not
  stated`.
- **A model's row**: its id, its context length, the efforts it takes,
  and `images`, `tools`, `cache` for what it has; the operator's note and
  `children` when `[model] children` lists it.
- **A provider that is not signed in** is one row at the end: `Kimi Code ·
  not signed in`. `Enter` on it opens `/login` at that provider.
- **The effort is chosen on the row.** The row in focus shows the efforts
  its model takes, the chosen one in brackets; `←` `→` move between them
  and `Enter` takes the model and the effort together. There is no second
  list. The other rows show the range, and `·` is a model that takes none.
- Typing filters over `provider/id`.

**A switch in the middle of a session**, to another provider:

| What | Goes along? |
|---|---|
| The operator's and the agent's messages, tool calls and their results | Yes, as the new wire writes them |
| Reasoning items | No. They are the first provider's, often sealed, and are never sent to another. They stay in the journal |
| The cached start | No. The new provider has cached nothing; the append-only start (#912) begins again there |
| Loaded skills, instructions, tool definitions | Yes; they are the harness's |
| Running children | They keep the model they started with |

The operator is told in the confirmation row: `model kimi/k3.1-pro ·
effort medium · from the next request`, and under it `Kimi Code gets this
session's messages, tool calls and results. 41 reasoning items stay with
OpenAI. Nothing is cached there yet.`

- **It must fit.** When the session holds more than the new model takes,
  it is not switched: `this session holds 310k tokens and kimi/k3 takes
  128k. /compact first.`
- **The first time in a project** that a session would go to a provider,
  a box asks, starting on No (see "Where a project's content goes").
- A switch back sends the first provider its own reasoning items again
  where the journal still holds them, so its cache can match.

### Children

A `spawn` call's `model` and `effort`, a profile's, and `[model] children`
all take `provider/id`. The child models RFC's rules hold unchanged:
which name wins, what is refused and what falls back, and that a
grandchild's set never grows.

- **The allow list covers providers.** `[model] children` names models in
  full. A model of a provider that is not signed in is not offered, and
  the start says so in one row.
- **A child on another provider** than its parent needs that provider to
  be allowed for this project (next section).
- **When a child's provider reaches its limit**, the child ends as failed
  with the provider's words. It is not retried and never moved to another
  provider by the harness: that would send its content to a company
  nobody chose for it. The spawn's result names the provider, the window
  and the reset if one was stated, and how to read what the child did
  (`read agent:N`). The requests it had reserved and not spent go back to
  its parent, by the budget's laws. The parent may spawn again and name
  another model.
- **When the session's own provider reaches its limit**, the turn ends as
  today, and the row adds `/model lists what else is signed in`.
- An agent's row shows `provider/id · effort`.

### Where a project's content goes

A request sends the conversation, files read and command output to the
provider. A second provider is a second company.

- The harness keeps, for each project, the providers its content may go
  to, in the operator's own state (beside the kept tool roots). A
  project's file cannot add one.
- **Starting a session** on a provider at a terminal adds it: the
  operator chose it.
- **A `/model` switch** to a provider not in the set asks once: `Send this
  session to Kimi Code? It gets the conversation so far and what the
  agent reads from now on.` No, or Yes.
- **A child** on a provider not in the set raises a box in the form of
  the approval box that is built: `Kimi Code would receive what this
  child reads: files of this project, command output, its task.` with
  `Yes for this session`, `No`, `Other`, and a tick for `this project`.
  It starts on No.
- **With no operator** (a program drives, `--once`), a provider outside
  the set is refused with one line and the allowed ones.
- `/status` lists the set and how to take a provider out.

### `/usage`

- **What is left** is the first section: one block for each provider that
  is signed in, the session's first. Each block is drawn from `Window`s
  and a heading that says who stated them and when; the view knows no
  provider.
- **By model** and the Models tab name models in full and group them by
  provider when more than one has use. The Session tab's table gains the
  model and the effort of each agent.
- The record of use already holds the provider and the sign-in on every
  line.
- **Today** stands between what is left and the calendar: the day's
  tokens and requests, from the record. `r` asks the asked sources again.

### The status line

What is left is the figure the owner uses most, so it is always there.

- The line shows what is left of the **longest stated window of the
  session's provider**, dim: `weekly 38% left`.
- **Amber from 20% left** or less. **Red when it is used up**, with its
  reset: `weekly used up · resets Fri 14:00`.
- When a shorter window has less than 20% left, that one is shown in
  place of the longest.
- A child's provider is named when it is not the session's and is amber
  or red: `kimi 5 h 6% left`.
- On a narrow line the dim form gives way first. The amber and red forms
  are never dropped.
- With nothing stated, there is no field.

This replaces the field of
[#885](https://github.com/writfold-dev/writfold/issues/885) (one field at
90% used).

### Two meters

A meter of a limit shows what is **left**, and empties. The context meter
shows what is **used**, and fills. Both stay. The word `left` or `used`
always stands beside the number, and `docs/design/language.md` says so in
one rule.

### Start and status

The start box's model row is `openai/gpt-6.3-astra · high · ChatGPT plan`.
With more than one sign-in, one dim row names the others. `/status` has a
line for each provider. Not signed in anywhere: `Not signed in. /login
lists the providers.`

### What an existing setup can notice

Models are written with their provider. `/login` is a screen. `provider:id`
is not read. A journal line for a model holds the full name.

## Proof obligations

Formalization first: the kernel and its proofs land before the seam is
changed, and nothing calls it until then.

### Laws that speak of one provider today

| Law | Where | What changes |
|---|---|---|
| `auth::decide::pick` (`env_wins`, `never_expired_stored`, `refresh_before_expiry`, `api_key_is_stable`) | the agent | Nothing in the function. It is asked once for each provider, with that provider's environment variable and credential. A test states that one provider's inputs never change another's answer |
| `native::model::choose` and its nine laws | Core | Nothing. It decides over numbers the host gives to names; the host now numbers full names. `never_outside_allowed` and `child_never_widens` therefore already hold across providers |
| `retry_only_before_the_response` | Core | Nothing: it is about one request |
| `provider::plan::spent` (a reached limit is not retried) | the agent | Read for each provider's own words; the rule is the same |
| `native::budget` | Core | Nothing: fuel is requests, whoever answers them |
| The append-only start (#912) | the agent | Stated per provider: a switch begins a new start, and a test says the old provider's start is byte-equal when the session returns to it |
| Stated or absent (the limits reader) | the agent | Extended to an asked source: every number is a field of an answer, with who said it and when |

### New: `crates/writfold-core/src/native/provider.rs`

Total functions, proved in `proofs/Calculus/Provider.lean`.

```text
attach(own: [origin], origin) -> Attach | Bare
goes(to: P, session: P, allowed: [P], operator: bool) -> Send | Ask | Refuse
split(text, known: [name], session) -> (provider, id)
show(provider name, id) -> text
short(provider name, id, known, own: bool) -> text
```

- **A key goes to its own provider's origins only.** An *origin* is a
  scheme, a host and a port, as the `url` crate normalises them: a key for a
  gateway on `localhost:8080` is not a key for `localhost:9090`, nor for
  `http` on a name it was given for `https`. The host numbers origins, and
  `own` is the credential's own: those of its provider's row, for its
  sign-in and its chosen place. So a ChatGPT token goes to OpenAI's own
  origin while an API key may also go to the operator's gateway, and a Kimi
  key goes to the place that was chosen and not the other. The origin of
  `OPENAI_BASE_URL` in the operator's environment joins `own` for an API key
  only, never for a plan token; no file can add one.
  - `key_goes_home`: `attach` is `Attach` exactly when the origin is in `own`.
  - `unknown_host_bare`, `others_host_bare`: an origin of no row, or of
    another provider's row, gets no credential. That no two rows of the real
    table share an origin is a check of the table.
  - The transport calls `attach` for every request, the model list and the
    check included, and has no other way to add an authorization header (by
    type). A redirect to another host is not followed.
- **No agent runs on a provider that was not allowed here.**
  - `allowed_goes`: `Send` exactly when `to` is the session's provider or is
    in `allowed`.
  - `outside_asks_or_refuses`: otherwise `Ask` with an operator and `Refuse`
    without one; never `Send`.
  - `allowed` holds the project's set and every provider the operator has
    chosen for this session, so a child already at work is never asked about
    or refused because the main agent moved with `/model`. A resumed session
    takes those choices from its journal, not from the table. A host rule,
    tested.
  - `project_never_adds`: the set is built from the operator's state alone (a
    host fact, stated as a test: a project file holding the key refuses the
    start).
  - With `native::model::choose`: a child's model is in the operator's list
    (`never_outside_allowed`) **and** its provider passes `goes`. Both must
    hold; neither replaces the other.
- **The name shown is the name sent.**
  - `named_round_trip`: `split(show(name, id))` is that provider and `id`, for
    every provider of the table and every id, one with a `/` of its own too.
  - `bare_is_session`: text that begins with no provider's name and `/` is an
    id of the session's provider, whole. So a mistyped prefix
    (`kimmi/k3`) is such an id; `/model` and `spawn` say so, before anything
    is sent, when no model of that name is listed and a provider's name is
    close.
  - `short_round_trip`: what a narrow column shows is read back the same. The
    session's prefix is not dropped from an id that begins with a provider's
    name.
  - `sent_is_shown`: the id put on the wire is the second part of `split` of
    the text the row shows; the host has one function from a choice to both.
- **A journal written before** holds bare names, read against that journal's
  session's provider (OpenAI for all of them), not against the provider a
  resumed session is on.
- **Mutants:** `attach` ignoring the origin; `Send` for a provider outside the
  set; `Ask` with no operator; a split at the last `/` and not the first; a
  bare name read as the first provider of the table; a narrow column that
  always drops the session's prefix.

### Tested and unproved

The `chat` wire against recorded streams of each provider (text, one
call, several calls, reasoning, a cut stream, 401, 429); the same events
giving the same bytes; the check; the credential file with three entries;
golden frames. A sentinel test for each provider: a made-up key is in no
journal line, event, log, message or URL, and reaches no host but its
own. **Noninterference:** with one provider signed in, the bytes of every
request are what they were before this RFC.

- **Referent:** a model's row names the provider that will receive the
  request. What is left names who stated it.
- **Universe:** the providers of the table that are signed in. One not
  signed in is one row that says so.
- **Site:** `goes` is asked where a model is chosen: at start, at
  `/model`, at `spawn`.

## Design

- `apps/writfold-agent/src/providers/` (new): the table. `auth.rs`'s
  `PROVIDERS` moves here.
- `provider/wire/responses.rs` (today's `provider.rs` and its modules),
  `provider/wire/chat.rs` (new), behind one `Model` port. The adapter is
  chosen per agent by its model's provider, so a session's agents may be
  on different providers at once.
- `provider/transport.rs`: `attach` before a header is set; no redirect.
- `auth/store.rs`: an entry for each provider (it is already keyed by
  provider). `auth/decide.rs` asked per provider.
- `login.rs` and `crates/writfold-harness-view`: the screen.
- `select/` (the `/model` list): groups, and the figure of what is left.
- `child_models.rs`: full names; the providers allowed for the project.
- `journal/`: the model event and the usage line hold the full name.
- `crates/writfold-harness`: `ModelChoice` carries the provider; the
  engine asks `provider::goes` where it asks `model::choose`.
- No protocol changes, so no TLA+ model. The box for a child's provider
  is one more request of the operator's queue (`spec/HarnessAsk.tla`
  covers it as it covers any).

## Compatibility and reversibility

None owed. Bare names keep their meaning while OpenAI is the session's
provider. A journal written before holds bare names and is read as
OpenAI's.

## Alternatives

- **A gateway of someone else's** (OpenRouter and the like) for
  everything. One adapter, and a third company in every request, and no
  plan could be used. Not chosen; it can be one more row.
- **The Anthropic form of Kimi's and Z.ai's addresses.** A third wire for
  no gain while both speak Chat Completions.
- **`provider:id`.** Decided once and never built. Replaced, above.
- **Map a missing effort to the nearest.** Silent, so no. The nearest
  lower one may be used only when the row says so in words.
- **Move a child to another provider when its own is spent.** It sends
  content where nobody chose. No.
- **Say we are a listed tool, for Z.ai's plan.** Never.
- **`/login` as the box it is, with more rows.** Three providers, five
  sign-ins, a notice and a check do not fit a box of five rows.
- **No yes for a second provider.** The list in the operator's file would
  be the only word. The box costs one answer a project and says, at the
  moment it matters, which company gets the files.

## Evidence and tests

As under "Tested and unproved". Each provider is qualified by hand once
with a real key, on its own issue: the check, a turn with a tool call, a
limit's words, what the usage address answers; the recorded exchanges
have their values replaced.

## Rollout

Tracker [#1117](https://github.com/writfold-dev/writfold/issues/1117).
In this order:

| # | Issue | Needs | Release |
|---|---|---|---|
| 1 | [#1114](https://github.com/writfold-dev/writfold/issues/1114), [#1115](https://github.com/writfold-dev/writfold/issues/1115): what is left on a ChatGPT plan | #880, #881 | v0.6.0-dev.90 |
| 2 | [#1118](https://github.com/writfold-dev/writfold/issues/1118): laws, `native::provider` | nothing; proofs first | v0.6.0-dev.91 |
| 3 | [#1119](https://github.com/writfold-dev/writfold/issues/1119): the table, `provider/id`, the wire behind one port, a key to its own host | #1118 | v0.6.0-dev.91 |
| 4 | [#1120](https://github.com/writfold-dev/writfold/issues/1120): `/login` as a screen, the check, sign-out of one | #1119 | v0.6.0-dev.91 |
| 5 | [#1121](https://github.com/writfold-dev/writfold/issues/1121): the Chat Completions wire | #1119 | v0.6.0-dev.92 |
| 6 | [#1122](https://github.com/writfold-dev/writfold/issues/1122): Kimi Code | #1121, #1120 | v0.6.0-dev.92 |
| 7 | [#1123](https://github.com/writfold-dev/writfold/issues/1123): Z.ai (GLM) | #1121, #1120 | v0.6.0-dev.93 |
| 8 | [#1124](https://github.com/writfold-dev/writfold/issues/1124): `/model` across providers, and a switch in mid-session | #1119, one second provider | v0.6.0-dev.93 |
| 9 | [#1125](https://github.com/writfold-dev/writfold/issues/1125): children on another provider | #1124 | v0.6.0-dev.93 |
| 10 | [#1126](https://github.com/writfold-dev/writfold/issues/1126): `/usage` by provider | #1115, one second provider | v0.6.0-dev.93 |

## Unresolved questions

For the owner; none blocks the work before it.

1. **Z.ai's plan key in a tool Z.ai does not list.** It is the owner's
   account. Default taken: `/login` says the rule and starts on `Not
   now`; the pay-as-you-go key is offered first. Blocks only the plan
   half of #1123.
2. **The two undocumented usage reads.** Default taken: yes, marked, with
   one switch to turn them off.
3. **Which place for Kimi** (outside China or China) is a choice at
   sign-in; no default is taken for the owner.
4. **A real key for each** is needed once to qualify the wire and record
   the shapes. Only the owner has them.

## Decision log

- 2026-12-23: accepted under the owner's standing approval. `provider/id`
  everywhere, a bare name is the session's provider; one table; one Chat
  Completions adapter for Kimi and GLM; `/login` a screen; a key to its
  own host only, no agent on a provider not allowed here, the name shown
  is the name sent, as laws first; a spent child is never moved; every
  request says it is Writfold; Z.ai's plan rule is said before a plan key
  is taken; the two undocumented usage reads are recommended, marked.
- 2026-12-23: the frames (PR #1113) were shown to the owner and taken on
  the five points where they went further: the effort is chosen on the
  row with `←` `→`, with no second list; a short screen after a key
  works; the child's box in the form of the built approval box; the
  status line's rule; a Today row and `r` on `/usage`. One change to
  both: the status line always shows what is left of the longest stated
  window of the session's provider, dim, amber from 20% left, red when
  used up with its reset; a shorter window under 20% takes its place; on
  a narrow line only the dim form gives way. Both meters stay: left for
  limits, used for context. The Kimi Code Console's address and Z.ai's
  key page were confirmed from their own pages.
- 2026-12-23: stating the laws (#1118) changed four things. `attach` takes
  the credential's own origins, not a provider per host: one provider has
  credentials and places that reach different origins, and a port or scheme
  is part of where a key goes. The operator's `OPENAI_BASE_URL` stays usable
  with an API key. `allowed` holds every provider the operator chose for the
  session. `short` and its law were added: a narrow column that dropped the
  prefix from `openai/...` as an id would have named another provider.
- 2026-12-23: with the naming (#1119), a screen and the text an agent reads
  drop the session's provider's prefix wherever that reads back the same, not
  only in a narrow column: a session with one provider shows what it showed
  before, to the character. The name is in full where a second provider is in
  play, in the journal and on the way to the adapter. The record of use keeps
  its two fields, the provider and the id, which are the name in full.
- 2026-12-23: the Chat Completions wire (#1121). A 429 a provider documents
  as passing is asked again under the retry law as it stands, and every other
  one is final; before, every 429 was final. Reasoning is not drawn, since
  nothing draws it today. `stop` with tool calls is a failure: neither
  provider's pages show it.
