---
rfc: "2026-12-22-usage-limits-and-activity"
title: "/usage: the limits a provider stated, and a record of use by day"
status: accepted
implementation: partial
authors: [Fable]
created: 2026-12-22
updated: 2026-12-23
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

Amended on the same day, after the owner used the first version of the
design: `/usage` "doesn't display something beautiful like Claude Code,
like in Claude Code it takes the full screen, we wanted a heatmap as well".
`/usage` is now a screen of its own with the calendar on it, and the
calendar has tones. What a figure may be has not changed.

Amended a third time on 22 December 2026, after the owner saw both
directions drawn: the **Overview is one page in two columns** from 96 columns
([frame](../design/usage.md#overview)), and one column below that. Session and
Models stay as tabs.

Amended a fourth time on 23 December 2026 by
[what is left on a ChatGPT plan](2026-12-23-what-is-left-on-a-plan.md): the
Overview's first section is **What is left**; a row says the share left
and not the share used; a stated week is labelled `weekly`; and for a
ChatGPT plan the harness asks OpenAI's Codex CLI, when the operator has it.
Where the text below says otherwise (`62% used`, `7 days`, "calls no
endpoint to ask"), that RFC is the one to follow. The two findings of "What
OpenAI states" stand as written.

The frames are in [`docs/design/usage.md`](../design/usage.md).

## Summary

- **Limits.** When a response states a limit (how much is left, the share
  used, when it resets), `/usage` shows it as a row with a meter, and names
  the request that stated it. A limit, a share or a time that no response
  stated is not shown. The harness holds no table of plan allowances and
  calls no endpoint of ChatGPT's to ask. (Amended 23 December 2026: it may
  ask OpenAI's Codex CLI on the operator's machine.)
- **One seam for providers.** A table with one row per provider and sign-in.
  A row is a pure function from a response's headers and its last stream
  event to a list of windows. OpenAI with an API key is the first row: its
  headers are documented. OpenAI on a ChatGPT plan is the second, and what
  it can read is not known yet (below).
- **A record of use.** Each response adds one line to a file of the
  operator's, outside every repository: the day, the model and the token
  counts the provider reported.
- **A screen.** `/usage` opens a screen on the alternate screen with three
  tabs: **Overview** (the limits, this session and the models beside a
  calendar of use by day and four figures), **Session** (this session by
  agent, in columns) and **Models** (the record by model). `Esc` gives the
  session back exactly as it was.
- **Reads without colour.** A meter is `▰▱`, as the context meter is. A day
  is a cell whose level is always carried by its shape: with tones, a
  square in two sizes and four amber steps; without colour, a bar of four
  heights; in ASCII, a digit. A dot is a day with no use and a blank a day
  before the record began.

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
| A colour ramp alone for the calendar | A ramp says nothing without colour. (Amended: the calendar has four amber steps, and the level is also the cell's size, its height or its digit; see "The day cell") |
| SQLite, a worker thread, several accounts per provider | A few lines of JSON a day; one account per provider |
| A countdown ("resets in 2 h") | The screen has no timer, so it would be wrong a minute later. The row gives the time itself |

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

### The screen

`/usage` (and `/cost`) opens a screen on the alternate screen, as the pager
does. Frames: [`docs/design/usage.md`](../design/usage.md).

From 96 columns the Overview is two columns: the limits, this session and
the models at the left, the calendar and its figures at the right
([frame](../design/usage.md#overview)). Below 96 columns the same sections
stand in one column, in the order limits, activity, this session, by model,
and scroll ([frame](../design/usage.md#overview60)). A section with nothing to
show keeps its heading and says why in one row.

- **The tab row** is the first row: `Usage` bold, the tabs, the selected one
  bold behind an accent `❯` (the focus mark of every list here), the others
  dim; at the right, dim, the model and the sign-in. A faint rule under it.
- **The key line** is the last row, dim, as the pager's, and lists only the
  keys that act. When the body does not fit it says which rows are shown.
- **Keys.** `←` `→`, `Tab` and `Shift+Tab`, and `1` `2` `3` choose a tab.
  `↑ ↓ j k`, `PgUp PgDn`, `g G` and the wheel scroll. `Esc`, `q` and
  `Ctrl+C` go back. Nothing typed reaches the prompt.
- **Back to exactly where the operator was**: the transcript at its scroll
  position, the draft and its cursor, an open agent list or opened agent.
- **A view, with no timer.** The turn goes on behind the screen, and a
  response that arrives changes the numbers at the next frame. Opening,
  leaving, changing a tab and scrolling produce no engine event.
- **A box wins.** When the harness needs the operator while the screen is
  open, the screen closes and the box is shown.
- **Short and narrow.** The tab row and the key line stay and the rows
  between them scroll. Under 80 columns a meter has 12 cells, the figures
  stand two by two and a table drops its least needed column; a number, a
  reset time and a day are never cut.
- **Without a terminal** (`--prompt`, a pipe) `/usage` prints the Session
  tab's rows as plain text.
- **A tab that has nothing to show yet is not listed.** The screen ships
  with the Session tab alone ([#961](https://github.com/writfold-dev/writfold/issues/961));
  the record adds Overview and Models, and Overview is then the tab the
  screen opens on.

### Overview: the limits

The first section. With an API key:

```text
  Limits                             as OpenAI stated them with request 18 of main · 22 Dec 14:02
  requests  ▰▱▱▱▱▱▱▱▱▱▱▱▱▱▱▱▱▱▱▱▱▱▱▱   6% used   9,412 of 10,000 left   resets 1s later
  tokens    ▰▰▰▰▰▰▰▰▰▰▰▰▰▰▱▱▱▱▱▱▱▱▱▱  58% used   840k of 2M left        resets 6m0s later
```

On a plan whose responses state nothing, which is what the documentation
promises:

```text
  Limits                                                                OpenAI · Using ChatGPT plan
  No response in this session stated a limit or a reset time, so none is drawn.
  Your plan's use, and the limit you set for this app: https://chatgpt.com/settings/usage
```

The rules:

- **The heading row** names, at the right, who stated the limits and with
  which request, and the time it arrived. Before the first request of a
  session it shows the newest statement in the record, with `in an earlier
  session`. With none, the section says in one sentence that none was
  stated and where the numbers are. The section never disappears: an empty
  one that says why is better than a screen that changes shape.
- **A window's row** is labelled by the length the provider stated
  (`5 hours`, `7 days`), else by the provider's own name for it (`requests`,
  `tokens`, `primary`). The harness never names a window "weekly" on its
  own.
- **What a row holds**, each part only if stated: the meter, then the share
  bold (`62% used`), what is left of what (`840k of 2M left`), then the
  reset. A share is shown when the provider gave one, or gave both a limit
  and what is left; nothing else produces a percentage.
- **A reset** is a time when the provider gave one (`resets 22 Dec 17:40`,
  in the operator's time zone, as `/resume` writes dates), and the
  provider's own length when it gave a length (`resets 6m0s later`, later
  than the time on the heading row). There is no countdown: the screen has
  no timer, and a count of minutes would be wrong while it stood.
- **A statement that has ended is not drawn.** When the screen is painted
  after a window's stated reset time, the row reads `5 hours   stated 21
  Dec 22:10 · that window ended 22 Dec 03:10`, with no meter and no share.
- **The meter** has 24 cells, 12 under 80 columns. No cell is lit at 0, all
  only at 100% or more, and anything between lights at least one and at
  most all but one, so the meter never says "empty" or "full" unless the
  number does. It is amber on faint, as the context meter is. Colour marks
  no threshold.
- **A reached limit** is one row in the failure tone with the request and
  the provider's words; if that failure stated a time, the row ends with
  it.
- **The page row** stays on a plan whatever was stated, because the limit
  the user set for this app is seen and changed only there.

### Overview: the calendar

The second section, and under it four figures.

- **A cell is a day**, in the operator's time zone. A column is a week,
  Monday first, the newest at the right. A column is two cells wide, so a
  day is about as wide as it is tall.
- **As many weeks as fit, 52 at most**: 43 at 100 columns, 26 at 60. A
  record younger than that starts at its own first week, at the left, so a
  new user's days grow from the left edge and no field of blanks stands
  before them. The heading row says the span.
- **What is counted** is the input and output tokens the provider reported
  for the responses that arrived that day, for every agent of every session
  on this machine. A response without a usage report adds to `not counted`
  on the Models tab and to no cell.
- **The level** is the quarter of the busiest day in view that the day
  reached. A day with any use is never a dot, and the busiest day is always
  the top level. The legend states the four bounds in tokens, so a cell can
  be read as a number.
- **Three kinds of empty.** A dot is a day with a record and no use. A
  blank before the record's first day is a day the harness knows nothing
  about, and the legend row says when the record began. A blank after today
  is the future.
- **The four figures** under it are counts over the span: the tokens, the
  requests, the days with use out of the days recorded, and the busiest day
  with its date. Each is a bold number over a dim label. None is a rate, an
  average or a forecast.
- **On the first day** there is one lit cell in one column, the legend says
  `the record began today`, and the figures are that day's. See
  [the frame](../design/usage.md#overviewfirst).
- **With the record off** (`[usage] record = false`) or unwritable, the
  section says so in one sentence, with the reason.

### The day cell

The level of a day is never said by colour alone. The view draws it in the
richest way the terminal has, and each way carries the level by shape:

| The terminal draws | A day's four levels | None | How the level is read |
|---|---|---|---|
| 24-bit or 256 colours | `▪ ▪ ■ ■` in four amber steps (`Heat1`, `Heat2`, `Heat3`, `Amber`) | `·` faint | The tone says the quarter; the size says light (the lower two) or heavy (the upper two) |
| 16 colours, or none (`NO_COLOR`) | `▁ ▃ ▅ ▇`, one tone | `·` | The height is the quarter |
| No UTF-8, or `WRITFOLD_ASCII=1` | `1 2 3 4` | `-` | The digit is the quarter |

Why not the first version's bars everywhere: in a grid, bars of four
heights read as seven little bar charts, one for each weekday, and not as a
calendar. Why not squares of one size with a ramp only: on a terminal
whose colours are mapped (256 steps, a theme, a light background) four
steps of one hue can fall together or even reverse, and then nothing would
say the level. With two sizes the reader always tells a light day from a
heavy one, and where the tones cannot be trusted at all (16 colours, none)
the view falls back to heights. This is the rule markdown follows for
bold: where the attribute cannot be drawn, the mark is the sign.

The three tones are added to the palette
([`palette.md`](../design/palette.md)) as a sequential ramp of one hue
whose top step is the existing `Amber`. They are used for a day cell and
nowhere else.

### Session

What this session used, from what the harness holds today
([frame](../design/usage.md#session)):

- **Context**: main's model and window; a meter with the share used, the
  tokens held and where a cut is due.
- **This session**: a table, one row for each agent that made a request:
  `requests` (`18`, or `7 of 20` with a budget), `tokens in`, `of them
  cached`, `tokens out`, each number right-aligned in its column. A count
  the provider did not report is blank and the row says `not reported`. The
  last row, under a faint rule, is `reported`: the sums of what was
  reported. A sum is something the harness counted from the provider's
  figures, and the label says which.
- **Sign-in**: the provider and the sign-in, and on a plan the page.

### Models

The whole record by model ([frame](../design/usage.md#models)): each
model's share of the tokens as a meter and a percentage, then its tokens,
requests, days with use, and tokens in, cached and out. The share is of
counts the harness summed, and the heading says so; it is not a limit.
Under the table, `The record`: the requests whose usage was not reported,
where the record is kept and what it holds, when it began and how to turn
it off.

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
  turn's tokens. The Session tab shows the session's and the Overview the
  account's and the machine's. The same counts feed all three; none
  estimates.
- The session has the full screen by default
  ([#873](https://github.com/writfold-dev/writfold/issues/873)), and the
  pager and an opened agent already take the alternate screen. `/usage` is
  the third such view and the first with tabs. It is one more owner of the
  keys, which the first version of this RFC declined to add; the owner
  asked for it, and a calendar, a table by agent and a table by model do
  not fit a block of twelve rows.

### What an existing setup can notice

`/usage` opens a screen and prints no block. A directory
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
  every request are the same with and without `/usage`, any key pressed on
  its screen, and the record.
- **The screen's keys return no action** (`usage::key`). The reducer for
  the tab and the scroll position has no way to reach an agent, by type, as
  the pager's.
- **Scrolling loses no row** (`usage::window`). For any body and any height
  from 6, the rows shown over a full scroll are the body, in order, once.

- **Tested and unproved:** the readers against recorded headers and
  streams; the journal codec; the record's file IO; golden frames of every
  tab at 100 and 60 columns, without colour and in ASCII.
- **Referent:** every number names its source on the heading row of the Limits section. A day's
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
resumed or replayed session shows the same limits.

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
- **A cut line** (a crash in the middle of a write) is skipped and counted;
  the next writer starts a line of its own first. A writer that looks while
  another is writing may take that for a cut and leave an empty line, which
  is passed over.
- **A month's file appears whole**, header included (written aside, then
  linked into place), so no session writes above the header.
- **Folding.** A month older than the previous one is rewritten once to one
  line per day and model (the sums, and the last `stated`), through a
  temporary file and a rename.
- **Off.** `[usage] record = false` in either harness file. A project file
  can turn it off and cannot turn it on.
- **Deleting it** loses the calendar and the Models tab, and nothing else.

`/usage` reads the months it needs when the screen opens, once, off the
screen's thread: at most thirteen files for a year of weeks, and every
file for the Models tab, which is small because old months are folded. The
Session tab is drawn at once and the other tabs when the read ends.

The record does not wait for the seam of limits: a line's `stated` key is
simply absent until [#880](https://github.com/writfold-dev/writfold/issues/880)
lands. The record should begin early, because the calendar can only show
the days since it began.

### Glyphs and tones

`▪ ■` and `▁ ▃ ▅ ▇` are added to `glyph.rs`, each one cell wide with a
one-cell fallback (`o #` and `1 2 3 4`), and to the glyph table and the
ASCII list of the [final-design RFC](2026-12-18-harness-final-design.md)
when they are built. In ASCII the calendar writes its digits itself; the
fallbacks exist so that every glyph the view can emit has one. `█` is not
used: it is the cursor, and its fallback is `_`.

Three tones are added: `Heat1` `#6E5440`, `Heat2` `#A07653` and `Heat3`
`#C99A6E`, under the existing `Amber` `#E8B98A`, which is the top step
("the meter's filled cells"). One hue, four even steps of lightness on the
dark ground. In 256 colours each is the nearest step; in 16 colours the
view does not use them and draws heights. Idle meter cells stay faint and
the dot is faint.

## Compatibility and reversibility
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
- **A block in the transcript and `/usage map` in the pager**, the first
  version of this RFC, which rejected a screen with tabs as one more owner
  of the keys. Reversed on 22 December 2026 at the owner's request: the
  block could hold one row of days and no table, and the map was a second
  command to find.
- **Three tabs that each fit 24 rows**, with the Overview holding only the
  limits and the calendar. Drawn and not chosen: the owner preferred the two
  columns, which show everything at once. What it cost stays true and is
  answered by the other tabs: a selection drags across both columns, and the
  numbers in full columns are on Session and Models.
- **One page, one column, scrolled.** The same forty rows at every width.
  A page that must be scrolled is a page half seen, and it mixes figures
  about the account, the machine and the session in one run.
- **A range key** (`r` for 7 days, 30 days, all), as Claude Code has. Left
  out of the first build: the calendar shows what fits, and the Models tab
  the whole record. It is one more key and one more state to draw; it can
  be added without changing a frame.
- **Streaks, a peak hour and a comparison in words.** They are counts the
  harness could make, and they are decoration: none is acted on. Four
  figures are kept.
- **Do nothing.** The link stays the only answer on a plan.

## Evidence and tests

Recorded header sets for an API key (present, partly present, absent,
malformed) and whatever #879 records for a plan; the property tests above;
golden frames for every frame of `docs/design/src/usage.txt`;
`apps/writfold-agent/tests/slash.py` extended; the sentinel test of #850
extended to the record file (no key, token, path or session id in it); a
test that two processes appending at once leave only whole lines.

## Rollout

Each step is safe alone, and the first three need no account and no new
fact about the provider. The screen (#961) ships in v0.6.0-dev.88 and the rest in v0.6.0-dev.90; the order of work
is in [#922](https://github.com/writfold-dev/writfold/issues/922).

1. [#961](https://github.com/writfold-dev/writfold/issues/961): the
   screen (tab row, keys, scrolling, `Esc` back) and its Session tab, from
   what the harness holds today.
2. [#883](https://github.com/writfold-dev/writfold/issues/883): the
   record of use. As early as it can be: the calendar shows only the days
   since it began.
3. [#884](https://github.com/writfold-dev/writfold/issues/884): the
   calendar and the four figures (Overview), the Models tab, the day cell's
   three drawings and the three tones.
4. [#880](https://github.com/writfold-dev/writfold/issues/880): the
   seam, the API-key reader, the event and the journal line.
5. [#881](https://github.com/writfold-dev/writfold/issues/881): the
   Limits section of the Overview.
6. [#879](https://github.com/writfold-dev/writfold/issues/879): find
   out what a plan's responses state, and record a fixture. It needs the
   owner's account.
7. [#882](https://github.com/writfold-dev/writfold/issues/882): the
   plan's reader, from what step 6 found.
8. [#885](https://github.com/writfold-dev/writfold/issues/885): the
   status box field.

## Unresolved questions

None blocks acceptance. Each has a default the owner can change.

1. **The undocumented endpoint (owner).** Default: never called. If step 1
   finds that a plan's responses state nothing, the meter rows on a plan
   exist only by calling `wham/usage`, against the provider's written
   instruction.
2. **The record is on by default.** It holds numbers and model names only.
   The other choice is off until `[usage] record = true`.
3. **The scale of the calendar** is the busiest day in view. The other
   choice is fixed bounds.
4. **The 90% field in the status box.** The other choices are no field, or
   the field at any share.
5. **The span** is what fits, 52 weeks at most: 43 at 100 columns. A year
   needs 114 columns.
6. **Squares or bars with colour.** The calendar draws squares in two sizes
   and four tones where tones exist. The other choice is the bars of four
   heights everywhere, which need no new tone and read as bar charts.

## Decision log

- 2026-12-22: drafted after the owner asked for oh my pi's `/usage` in
  Writfold's design language. Accepted under the owner's accept-by-default
  rule and blanket approval; the owner reviews, amends or rejects
  afterwards.
- 2026-12-22, later: amended after the owner used the harness and asked
  for a full screen with the heatmap, as Claude Code has. `/usage` is a
  screen with three tabs; the block and `/usage map` are gone; the
  calendar's level has tones as well as a shape, and three tones are added
  to the palette. Kept: only what a provider stated or the harness
  counted, no undocumented endpoint, times and not countdowns, and empty
  states that say why they are empty. Two directions were drawn.
- 2026-12-22, later still: the owner chose the direction first set aside,
  one page in two columns, as the Overview from 96 columns. The tab row
  stays.
- 2026-12-22, built (#883): the record. A project file that says `record =
  true` refuses the start, as a widening effect does. A response the stream
  never finished (an interrupt, a dropped connection) adds no line, since the
  provider states no counts for it. The reader of the record is built and
  tested; the screen calls it from #884.
- 2026-12-22, built (#884, with a part of #881): the Overview, its Limits
  section saying what is true without a reader (no meter, no number), the
  calendar and the Models tab. From 96 columns the calendar has the width
  left of a 39-cell column, so it shows 25 weeks at 100 columns and more on
  a wider terminal, 52 at most. The terminal's drawing is told to the view
  as its own type, not through markdown's `Draw`. The record is read once
  when the screen opens, on a thread of its own.
- 2026-12-22: this RFC narrows one sentence of the
  [daily commands RFC](2026-12-22-daily-commands.md): `/usage` still
  computes no quota and infers no reset time, and now shows a limit and a
  reset time that a response stated.
- 2026-12-23: amended by
  [what is left on a ChatGPT plan](2026-12-23-what-is-left-on-a-plan.md).
  The owner, on v0.6.0-dev.88: the screen shows much and not the number
  used most, what is left and when it resets. What is left is now the
  first section; rows say `left`; a stated week is `weekly`; Codex's
  app-server is asked when present. OpenAI's pages were read again and say
  what they said: no limit is stated on our route, and ChatGPT's backend
  is not ours to call.
