---
rfc: "2026-12-22-usage-limits-and-activity"
title: "/usage: the limits a provider stated, and a record of use by day"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-22
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/877"
milestone: "v0.6.0-dev.90"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: /usage: the limits a provider stated, and a record of use by day

The owner used the harness with a ChatGPT sign-in on 22 December 2026 and
asked for what oh my pi's `/usage` shows: the account's limits with their
reset times, and a map of use by day. `/usage` today
([#850](https://github.com/writfold-dev/writfold/issues/850)) shows the
session's requests and tokens and names OpenAI's usage page. This RFC adds
the limits a provider stated and a record of use by day, without giving up
the rule that `/usage` prints no figure the harness worked out for itself.

The frames are in [`docs/design/commands.md`](../design/commands.md#usagelimits).

## Summary

- **Limits.** When a response states a limit (how much is left, the share
  used, when it resets), `/usage` shows it as a row with a meter, and names
  the request that stated it. A limit, a share or a time that no response
  stated is not shown. The harness holds no table of plan allowances and
  calls no endpoint to ask.
- **One seam for providers.** A table with one row per provider and sign-in.
  A row is a pure function from a response's headers and its last stream
  event to a list of windows. OpenAI with an API key is the first row: its
  headers are documented. OpenAI on a ChatGPT plan is the second, and what
  it can read is not known yet (below).
- **A record of use.** Each response adds one line to a file of the
  operator's, outside every repository: the day, the model and the token
  counts the provider reported. `/usage` shows the last 28 days as one row,
  and `/usage map` shows 26 weeks by day in the pager.
- **Reads without colour.** A meter is `▰▱`, as the context meter is. A day
  is a cell whose height is its level (`▁ ▃ ▅ ▇`), a dot for no use and a
  blank for a day before the record began. In ASCII the levels are `1` to
  `4`.

Nothing changes for a session that never types `/usage`, except the lines
the record gains. No request is spent, and no model sees any of it.

## Motivation

A person on a plan wants to know two things before starting long work: how
much of the allowance is left, and when it comes back. Today the harness
answers with a link. The owner also asked for the map: which days the tool
was used and how much.

An issue alone is not enough because the first question touches a rule the
[daily commands RFC](2026-12-22-daily-commands.md) set on the same day ("the
harness computes no quota and never infers when a limit resets"), adds a
file with a schema name, adds four glyphs, and depends on facts about the
provider that are only partly documented.

## Prior art: oh my pi

Read from the source of [oh my pi](https://github.com/can1357/oh-my-pi)
(MIT; a fork of the pi coding agent) at commit `be147d68` on 22 December
2026. Ideas were taken. No code or text was copied.

| What it does | Where |
|---|---|
| One normalised shape for every provider: a report holds limits; a limit has a label, a scope, a window (id, label, length, reset time) and an amount (used, limit, remaining, a fraction, a unit) | `packages/ai/src/usage.ts` |
| One usage provider per service, with two entry points: fetch a report from an endpoint, and parse the rate-limit headers of an ordinary response | `packages/ai/src/usage/*.ts` (about twenty providers) |
| For OpenAI through a Codex sign-in: `GET https://chatgpt.com/backend-api/wham/usage` with the access token and a `ChatGPT-Account-Id` header. The answer holds `plan_type`, `rate_limit.primary_window` and `secondary_window` (each `used_percent`, `limit_window_seconds`, `reset_at`), `additional_rate_limits`, `credits` and `spend_control` | `packages/ai/src/usage/openai-codex.ts` |
| The same windows from every response's headers: `x-codex-primary-used-percent`, `-window-minutes`, `-reset-at`, and the `secondary` three | the same file, `parseCodexRateLimitHeaders` |
| A history of limits: one row per provider, account and limit in a local SQLite table, at most one per hour | `packages/ai/src/auth/sqlite-credential-store.ts` (`usage_history`) |
| The view: a box titled `Usage`, a card per provider with a bar, the percentage left and the time to the reset for each window; under it a calendar of days in weeks, four steps of one colour, scaled by the square root of a day's share of the busiest day; cost when prices are known, else requests | `packages/coding-agent/src/ui/styles/panels/usage-dashboard.ts`, `usage-dashboard-model.ts` |
| The calendar's data: a statistics database built from the session files, read on a worker thread | `packages/coding-agent/src/stats/` |

| Taken | Why |
|---|---|
| A provider-neutral window (name, length, share, what is left, reset) and one reader per provider | A second provider is one more row, and the view never learns a provider's name |
| Reading the limits off ordinary responses | It costs no request and needs no second endpoint |
| A calendar of days in week columns | It answers "when did I use it" at a glance |
| A history kept outside the session files | A map over months must not need every journal of every repository |

| Not taken | Why |
|---|---|
| The `wham/usage` endpoint and the reset-credit endpoints | They are ChatGPT's own backend, which OpenAI's documentation for this sign-in says not to call (below), and the [login RFC](2026-12-19-harness-login.md) never calls |
| Cost | The harness holds no prices ([daily commands](2026-12-22-daily-commands.md), "No money") |
| A colour ramp for the calendar | The palette is closed, and a ramp says nothing without colour |
| SQLite, a worker thread, several accounts per provider | A few lines of JSON a day; one account per provider |
| A countdown ("resets in 2 h") | A printed block does not change, so it would be wrong a minute later. The row gives the time itself |

## What OpenAI states, and what is not known

Read on 22 December 2026. No authenticated request was made for this RFC.

**Documented.**

- With an API key, every response carries `x-ratelimit-limit-requests`,
  `x-ratelimit-remaining-requests`, `x-ratelimit-reset-requests` and the
  same three for `tokens`; a reset is a length of time such as `6m0s`
  ([rate limits guide](https://developers.openai.com/api/docs/guides/rate-limits)).
- With a ChatGPT sign-in for an open-source app, the app calls
  `POST https://api.openai.com/v1/responses` and `GET /v1/models` with the
  access token, and is told "do not point it at ChatGPT's `backend-api`
  endpoints"
  ([models and inference](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference)).
- A reached limit arrives as HTTP 429 or as `response.failed` with the code
  `subscription_sharing_usage_limit_exceeded`. The app is told: "Do not
  assume the entire plan is empty or infer a reset time from this code
  alone", and to send the user to `https://chatgpt.com/settings/usage`
  ([errors and recovery](https://developers.openai.com/siwc/token-sharing-open-source/errors-and-recovery),
  [UI guidelines](https://developers.openai.com/siwc/ui-ux-guidelines)).
- For Plus users a five-hour limit is shared by every app that uses the
  plan, and it does not apply for Pro users. A user can set one app's
  weekly limit as a share of the plan, from 10% to 100%, on that page
  ([profiles and sessions](https://developers.openai.com/siwc/token-sharing-open-source/profiles-and-sessions)).
- The access token's claims name no plan and no limit
  ([token reference](https://developers.openai.com/siwc/token-sharing-open-source/token-reference)).

**Not documented for the ChatGPT sign-in.** No page of that documentation
names a response header, a stream event, a field of the error or an endpoint
that states how much of the plan is left or when it resets. Its
[preview limitations](https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations)
page does not mention usage data at all.

**Used by oh my pi and not documented.** `chatgpt.com/backend-api/wham/usage`,
the `x-codex-primary-*` and `x-codex-secondary-*` response headers, and the
reset-credit endpoints. The same names are in the public source of OpenAI's
Codex CLI (`codex-rs/codex-api/src/rate_limits.rs`, which also reads a
`codex.rate_limits` stream event, and `codex-rs/backend-client`). They
belong to Codex's own sign-in and backend. Writfold's token is issued for
`https://api.openai.com/v1` and is sent nowhere else.

**To be found out with a real account**
([#879](https://github.com/writfold-dev/writfold/issues/879)). Whether a
response of `api.openai.com/v1/responses` to a plan's token carries any
`x-ratelimit-*` or `x-codex-*` header, whether its stream carries an event
about limits, and whether a `response.failed` for the limit carries a time.
If it does, the plan's reader reads it. If it does not, a plan shows what it
shows today, and the meter rows exist for API keys only.

## Behaviour

### The block

With an API key, after eighteen requests:

```text
· usage · as the provider reported it
  context    41.2k of 1.05M tokens · 4% · a cut is due at 120k
  main       18 requests · 212.4k in, 180.1k of them cached · 9.8k out
  reviewer   7 of 20 requests · 31.0k in · 2.2k out
  limits     OpenAI, with an API key · stated with request 18 of main, 22 Dec 14:02
  requests   ▰▱▱▱▱▱▱▱▱▱▱▱  9,412 of 10,000 left · resets 1s later
  tokens     ▰▰▰▰▰▰▰▱▱▱▱▱  840k of 2M left · resets 6m0s later
  days       ▅▃····· ▃▅▁··▁▃ ▇▁▃·▁▁▅ ▇▃▅··▅▃  to 22 Dec · 31.8M tokens · busiest 4.4M · /usage map
```

On a plan whose responses state their windows:

```text
  limits     OpenAI, Using ChatGPT plan · stated with request 18 of main, 22 Dec 14:02
  5 h        ▰▰▰▰▰▰▰▰▱▱▱▱  62% used · resets 22 Dec 17:40
  7 d        ▰▰▰▱▱▱▱▱▱▱▱▱  18% used · resets 27 Dec 09:00
  page       see and limit this app's use: https://chatgpt.com/settings/usage
```

On a plan whose responses state nothing, which is what the documentation
promises:

```text
  limits     OpenAI, Using ChatGPT plan · no limit or reset time was stated in this session
  refused    request 19 of main: your ChatGPT plan's limit, or the one set for Writfold, is reached
  page       see and limit this app's use: https://chatgpt.com/settings/usage
```

The rules:

- **The `limits` row** names the provider and the sign-in, then the newest
  statement: the request that carried it and the time it arrived. Before the
  first request of a session it shows the newest statement in the record
  (below), with `in an earlier session`. With none, it says none was stated.
- **A window's row** is labelled by the length the provider stated (`5 h`,
  `7 d`), else by the provider's own name for it (`requests`, `tokens`,
  `primary`). The harness never names a window "weekly" on its own.
- **What a row holds**, each part only if stated: the meter, then the share
  (`62% used`) or what is left of what (`840k of 2M left`), then the reset.
  A share is shown when the provider gave one, or gave both a limit and
  what is left; nothing else produces a percentage.
- **A reset** is a time when the provider gave one (`resets 22 Dec 17:40`,
  in the operator's time zone, as `/resume` writes dates), and the
  provider's own length when it gave a length (`resets 6m0s later`, later
  than the time on the `limits` row). There is no countdown.
- **A statement that has ended is not drawn.** When `/usage` is asked after
  a window's stated reset time, the row reads `5 h   stated 22 Dec 14:02 ·
  that window ended 22 Dec 17:40`, with no meter and no share: the share is
  no longer about the present.
- **The meter** has twelve cells. No cell is lit at 0, all twelve only at
  100% or more, and anything between lights at least one and at most
  eleven, so the meter never says "empty" or "full" unless the number does.
  It is amber on faint, as the context meter is. Colour marks no threshold.
- **A reached limit** keeps today's row: the request and the provider's
  words. If that failure stated a time, the row ends with it.
- **The page row** stays on a plan whatever was stated, because the limit
  the user set for this app is seen and changed only there.
- **The `days` row** is the last 28 days, oldest first, in sevens, then the
  last day, the sum of tokens and the busiest day's tokens, which is the
  scale. Without a record the row is left out.
- **Narrow.** The meter goes to eight cells, then `used`, `stated with` and
  the cached count go, then the text after the day cells. A number, a reset
  time and a day cell are never cut. See
  [the frame at 60](../design/commands.md#usage60).
- **Length.** More than twelve rows open in the pager, as any block does.

### The map

`/usage map` opens the pager:

```text
usage map · tokens the provider reported, by day · 26 weeks to 22 Dec 2026

         Jul     Aug       Sep     Oct     Nov       Dec
  Mo                                   ▅ ▇ · ▅ ▇ · · ▁ ▁ ▅
  Tu                                   ▃ ▃ · ▃ ▃ ▃ · ▃ ▅ ▃
  We                                 ▇ ▃ · ▁ ▅ ▃ ▅ ▃ ▇ ▇
  Th                                 · ▅ ▅ ▅ · · ▃ ▅ ▁ ▃
  Fr                                 ▅ · ▁ ▃ ▇ ▇ · ▁ ▃ ▅
  Sa                                 · · · · ▁ · · · · ·
  Su                                 · · ▁ · · · · · ▁ ·

  · none   ▁ to 1.1M   ▃ to 2.2M   ▅ to 3.3M   ▇ to 4.4M   blank: before the record began, 14 Oct
  42 days with use · 61.4M tokens in 2,140 requests · busiest 16 Dec, 4.4M
  by model   gpt-6.3-astra 58.2M · another-model 3.2M
  not counted   12 requests whose usage the provider did not report
  kept in    ~/.local/state/writfold/usage · numbers and model names, and nothing else
```

- **A cell is a day**, in the operator's time zone. A column is a week,
  Monday first. Twenty-six weeks are 51 cells, so the grid is the same at
  100 and at 60 columns.
- **What is counted** is the input and output tokens the provider reported
  for the responses that arrived that day, for every agent of every session
  on this machine. A response without a usage report adds to `not counted`
  and to no cell.
- **The level** is the quarter of the busiest day in view that the day
  reached: `▁ ▃ ▅ ▇`. A day with any use is never a dot, and the busiest
  day is always `▇`. The legend states the four bounds in tokens, so a cell
  can be read as a number.
- **Three kinds of empty.** A dot is a day with a record and no use. A
  blank before the first line is a day the harness knows nothing about. A
  blank after today is the future.
- **No colour is needed.** The level is the cell's height. All lit cells
  are amber; the dot is dim.
- **ASCII.** `·` is `-` and the levels are `1 2 3 4`
  ([frame](../design/commands.md#usagemap60)).

### The status box

When the newest statement puts a window at 90% or more, and that window has
not ended, the first status line gains one field in the warning tone, for
example `5 h 92%`. It goes when a later response states less or the reset
time passes. It is dropped with the agent count on a narrow terminal. The
number is the provider's; the threshold is the only thing the harness adds,
and it adds no number.

### With the working line and full screen

- The working line of
  [#874](https://github.com/writfold-dev/writfold/issues/874) shows this
  turn's tokens. `/usage` shows the session's and the account's. The same
  counts feed both; neither estimates.
- With full screen as the default
  ([#873](https://github.com/writfold-dev/writfold/issues/873)) the block is
  a block of the transcript as before, and the map is the pager's page.
  Neither needs a screen of its own.

### What an existing setup can notice

`/usage` has up to four more rows. `/usage map` exists. A directory
`writfold/usage` appears under the operator's state directory. `[usage]
record = false` in a harness file stops the record. The status box can hold
one more field.

## Proof obligations

None: no decision logic changes. Nothing here lets a call through, refuses
one or counts as evidence. A limit that is reached is already not retried
(`provider::plan::spent`), and that does not change.

There is nothing worth a Lean proof. The laws below are small and are held
by property tests; each has a mutant that must fail a test.

- **Stated or absent** (`reader`). For any response, every number in a
  window is a field of that response: removing a header removes exactly the
  parts read from it, and a response with no limit field yields no window.
  Mutant: a default for a missing limit.
- **The meter is honest at its ends** (`cells`). No cell exactly at 0, all
  cells exactly at 100% or more, and the count never falls as the share
  rises. Mutant: plain rounding up, which fills the meter at 96%.
- **The level is honest at its ends** (`level`). Level 0 exactly for no
  tokens, level 4 for the busiest day, and never falling as tokens rise.
  Mutant: rounding down, which draws a used day as a dot.
- **Ended is not drawn** (`ended`). A window whose reset time is not after
  the time of asking yields no share and no meter. Mutant: `<` for `<=`.
- **Folding keeps the sums** (`fold`). For any lines of a month, the sums by
  day and model are the same before and after folding. Mutant: dropping the
  cached count.
- **Noninterference.** For any tape, the engine's commands and the bytes of
  every request are the same with and without `/usage`, `/usage map` and
  the record.

- **Tested and unproved:** the readers against recorded headers and
  streams; the journal codec; the record's file IO; golden frames at 100
  and 60 columns and in ASCII.
- **Referent:** every number names its source on the `limits` row. A day's
  count is the provider's report, summed.
- **Universe:** the responses this machine received since the record began.
  The remainder is printed: `not counted`, and the blank cells.
- **Site:** none.

## Design

### The seam

In `apps/writfold-agent/src/provider/limits.rs`, shared shapes in
`writfold-harness`:

```rust
/// One limit as a provider stated it with a response. A part that was not
/// stated is `None` and is not shown.
pub struct Window {
    /// The provider's own name: `requests`, `tokens`, `primary`.
    pub name: String,
    /// Its length in seconds.
    pub length: Option<u64>,
    /// The share used, in hundredths of a percent.
    pub used: Option<u32>,
    /// What is left, and of how much.
    pub left: Option<(u64, u64)>,
    pub resets: Option<Resets>,
}

pub enum Resets {
    /// A time, in seconds since 1970.
    At(u64),
    /// A length after the response arrived, with the provider's own text.
    After(u64, String),
}

/// How one provider and sign-in states its limits.
pub struct Reader {
    pub id: &'static str,              // "openai-key", "openai-plan"
    pub says: &'static str,            // "OpenAI, with an API key"
    pub page: Option<&'static str>,
    /// The response's headers and its last stream event in, windows out.
    pub read: fn(&Head, Option<&serde_json::Value>) -> Vec<Window>,
}

pub static READERS: &[Reader] = &[OPENAI_KEY, OPENAI_PLAN];
```

A second provider adds a row and a fixture. The view takes `Window`s and
knows no provider.

- `OPENAI_KEY` reads the six `x-ratelimit-*` headers: two windows, each
  with what is left of what and a reset length.
- `OPENAI_PLAN` reads whatever
  [#879](https://github.com/writfold-dev/writfold/issues/879) finds in
  the responses of the documented route, pinned by a fixture recorded from
  a real session with its values replaced. Until then it returns nothing.
  It never makes a request of its own.

The transport passes response headers on (today it reads `retry-after`
only). The event that carries a response's token counts gains the windows
and the time the response arrived, and the journal line carries both, so a
resumed or replayed session prints the same block.

### The record of use

`$XDG_STATE_HOME/writfold/usage/YYYY-MM.jsonl`, else
`~/.local/state/writfold/usage/`. The directory is mode 0700 and each file
0600. The first line of a file is `{"schema":"writfold-usage/1"}`. Then one
line per response:

```json
{"at":1798034531,"day":"2026-12-22","provider":"openai","via":"plan","model":"gpt-6.3-astra","in":21240,"cached":18010,"out":980,"stated":[{"name":"primary","length":18000,"used":6200,"resets":{"at":1798047600}}]}
```

- **What a line never holds:** a path, a repository, a session, a prompt,
  an account or a key. Only the day, the provider, the sign-in mode, the
  model and numbers.
- **A count the provider did not report is an absent key**, so "not
  reported" and zero stay apart.
- **`day`** is the operator's local date when the response arrived, written
  then, so a later change of time zone does not move old days.
- **One line is one `write`** to a file opened for appending, under 4 KiB,
  so the lines of two sessions never mix.
- **A failed write never stops a call.** It is not the journal. `/usage`
  then says `days  not recorded: <why>`.
- **Folding.** A month older than the previous one is rewritten once to one
  line per day and model (the sums, and the last `stated`), through a
  temporary file and a rename.
- **Off.** `[usage] record = false` in either harness file. A project file
  can turn it off and cannot turn it on.
- **Deleting it** loses the map and nothing else.

`/usage` reads the months it needs when it is asked, once: seven files for
the map, two for the `days` row.

### Glyphs

`▁ ▃ ▅ ▇` are added to `glyph.rs` with the fallbacks `1 2 3 4`, one cell
each, and to the glyph table and the ASCII list of the
[final-design RFC](2026-12-18-harness-final-design.md) when they are built.
`█` is not used for the top level: it is the cursor, and its fallback is
`_`. The tones are existing ones: amber for a lit cell ("the meter's filled
cells"), faint for an idle meter cell, dim for the dot. The palette does
not change.

## Compatibility and reversibility

Journals gain fields on the response line; nothing is owed to earlier
development journals. The record is new; an older binary ignores it.
Removing the feature removes the rows and leaves a directory the operator
can delete. `writfold-usage/1` gets its `[[sort]]` row in `laws/laws.toml`
when it is built.

## Alternatives

- **Call `chatgpt.com/backend-api/wham/usage`**, as oh my pi does. It would
  give a plan's windows today. Rejected as the default: OpenAI's
  documentation for this sign-in says not to call that backend, the token
  is issued for another audience, and the login RFC's promise is that the
  token goes to `api.openai.com` only. It is the owner's to overrule; see
  the unresolved questions.
- **A table of plan allowances in the harness**, with use counted locally.
  Rejected: the limit is shared with every other app on the plan and a
  per-app limit can be set, so a local count is wrong by design.
- **Build the map from the journals.** Rejected: journals live in each
  repository's Git directory, are per work tree, and a deleted clone would
  delete its days.
- **Fixed thresholds for the levels** (100k, 1M, 10M). Stable, but a heavy
  user's map would be one level. The legend prints the bounds instead.
- **A grid of hours by days.** It shows a five-hour window well and fits
  60 columns. Not chosen for the first version because the owner asked for
  the calendar; it can be a second page of the same record.
- **A screen of its own, with tabs**, as Claude Code and oh my pi have.
  Rejected for the reason the daily commands RFC gives: one more owner of
  the keys for rows a block and the pager show as well.
- **Do nothing.** The link stays the only answer on a plan.

## Evidence and tests

Recorded header sets for an API key (present, partly present, absent,
malformed) and whatever #879 records for a plan; the property tests above;
golden frames for every `usage*` frame of `docs/design/src/commands.txt`;
`apps/writfold-agent/tests/slash.py` extended; the sentinel test of #850
extended to the record file (no key, token, path or session id in it); a
test that two processes appending at once leave only whole lines.

## Rollout

Each step is safe alone. No milestone is set here.

1. [#879](https://github.com/writfold-dev/writfold/issues/879): find
   out what a plan's responses state, and record a fixture.
2. [#880](https://github.com/writfold-dev/writfold/issues/880): the
   seam, the API-key reader, the event and the journal line.
3. [#881](https://github.com/writfold-dev/writfold/issues/881): the
   limit rows of `/usage`.
4. [#882](https://github.com/writfold-dev/writfold/issues/882): the
   plan's reader, from what step 1 found.
5. [#883](https://github.com/writfold-dev/writfold/issues/883): the
   record of use.
6. [#884](https://github.com/writfold-dev/writfold/issues/884): the
   `days` row and `/usage map`, with the four glyphs.
7. [#885](https://github.com/writfold-dev/writfold/issues/885): the
   status box field.

## Unresolved questions

None blocks acceptance. Each has a default the owner can change.

1. **The undocumented endpoint (owner).** Default: never called. If step 1
   finds that a plan's responses state nothing, the meter rows on a plan
   exist only by calling `wham/usage`, against the provider's written
   instruction.
2. **The record is on by default.** It holds numbers and model names only.
   The other choice is off until `[usage] record = true`.
3. **The scale of the map** is the busiest day in view. The other choice
   is fixed bounds.
4. **The 90% field in the status box.** The other choices are no field, or
   the field at any share.
5. **Twenty-six weeks.** A year needs 105 cells and does not fit 100
   columns with a label.

## Decision log

- 2026-12-22: drafted after the owner asked for oh my pi's `/usage` in
  Writfold's design language. Accepted under the owner's accept-by-default
  rule and blanket approval; the owner reviews, amends or rejects
  afterwards.
- 2026-12-22: this RFC narrows one sentence of the
  [daily commands RFC](2026-12-22-daily-commands.md): `/usage` still
  computes no quota and infers no reset time, and now shows a limit and a
  reset time that a response stated.
