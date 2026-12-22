---
rfc: "2026-12-22-daily-commands"
title: "The composer's commands for daily work: one list, and what each command shows"
status: accepted
implementation: partial
authors: [Fable]
created: 2026-12-22
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/847"
milestone: "v0.6.0-dev.84"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The composer's commands for daily work

The owner tried v0.6.0-dev.82 on 22 December 2026 and asked whether `/skills`,
`/usage` and `/tree` exist. They do not. The composer has five commands
(`/login`, `/logout`, `/status`, `/approvals`, `/approvals revoke N`) in
`crates/writfold-harness-view/src/slash.rs`. This RFC says which commands the
harness has, what each shows, and the one list they share.

Three companions decide the parts that are more than a view:
[sessions](2026-12-22-sessions-in-daily-use.md) (`/resume`, `/new`, `/tree`,
`/compact`), [committing](2026-12-22-commit-from-the-session.md) and
[project instructions](2026-12-22-project-instructions.md). The frames are in
[`docs/design/commands.md`](../design/commands.md).

## Summary

- Sixteen commands, in one fixed order. Eight only show something; they come
  first. A command that changes the session is never where the focus starts.
- One list under the prompt serves the command menu, `/skills`, `/agents`,
  `/model`, `/resume` and `/tree`. There is no screen per command. What does
  not fit a list prints as a notice block, or opens in the pager when it is
  long.
- A command is the operator's. No model sees one or can call one, and a
  command that shows something sends nothing to a model and records nothing
  for an agent.
- No custom commands, no prompt templates, no shell line, no `/init`.

Nothing changes for a prompt that is not a command, except that a first word
with a second `/` in it (a path) is now a prompt.

## Motivation

A person working in the harness all day needs to answer a few questions
without leaving it or spending a request: what can I type here, which model is
this and whose allowance does it spend, how full is the context, what did the
session change, which skills exist, what does the KB say. Today the answers
are in `--help`, in `.writfold/`, in another terminal, or nowhere.

An issue each would not do. Every one of these adds a word the release notes
must name, and without a shared shape each would bring its own screen and
keys. The design reference has 31 screens already.

## Prior art

Read from published documentation on 22 December 2026: Claude Code's commands
reference (`code.claude.com/docs/en/commands`), pi's README
(`@earendil-works/pi-coding-agent` 0.83.0), opencode's TUI, commands and rules
pages (`opencode.ai/docs`), and the slash-command reference OpenAI publishes
for Codex in the ChatGPT app. Their source was not read.

| Taken | From |
|---|---|
| A menu that opens on `/` and filters as you type | Claude Code, pi, opencode |
| `/help`, `/status`, `/usage`, `/compact`, `/model` with an effort, `/diff`, `/skills` as a list, `/resume` as a picker | Claude Code |
| Views that run while the model is answering; commands that change the session wait | Claude Code |
| `/tree`: one session file, a tree by parent, continue from any point | pi |
| `/new` as the name for starting over | pi, opencode |
| The session list scoped to the working directory | pi, opencode |
| The model list as the account's own data | opencode, and OpenAI's catalogue for plan sign-ins |
| `/status` naming context use and limits as the provider states them | Codex |

