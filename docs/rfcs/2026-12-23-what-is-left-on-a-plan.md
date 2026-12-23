---
rfc: "2026-12-23-what-is-left-on-a-plan"
title: "What is left on a ChatGPT plan: asked of OpenAI's Codex CLI, and shown first"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-23
updated: 2026-12-23
issue: "https://github.com/writfold-dev/writfold/issues/1114"
milestone: "v0.6.0-dev.90"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: What is left on a ChatGPT plan

Accepted under the owner's standing approval. It amends the
[usage RFC](2026-12-22-usage-limits-and-activity.md) and hangs from
[models from several providers](2026-12-23-models-from-several-providers.md),
which gives every provider the same first section on `/usage`.

## Summary

The owner used v0.6.0-dev.88 and said what `/usage` lacks: how much of the
plan is left, and when it comes back. The usage RFC found that the route a
ChatGPT sign-in uses states no limit, and that OpenAI tells such apps not to
call ChatGPT's backend. Both were read again on 23 December 2026 and both
hold. This RFC does not change them. It adds one source that is allowed:

- **OpenAI's own Codex CLI answers.** When the operator has it installed and
  signed in, `codex app-server` has a method that returns the plan's windows
  and the saved resets. Writfold asks that program, on the operator's
  machine. Writfold's own token still goes to `api.openai.com` and nowhere
  else.
- **`/usage` opens with what is left**, above everything, at every width:
  one row a window, then the saved resets. Who said it and when is on the
  heading row.
- **Without Codex, or without its sign-in, there is no meter**: one line
  says exactly what to run, and the page's address.
- **Nothing is spent.** A saved reset is shown and not used.

No kernel and no proof input. Agent crates only.

## Motivation

A person on a plan decides by two numbers: what is left this week, and when
the week ends. Today `/usage` shows a great deal and neither of these. The
usage RFC answered with a link, because the only other source it knew was a
backend our sign-in must not call. The Codex CLI is a second source the
operator already trusts with that account, made by the provider, and asking
it is a local act.

An issue alone is not enough: the usage RFC said the harness "calls no
endpoint to ask" and never names a window on its own, and both sentences
change.

## What Codex states

Read from the JSON schema that codex-cli 0.174.0 generates for its
app-server (`codex app-server generate-json-schema`), offline, on 23
December 2026. No request was made with an account: Codex is installed on
the machine this was written on and is not signed in.

`codex app-server` speaks JSON lines on standard input and output: the
client sends `initialize`, then the notification `initialized`, then
requests.

| Method | Answer, the parts used |
|---|---|
| `account/read` | `account` (`type`; for a ChatGPT account `email` and `planType`), `requiresOpenaiAuth` |
| `account/rateLimits/read` | `rateLimits.primary` and `.secondary`, each `usedPercent`, `windowDurationMins`, `resetsAt`; `rateLimits.planType`, `.credits` (`hasCredits`, `unlimited`, `balance`), `.rateLimitReachedType`; `rateLimitsByLimitId`; `rateLimitResetCredits` (`availableCount`, and `credits`, each `title`, `grantedAt`, `expiresAt`, `status`) |
| `account/rateLimitResetCredit/consume` | takes `idempotencyKey` and an optional `creditId`; answers `reset`, `nothingToReset`, `noCredit` or `alreadyRedeemed`. **Not called** |

The README of the app-server names the read method only in passing. So it
is treated as a versioned interface that may change without notice:

- Every field is optional to the reader. A missing or mistyped field
  removes the part of the row it would have filled and nothing else.
- A method Codex does not have, an error, or no answer in time gives
  `Codex did not say`, with the version and the reason. Nothing is guessed
  and nothing older is drawn in its place.
- The version this was written against is in the code and in the row's
  help: `read against codex-cli 0.174.0`.

## Behaviour

### The first section of `/usage`

`/usage` opens on Overview, and Overview begins with **What is left**. It
stands above the calendar, the session and the models in one column, and at
the top of the left column in two. Frames:
[`docs/design/providers.md`](../design/providers.md#usage) (PR #1113).

```text
  What is left     OpenAI · ChatGPT plan · Pro                    as Codex said · 23 Dec 14:02
  weekly    ▰▰▰▰▰▰▰▰▰▱▱▱▱▱▱▱▱▱▱▱▱▱▱▱   38% left   resets Fri 26 Dec 14:00
  5 hours   ▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▱▱▱▱   82% left   resets today 17:40
  2 saved resets · the first expires 3 Jan
```

- **A row is a window.** Its label comes from the length Codex stated: 300
  minutes is `5 hours`, 10,080 is `weekly`, a length of 28 to 31 days is
  `monthly`, any other is the length (`3 days`). With no length it is
  Codex's own name (`primary`). This amends the usage RFC, which wrote
  `7 days`: the owner asks for the week by its name, and the name is still
  only a reading of a stated length.
- **The share is what is left**, bold: 100 minus the `usedPercent` Codex
  stated. That subtraction is the only arithmetic. The meter shows what is
  left too, so a full meter is a full allowance. The rows the API-key
  reader draws change to the same form (`94% left`), so that one screen
  never mixes "used" and "left".
- **The reset** is the time Codex stated, in the operator's time zone, with
  the weekday when it is within a week. No countdown.
- **Saved resets** are one row when `availableCount` is above zero: the
  count, and the earliest `expiresAt` among those whose status is
  `available`. With one: `1 saved reset · expires 3 Jan`. With no expiry
  stated: the count alone. No key acts on the row.
- **Credits**, when stated: `credits  12.50 left`, or `credits  unlimited`.
- **The plan's name** on the heading row is `planType` as Codex wrote it,
  with a capital letter; `unknown` is not shown.
- **A window that has ended** when the screen is painted is drawn as the
  usage RFC says: the statement and when it ended, no meter.
- **A reached limit** is the row in the failure tone (`weekly   0% left ·
  resets Fri 26 Dec 14:00`), and the saved-resets row under it.
- **Other limits.** When `rateLimitsByLimitId` holds more than the main
  limit, each further one is a row with Codex's `limitName`. At 60 columns
  only the main limit's rows are kept and one line says how many more
  there are.
- **The longest window stands first**, the week before the five hours.
- **Today** follows the section: the day's tokens and requests, from the
  record of use. `r` asks Codex again.

### Whose plan it is

Codex answers for the account Codex is signed in to. Writfold may be signed
in to another.

| Found | Shown |
|---|---|
| Both name an account and they are the same | `as Codex said` |
| They differ | The rows are drawn. The heading row, in the warning tone: `the plan Codex is signed in to: b…@example.com · Writfold is signed in as a…@example.com` |
| One of them names none | `as Codex said, for the account Codex is signed in to` |
| Writfold uses an API key for OpenAI | Codex is not asked. An API key spends no plan; its rows are the headers', as today |

The comparison uses the account's address from `account/read` and the one
in Writfold's own sign-in. Neither is written to the journal, the record of
use or a log.

### When it is asked

- When `/usage` opens, and when `/model` opens (for the figure beside a
  provider).
- When the operator presses `r` on `/usage`.
- For the status line, at most once in five minutes, and only while the
  session's sign-in is a ChatGPT plan.
- Never before a request, never between a prompt and its first request,
  never on the engine's thread. A request is not delayed by a millisecond.
- The answer is kept in memory for the session with its time. `/usage`
  draws the kept answer at once, with its time, and replaces it when the
  new one arrives.
- With `[usage] ask = false` in the operator's file, or in a project's (a
  project can turn it off and not on), nothing is asked.

### How it is asked

- A thread of its own starts `codex app-server`, found on the operator's
  `PATH`, with standard input and output as pipes.
- **In an empty folder** made for it under the operator's state directory.
  The work tree is not its folder and is not named to it.
- **What goes to it:** `initialize` with the client's name `writfold` and
  its version, `initialized`, `account/read`, `account/rateLimits/read`.
  No thread is started, so no model is called. No prompt, no path, no
  project's name, no session ID.
- **Its environment** is the operator's, without any variable that
  Writfold itself set for the session (`WRITFOLD_*`), and without
  `OPENAI_API_KEY`: the question is about the plan Codex is signed in to.
- **A time limit of five seconds** for the whole exchange. Then the
  process is stopped and the row says `Codex did not say (no answer in
  5 s)`.
- **One process per question.** It is stopped as soon as it has answered.
  Nothing of it lives between questions, and the session's end stops one
  that is in flight. A process that does not end on a closed pipe is
  killed.
- Its standard error is read and dropped. Nothing it prints reaches the
  transcript or a model.

### Without Codex

No meter, no share, no reset. Three rows:

```text
  What is left     OpenAI · ChatGPT plan
  OpenAI's Codex CLI knows what is left on a ChatGPT plan, and it is not installed.
  Install it, then run: codex login
  Or see https://chatgpt.com/settings/usage
```

Installed and not signed in: `Codex is installed and not signed in. Run:
codex login`, and the page.

### The status line

What is left is the figure the owner uses most, so the status line always
holds it. This replaces the field of
[#885](https://github.com/writfold-dev/writfold/issues/885).

- The line shows what is left of the **longest stated window**, dim:
  `weekly 38% left`.
- **Amber from 20% left** or less. **Red when it is used up**, with its
  reset: `weekly used up · resets Fri 14:00`.
- When a shorter window has less than 20% left, that one is shown in its
  place.
- On a narrow line the dim form gives way first. The amber and red forms
  are never dropped.
- With nothing stated there is no field, and nothing is put in its place.

### Two meters

A meter of a limit shows what is left, and empties. The context meter
shows what is used, and fills. Both stay; the word `left` or `used` always
stands beside the number, and `docs/design/language.md` gains that rule.

### Spending a saved reset

Not built. It is filed with its rules, for the owner to ask for
([#1116](https://github.com/writfold-dev/writfold/issues/1116)):

- never automatic, and never by a model, a tool, a rule or a child;
- only from a box the operator opens on the saved-resets row, which starts
  on No and says what Codex says it would do;
- one idempotency key for each attempt, made when the box opens, so that a
  second Enter or a retry cannot spend two;
- the outcome is Codex's own word, shown as it came.

### What an existing setup can notice

`/usage` begins with a new section. On a ChatGPT plan with Codex installed,
`/usage` starts a `codex` process for at most five seconds. Limit rows say
`left` where they said `used`. The status line always holds what is left
when something was stated.

## Proof obligations

None for Core: nothing here lets a call through, refuses one or counts as
evidence. The model sees none of it.

Laws held by property tests, each with a mutant that must fail one:

- **Stated or absent** (`left::read`). Every number on a row is a field of
  Codex's answer or 100 minus one. Removing a field removes exactly the
  part read from it. An answer with no window yields no row. Mutant: a
  default for a missing `usedPercent`.
- **Left is honest at its ends** (`left::share`). `0% left` only for a
  stated 100 or more, `100% left` only for a stated 0; never above 100 or
  below 0. Mutant: no clamp.
- **The label is the length's** (`left::label`). `weekly` only for 10,080
  minutes. Mutant: `weekly` for the second window whatever its length.
- **Ended is not drawn**, as in the usage RFC.
- **Never in the way** (noninterference). For any tape, the engine's
  commands and the bytes of every request are the same whether Codex
  answers, hangs, fails or is absent. The fake Codex in the test sleeps
  past the limit and the turn's timing does not change.
- **Nothing of the project goes out.** A test with a fake `codex` that
  records its arguments, its folder, its environment and its input: no
  byte of the work tree's path, the prompt, the session ID or a key is in
  them.
- **One process, and it ends.** After the answer, after the time limit and
  after the session's end, no child process is left.
- **Tested and unproved:** the JSON-lines exchange against a recorded
  answer made from the schema, with every field present, each field
  missing in turn, an error answer and an unknown method; golden frames.
- **Referent:** the heading row names the source and the time for every
  number under it.
- **Universe:** what Codex answered at that time for its account. What it
  did not say is not on screen.
- **Site:** none.

## Design

- `apps/writfold-agent/src/usage/codex.rs` (new): find the program, run
  the exchange, stop the process. `usage/left.rs` (new): the answer to
  `Window`s, the saved resets, the label, the share. Both behind the seam
  of [#880](https://github.com/writfold-dev/writfold/issues/880): a
  `Window` gains nothing; the source is a second kind beside a `Reader`,
  an `Asked { said_by, at, windows, saved, credits, plan, whose }`.
- `crates/writfold-harness-view/src/usage/`: the section, first in the
  Overview; the rows in `left` form.
- `crates/writfold-harness-view/src/status/`: the field.
- Not journaled and not in the record of use: it is not a response of the
  session. A replayed session asks again or shows nothing.

## Compatibility and reversibility

None owed. Removing it removes the section's rows for a plan and leaves the
link.

## Alternatives

- **Call ChatGPT's backend with Writfold's token**, as oh my pi does (read
  at commit `af0d85b`). Still rejected, for the reasons of the usage RFC.
- **Read Codex's files** (`~/.codex`). They hold its tokens. Never.
- **Keep one `codex app-server` for the session** and listen for
  `account/rateLimits/updated`. Fresher, and a process to keep, restart
  and explain. One process per question is enough for a number that
  changes by the minute at most.
- **Use Codex as the provider for a plan.** Another project.
- **Count locally against a table of allowances.** Rejected by the usage
  RFC: the plan is shared with other apps.
- **Do nothing.** The link stays the only answer on a plan.

## Evidence and tests

A fake `codex` program in the tests (a script the test writes) that answers
from recorded JSON lines. The recorded answers are built from the schema of
0.174.0, since no signed-in account was used; the first run against a real
account goes on [#1114](https://github.com/writfold-dev/writfold/issues/1114)
with its values replaced.

## Rollout

In v0.6.0-dev.90, after #880 and #881:

1. [#1114](https://github.com/writfold-dev/writfold/issues/1114): the
   source: ask Codex, read tolerantly, stop it.
2. [#1115](https://github.com/writfold-dev/writfold/issues/1115): the
   section first on `/usage`, the saved resets, whose plan it is, the
   status line.

Backlog: [#1116](https://github.com/writfold-dev/writfold/issues/1116),
spending a saved reset.

It is small enough for dev.90 on one condition: #880 and #881 are in first,
since it adds a source to their seam and rows to their section. If they
slip, this goes with them.

## Unresolved questions

1. **Owner: spending a saved reset from Writfold at all.** Default taken:
   not built; shown only.
2. **The first real answer.** The shapes are from a schema, not from an
   account. Whether a signed-in Codex answers `account/rateLimits/read`
   without a model request, and how long it takes, is checked first in
   #1114. If it needs longer than five seconds the limit is raised, never
   the thread changed.

## Decision log

- 2026-12-23: accepted under the owner's standing approval. What is left
  comes from OpenAI's Codex CLI when the operator has it; shown first;
  `left` and not `used`; `weekly` for a stated week; no meter without a
  statement; one process per question, five seconds, an empty folder;
  saved resets shown and not spent. The usage RFC's two findings stand.
- 2026-12-23: after the owner saw the frames (PR #1113): the status line
  always shows what is left of the longest stated window, dim; amber from
  20% left; red when used up, with its reset; a shorter window under 20%
  takes its place; on a narrow line only the dim form gives way. The
  longest window stands first on `/usage`; a Today row follows; `r` asks
  again. Both meters stay: left for limits, used for context.