| Rejected | Why |
|---|---|
| Custom commands and prompt templates from files (pi `prompts/`, opencode `commands/`, a skill run as `/name`) | A project file that defines a command types for the operator. `slash.rs` is a closed enum on purpose. A project gives text through a skill, which is declared, pinned and has a digest |
| A shell line (`!` in opencode and Claude Code) or a `/run` | A second way to an effect, beside the judged one. The operator has a shell |
| `/init` | A canned prompt that writes the very file the [instructions RFC](2026-12-22-project-instructions.md) loads. Ask for it in words |
| `/undo`, `/redo` and code restore on rewind | The harness never rewinds the checkout ([session authority](2026-12-16-session-authority.md)) |
| `/export`, `/copy`, `/share` | The terminal selects, the pager shows all, and a shared transcript is a network effect with a data policy of its own |
| `/context` as a grid, `/stats` | `/usage` gives the numbers |
| `/theme`, `/config`, `/settings`, `/statusline`, `/keybindings`, `/hotkeys` | Customisation is [#480](https://github.com/writfold-dev/writfold/issues/480), deferred. `/help` lists the keys |
| `/memory` | The KB is the memory; `AGENTS.md` is a file |
| `/permissions` | `/approvals` and the two harness files |
| `/btw`, `/fork` to a background session, `/tasks` | No background sessions |
| `/mcp`, `/plugin` | No plugin runtime |
| Fuzzy matching | A prefix is predictable |
| `/rename`, a session title | The list shows the first prompt; a title is one more stored thing |
| The mouse in a list | Mouse reporting is on only while agent rows show |

## Behaviour

### The list

One component, a pure reducer in `crates/writfold-harness-view`. It is what
`slash::Menu` is today, grown to hold any rows.

```text
  sessions of this work tree · enter resumes · esc closes
❯ 7f3a9c   21 Dec 14:02   14 prompts   Restore the 5 ms default in src/config.rs    settled
  c41d07   21 Dec 09:40    3 prompts   Why does the loader fall back to 50?         1 uncertain call
  9d2f31   21 Dec 14:20                open in another terminal
  … 12 older · type to filter
```

- **Where.** Under the prompt, where the menu is now. It is not a box: a box
  takes the prompt's place and asks for a decision.
- **Rows.** A header (what Enter does, the keys), at most eight rows, the
  focused one on the focus fill with `❯`, and a count line for the rest. A
  row has a label, a middle and a right cell.
- **The filter is the prompt.** The text after the command word filters the
  rows. There is no second text field.
- **Keys.** `↑` `↓` move, `PgUp` `PgDn` move a page, `Enter` picks, `Tab`
  completes the command word, `Esc` closes and keeps the text. Letters are
  text, so `j` and `k` do not move. The second status line names these keys
  while the list shows and at no other time.
- **Off rows.** A row that cannot be picked is dim and says why
  (`open in another terminal`, `defined twice: cannot be loaded`,
  `off: no OAuth client ID`). The first focus skips it. Enter on it says the
  reason and picks nothing.
- **Enter on a list nobody read changes nothing.** The focus starts on the
  first row that can be picked, and in the command list the commands that
  only show something come first. This is the box's rule (every permission
  box starts on No) for lists.
- **The rows are an input.** They are read once, when the list opens, and
  nothing is read again while it is open. The frame is a function of the
  rows, the prompt's text, the keys and the width. Focus is an identity (a
  session id, a skill id), never a row number.
- **Narrow.** The right cell goes first, then the middle is cut with `…`.
  The label is kept and no row wraps. ASCII maps `❯` to `>`.
- **Two steps.** A command may show a second list after a pick (`/model`: the
  model, then its effort). `Esc` goes back one step.

What is not a list prints as a notice block (`· title`, then dim rows), as
`/approvals` does. A block of more than 12 rows opens in the pager instead.

### The commands

In menu order. *Runs while busy* means while a turn runs or a request waits.

| Command | Kind | Shows or does | Runs while busy | Issue |
|---|---|---|---|---|
| `/help` | pager | the commands and the keys | yes | [#847](https://github.com/writfold-dev/writfold/issues/847) |
| `/status` | block | sign-in, model, session, run, policy, sandbox, instructions, standings | yes | [#850](https://github.com/writfold-dev/writfold/issues/850) |
| `/usage` | block | context, requests and tokens as the provider reported them | yes | [#850](https://github.com/writfold-dev/writfold/issues/850) |
| `/diff` | pager | the work tree against `HEAD` | yes | [#856](https://github.com/writfold-dev/writfold/issues/856) |
| `/skills` | list | declared skills; Enter loads one for main | yes | [#851](https://github.com/writfold-dev/writfold/issues/851) |
| `/agents` | list | declared agent profiles | yes | [#851](https://github.com/writfold-dev/writfold/issues/851) |
| `/kb WORDS` | block | one reading Core verb, for the operator | yes | [#857](https://github.com/writfold-dev/writfold/issues/857) |
| `/approvals` | block | built | yes | |
| `/model` | list | sets the model and its effort | yes; applies at the next request | [#848](https://github.com/writfold-dev/writfold/issues/848) |
| `/resume` | list | ends this session, opens an earlier one | no | [#849](https://github.com/writfold-dev/writfold/issues/849) |
| `/tree` | list | continues from before an earlier prompt | no | [#855](https://github.com/writfold-dev/writfold/issues/855) |
| `/compact` | act | cuts the context now | no | [#854](https://github.com/writfold-dev/writfold/issues/854) |
| `/new` | act | ends this session, starts a new one | no | [#849](https://github.com/writfold-dev/writfold/issues/849) |
| `/login`, `/logout` | box, act | built | yes | |
| `/quit` | act | leaves, as `Ctrl+D` does | yes | [#847](https://github.com/writfold-dev/writfold/issues/847) |

A command that cannot run while busy is refused in one line that names `esc`.
It is not queued: a `/new` that fired later would surprise. A command that is
not built is not listed.

Names the hand already knows are read and not listed: `/exit` for `/quit`,
`/clear` for `/new`, `/rewind` for `/tree`, `/cost` for `/usage`, `/sessions`
for `/resume`.

A first word is a command only when it is `/` followed by lowercase letters or
`-`. `/home/u/x.rs fails to build` is a prompt. An unknown command prints
`/nope is not a command · /help lists them` and is not sent.

### /help

The pager, with the version, each command and its line (the list's own rows),
and the keys of the prompt, the agent list, a box and the pager. The keys come
from the table the status hints use, so `/help` cannot name a key that no
reducer handles. No empty or error state: it reads nothing.

### /status

A notice block. One row per fact, and a fact the harness does not hold is left
out.

| Row | Source |
|---|---|
| signed in | the credential's mode: `Using ChatGPT plan` with the page where its use is seen and limited, `API key`, or `environment`. Never a key, a token or a part of one |
| model | the id and effort in use, the window from the provider's table |
| session | the id, new or resumed, the prompts sent, uncertain calls |
| run | the run, its step, the KB's path |
| policy | the pin, the count of guard rules and delivery modes |
| sandbox | what contains a command here (as the last line of a `run` result says) and the tool roots accepted |
| instructions | the files loaded at start |
| standing | the mode and each effect's standing in it |

Empty: a session with no sign-in says `not signed in · /login`. Narrow: rows
wrap by word under the second column; the labels are never cut.

### /usage

(Amended 22 December 2026: `/usage` opens a screen of its own and prints
no block; see the [usage limits RFC](2026-12-22-usage-limits-and-activity.md),
"The screen", and [#961](https://github.com/writfold-dev/writfold/issues/961).
What follows is what is built until then.)

A notice block. Every number is one the provider reported, and each row says
so by its absence when there is none.

```text
· usage · as the provider reported it
  context    41.2k of 1.05M tokens · 4% · a cut is due at 120k
  main       18 requests · 212.4k in, 180.1k of them cached · 9.8k out
  reviewer   7 of 20 requests · 31.0k in · 2.2k out
  tester     2 of 20 requests · not reported
  plan       Using ChatGPT plan · usage and limits: https://chatgpt.com/settings/usage
```

- **Context** is the size the last response reported, over the model's window
  from the provider's table. A model the table does not know shows tokens
  and `window not known for this model`, with no percentage.
- **An agent's row** sums the input, cached and output tokens of its
  responses, and counts its requests from the journal's `released` lines,
  for a child against its budget.
- **The plan row**, with a ChatGPT sign-in, reads `Using ChatGPT plan` and
  names the page where OpenAI shows and limits that use. When a request of
  this session was refused for the plan's limit, it says which request and
  repeats the provider's words. The harness computes no quota and never
  infers when a limit resets; a time is shown only if a response stated it.
  With an API key there is no plan row.
- **No money**, in either mode: the harness holds no prices.
- Before the first request: `no request yet this session`.
- Narrow: an agent row drops the cached count, then cuts the agent's name. A
  number is never cut.
- Planned: the limits a response stated, as rows with a meter, and a record
  of use by day (`/usage map`), in the
  [usage limits RFC](2026-12-22-usage-limits-and-activity.md). The rule
  above holds there: nothing is computed, and a reset time is shown only
  when a response stated it.

`Using ChatGPT plan` is also a field of the status box, after the model, while
requests use the plan: OpenAI's guidance for that sign-in asks for those words
near the composer. It is dropped after the mode and before the model is cut
([#560](https://github.com/writfold-dev/writfold/issues/560)).

### /skills and /agents

`/skills` lists Core's definition table as pinned at session start: the id,
the declaring file, the ends of the instruction digest, and `loaded` when
the main agent holds it (a rewind forgets it, so it can be loaded again). `Ctrl+O` reads the instruction text in the pager and
loads nothing. `Enter` loads the skill for the main agent through the
`skill-load` site, exactly as the host's own load for a prerequisite does: one
ledger line with the digest, a host block `◆ Skill(ID) · loaded by you`, and
the text rides the main agent's next request. The
[direction RFC](2026-12-18-harness-direction.md) already names the operator
among those who may ask for a skill.

`/agents` lists the declared profiles with their tools, fuel, tree and what
they may ask for. `Ctrl+O` reads the file. Enter does nothing: the model
spawns. Running children are the agent rows, not this list.

Empty: `no skill is declared · they live in .writfold/skills/ of the KB or the
repository`; `no agent profile is declared · a spawn without one only reads`.
Error: a skill defined twice, or whose file does not parse, is an off row.
Narrow: the digest goes first, then the path is cut from the left, keeping
the file name.

### /model

- On a ChatGPT plan the rows are the account's own catalogue: one
  `GET /v1/models` when the list opens, the entries whose `visibility` is
  `list`, kept for the session. Nothing of the session is sent with it. This
  is the one list that asks the network, because only the account knows what
  a plan offers.
- With an API key the rows are the provider's own table, then the ids under
  `[model] ids` in the operator's `~/.config/writfold/harness.toml`, then the
  id in use. No request is made.
- A row says `in use`, the window (or `window not known`) and the effort.
  Enter on a model that takes an effort shows its efforts as a second list.
  `/model ID` and `/model ID EFFORT` set any id without the list.
- The choice is an operator event, journaled with the id and effort. It
  applies from the next request, and a resumed session keeps it.
- The default for new sessions is `[model]` in the operator's own file. A
  project file that names a model is refused at session start: a repository
  does not choose what the operator is billed for.
- Error: a catalogue that cannot be read says why in the header and lists the
  id in use. A model the provider refuses fails the next request in the
  provider's words; the choice stands until the operator makes another.

### /diff

The pager, with what differs between the work tree and `HEAD`: a first row
that counts it, each changed file as the edit block draws rows, and the
untracked files. The host reads Git as the operator with the external diff and
`textconv` programs, the file-system monitor and hooks all off, because
`.gitattributes` in the work tree can select such a program. At most 2,000
rows, the rest counted. Nothing reaches a model and nothing counts as a read.
Empty: `the work tree matches HEAD 4f2a91c`. Error: `no Git repository here`,
or Git's first line.

A diff against the tree as it was at session start needs a snapshot the
session does not take yet. It is not in this RFC.

### /kb

`/kb find timeout default`, `/kb runs --open`, `/kb gate status`: one reading
Core verb, in process, against the session's KB and run. Short output prints
as a block, long output opens in the pager. A verb that writes is refused in
one line with the shell command to run instead; which verbs read is the test
the harness already applies when attempts do not reconcile.

It is the operator's look and not the agent's. Nothing enters a request and no
ledger line is written, so `/kb find` never meets a rule that requires the
agent to have looked.

### What an existing setup can notice

The menu is longer and ordered. A prompt whose first word is a path is sent.
`/status` prints a block where it printed a line. The status box can hold
`Using ChatGPT plan`. `[model]` is read from the operator's harness file and
refused in a project's.

## Proof obligations

None: no decision logic changes in this RFC. The commands here show, or set
an operator's choice that no site reads.

- **Tested and unproved:** the list reducer and every block, with golden
  frames at 100 and 60 columns and in ASCII
  ([#557](https://github.com/writfold-dev/writfold/issues/557)); reading
  usage from recorded streams; the Git invocation of `/diff` against a
  repository whose attributes name a program; the model precedence and the
  refusal of a project's `[model]`.
- **Noninterference** (property test, as for the agent picker): for any tape
  of engine events, the engine's commands and the bytes of every request are
  the same with and without `/help`, `/status`, `/usage`, `/diff`, `/kb`,
  `/agents` and browsing `/skills` or `/model`.
- **Referent:** `/usage` prints the provider's numbers and says so; `/status`
  prints facts of this session; a list row's off reason is the refusal the
  action would give.
- **Site:** none. `/skills` Enter goes through the existing `skill-load`
  site and the proved skill-load witness
  ([RFC](2026-12-19-skill-load-witness.md)); a test pins that it writes the
  ledger line a host load writes.

The commands that decide something state their laws in the companions:
`/resume`, `/new`, `/tree` and `/compact` in the
[sessions RFC](2026-12-22-sessions-in-daily-use.md).

## Design

`slash::Command` gains the variants; `slash::Menu` becomes `list::List` with
rows as data, and the rewind list and the `/login` choices become users of it.
A view command produces no engine event. `/model` and an operator's skill
load are events like `Mode`, journaled before they are applied. Usage keeps
the three counts per response in the journal, so a replay prints the same
block.

## Compatibility and reversibility

No file format changes. Journals gain two event kinds (a model choice, an
operator's skill load) and richer usage lines; nothing is owed to earlier
development journals. Each command is one variant and one view: removing one
removes its row.

## Alternatives

- **A screen per command** (Claude Code's dialogs with tabs). Rejected: each
  is a new owner of the keys, with its own golden frames, for rows that a
  list shows as well.
- **Everything through the model** ("ask it what skills exist"). Rejected: it
  spends a request to print what the host holds, and the answer is the
  model's words, not the table.
- **Commands as data a project can add.** Rejected above.
- **Do nothing.** The harness stays usable only beside a second terminal.

## Evidence and tests

Golden frames for every frame of `docs/design/src/commands.txt`;
`apps/writfold-agent/tests/slash.py` extended for each command; the
noninterference property test; recorded-stream tests for usage; a sentinel
test that no secret is in `/status` or `/usage`.

## Rollout

1. v0.6.0-dev.84: the list and `/help`
   ([#847](https://github.com/writfold-dev/writfold/issues/847)), `/model`
   ([#848](https://github.com/writfold-dev/writfold/issues/848)), `/status`
   and `/usage`
   ([#850](https://github.com/writfold-dev/writfold/issues/850)), `/skills`
   and `/agents`
   ([#851](https://github.com/writfold-dev/writfold/issues/851)), and the
   status box's branch, `ctx` and plan fields
   ([#560](https://github.com/writfold-dev/writfold/issues/560)).
2. v0.6.0-dev.85: `/diff`
   ([#856](https://github.com/writfold-dev/writfold/issues/856)) and `/kb`
   ([#857](https://github.com/writfold-dev/writfold/issues/857)).

Each is safe alone once the list is in.

## Unresolved questions

None blocks the work. For the owner, each with the default taken:

1. **No `/init` and no shell line.** Default: neither.
2. **`/model` is for the session; the default is a file.** Claude Code saves
   the pick as the default. Default here: the operator's file, so a pick made
   for one task does not follow into the next repository.
3. **`/kb` is the operator's only.** Default: its output never reaches the
   model. The other choice (as a shell line does elsewhere) would make the
   operator's look count as the agent's.
4. **`/usage` shows no money.** Default: none, in either mode.

## Decision log

- 2026-12-22: drafted after the owner asked which commands exist. Accepted
  under the owner's accept-by-default rule and blanket approval; the owner
  reviews, amends or rejects afterwards.
- 2026-12-22: on a ChatGPT plan `/model` reads the account's catalogue, and
  `/usage` names OpenAI's usage page and infers no reset time, after the
  sign-in route of the [login RFC](2026-12-19-harness-login.md) landed the
  same day.
- 2026-12-22: the [usage limits RFC](2026-12-22-usage-limits-and-activity.md)
  adds to `/usage` the limits a response stated and a record of use by day,
  and the [reports RFC](2026-12-22-agent-reports.md) adds `/reports`. The
  command table here gains them when they are built.
