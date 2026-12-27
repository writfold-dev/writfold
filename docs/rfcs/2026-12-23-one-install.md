---
rfc: "2026-12-23-one-install"
title: "One install: a command with no flags, a plan in one glance, one list of optional things, one next step"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-23
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/1150"
milestone: "v0.6.0-dev.93.2"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One install

## Summary

`curl -fsSL https://writfold.dev/install.sh | sh`, with no flags, installs
Writfold: `writfold`, the command a person types, and `writfold-agent`, the
coding agent it starts. The script prints a short plan before its first
request, checks every file before any is placed, and ends with one next step:
go to a project, type `writfold`, then `/login`.

It asks one thing, on a terminal, after Writfold is installed: a list of
optional things (the Claude Code plugin, the crawler, a `PATH` line), each
unticked. The list is drawn by the agent the script has just checked and
installed. The script reads no key, sets no terminal mode, and does every
write itself.

The guarantees stay: nothing is installed unless every file verified, an
atomic rename, no sudo, no startup file edited unless a person ticks the row
that shows the line, a cut download runs nothing, and `--dry-run` lists every
path. Core still installs alone, with `--core`. The frames are in
[`docs/design/install.md`](../design/install.md).

## Motivation

The owner, on 23 December 2026: why the `--agent` stuff, why the
`writfold-agent --help` stuff; it should be one regular install that lists
what it will install and asks about optional things in a nicer way.

What a person meets today, from the script as published for v0.6.0-dev.89:

- The command with no flags installs Core only. The README says "The
  installer provides Core, not the native terminal". What the person came
  for needs `-s -- --agent`.
- The run ends with "To also install the writfold-agent harness, re-run with
  --agent", or with "To start the harness, run: writfold-agent --help". The
  command to type is `writfold`.
- The plan is 20 to 32 rows: every address twice, checksums of 64
  characters, the temporary folder, the rename. All of it is true. What is
  installed, how large and where is not in one place.
- Two questions on a terminal: "Proceed with the download and install?
  [Y/n]" and "Run these two commands now? [y/N]".
- Three names (`writfold`, `writfold-agent`, `writfold-crawl`) before the
  first session. The agent's own help is headed "Writfold native terminal
  (development)" and its messages say ``run `writfold-agent login` ``.

## Prior art

Read on 23 December 2026 from each project's published installer or README.
Ideas only; no code was copied and nothing fetched was run.

| Project | What it asks | Who draws it | `PATH` |
|---|---|---|---|
| uv | nothing | the script prints | edits startup files unless told not to; says how to get it now |
| bun | nothing | `curl`'s own bar | edits a startup file; ends with "To get started, run" |
| deno | the shell setup, after the install, only when output is a terminal | the installed binary, with `/dev/tty` as its input | through that setup |
| rustup | proceed, customise or cancel | the downloaded binary; the script fetches it and connects `/dev/tty`; `-y` or an error without a terminal | edits startup files |
| Homebrew | RETURN to continue, after "This script will install:" | bash; one key read in raw mode | prints "Next steps" |
| clack (the `create-*` tools) | a sequence of prompts | Node | none |
| gum | whatever the script asks | a binary a script calls: `choose` prints the selection, `confirm` answers by exit code | none |

Taken: no question before the install (uv, bun, deno). The list of what will
be installed before anything happens (Homebrew). The question after the
install, drawn by the installed binary on `/dev/tty` (deno, rustup). The
selection on standard output, with the script as the one that acts (gum). An
answered question that leaves a line of record (clack). One next step as the
last line (bun, Homebrew).

Not taken: editing a startup file by default; a wizard of several questions;
a spinner, a mascot or a banner.

## Decisions

### The parts and their names

| On disk | In words | Typed by a person |
|---|---|---|
| `writfold` | the command; Core: the project memory (`writfold kb`) and the hooks for Claude Code | yes |
| `writfold-agent` | the coding agent that `writfold` starts | no |
| `writfold-crawl` | the crawler: fetches pages into a snapshot store a KB can cite | only by those who crawl |

A person sees the two file names once, in the plan, because the plan names
every path. After that there is one name. The agent stays its own file: Core
is network-free and installs alone, and both are fixed above this RFC.

### The regular install

No flags installs `writfold` and `writfold-agent` as one step. The person
came for a coding agent, and `writfold` without the agent prints a help
page. The cost is 16.3 MiB.

The crawler is not part of it. It is a tool for people who build snapshot
stores, it links an HTTP client, and the default footprint stays the two
files a session needs. It is a row of the list and a flag.

### Core alone

`--core` (or `WRITFOLD_CORE=1`) installs `writfold` alone. Someone who wants
the project memory and the hooks under Claude Code types one command:

```sh
curl -fsSL https://writfold.dev/install.sh | sh -s -- --core --plugin
```

Core works without the agent, as it does today. Plain `writfold` then says
that this is Core alone and how to add the agent.

### Old commands

No backward compatibility is owed, and an old command should still not fail
in someone's face. `--agent` and `WRITFOLD_AGENT=1` are taken and change
nothing: one dim row says the word is no longer needed. `--agent` with
`--core` is refused before anything is touched. `--crawl`, `--plugin`,
`--no-plugin`, `--dry-run`, `--version V` and `--prefix DIR` mean what they
meant. `--yes` means "ask nothing".

### What is asked, and when

Nothing is asked before the install. Typing the command is the yes: the plan
is on the screen first, the two files go into a folder the person owns,
Ctrl+C leaves nothing, and `--uninstall` removes them. uv, bun and deno ask
nothing here either.

One list is shown after the install, on a fresh install, on a terminal:

| Row | Offered when | Ticked, it |
|---|---|---|
| Claude Code plugin | `claude` is on `PATH` | runs the two `claude plugin` commands; Claude Code writes under its own folder |
| The crawler | always | installs `writfold-crawl`, checked as the other files were |
| PATH | the folder is not on `PATH` and the shell is bash or zsh | appends one line, shown, to the shell's startup file |

Every row starts unticked. Enter with nothing ticked adds nothing, and so
does Esc. The row in focus shows exactly what it would run and write. The
list comes after the install for two reasons: a question nobody answers then
leaves a working Writfold, and by then there is a binary that can draw it.

An update asks nothing. It keeps no record of earlier answers, because it
needs none: it updates the Writfold files that are there and offers nothing.
A flag adds a thing later.

### Who draws the list

`curl | sh` gives the script as standard input, so a question must be read
from `/dev/tty`. A list with checkboxes needs single keys, a redraw in place
and a terminal that is given back on every way out. Three ways to get it:

| | POSIX `sh` draws | The binary draws (chosen) | A typed line in `sh` (`1 3`, Enter) |
|---|---|---|---|
| Before any download, and for Core alone | yes | no: after the agent is installed, and not with `--core` | yes |
| Terminal mode | `stty -icanon -echo`, saved, restored by traps; a kill of `sh` leaves the terminal without echo | the agent's raw mode, restored on a panic and on signals, which a test holds; the script sets none | none |
| Keys | bytes read with `dd`; an arrow is three bytes, so Esc alone needs a timed read; this differs between dash, BusyBox and bash | the agent's key reader | Enter |
| Layout | cursor moves by hand; wrapping and cell widths by hand too, and in dash `${#s}` counts bytes | the view's layout, glyph map, 60-column rule and `NO_COLOR` | none |
| Tests | a pty with sleeps, for each shell | golden frames, a property test of the reducer, one PTY script | text in, text out |
| In the script a person reviews (estimates) | about 150 lines of terminal code | about 15 lines: build the rows, call, read the ids | about 25 lines |
| Look | close to the frames, by a second implementation kept equal by hand | the operator's box itself | a prompt line, not a list |
| Coupling | none | the script of a release calls the agent of that release | none |
| Trust added | none | none: the script already runs the checked file with `--version` | none |

**The binary draws, and the script acts.** The script hands the rows to
`writfold-agent choose`, which draws the list on `/dev/tty` and prints the
ticked ids. Every word of every row is the script's, so a reader of the
script sees what the list will say, and the script acts only on ids it
offered. rustup and deno hand their questions to their binary the same way,
and gum is the shape of the interface.

What it costs: there is no list for Core alone, without a terminal, with
`TERM=dumb`, or for an older release whose agent has no `choose`. In each
case nothing is asked and one row names the flag for each thing. That is the
whole fallback. The script has no second way of asking.

### The list's interface

```text
writfold-agent choose --title TEXT --lead TEXT [--note TEXT]
    --row ID LABEL SAYS      one for each row, in order
    [--does ID LABEL TEXT]   up to three for a row: what it would run, write, fetch
```

Standard output: the ticked ids, one a line, in row order. Exit 0 when
answered (Esc prints nothing), 130 on Ctrl+C, 2 when it cannot draw, with
the reason on standard error and nothing drawn. No option ticks a row. Keys
typed before the first paint do not answer it: the input is emptied first,
and keys count from 300 ms after the paint, as for a box (#970). When it is
answered it removes its rows. It is one list and no more: no text field, no
single choice, hidden from `--help`.

### The screen

The frames are the specification:
[`docs/design/install.md`](../design/install.md). The look is the harness's
own ([language](../design/language.md), [palette](../design/palette.md)), so
the installer and the first session read as one product.

- `◆` is the installer's own voice, as it is the harness's. `●` is a file:
  amber while it arrives, green when it is verified, red when it failed.
  Rows under a head start with `⎿`. A receipt is green and says first what
  happened. `next:` is yellow and last.
- **The opening** is the head and three rows: where it installs, for whom
  and without sudo, and the platform; the release and the rule; what is not
  touched, and `--dry-run`. Then a row for each file: its name, its size and
  what it is.
- **A row a file** as it is checked, then one receipt.
- **The end**: `◆ Writfold V is installed`, the paths, a warning row when
  the folder is not on `PATH`, and one `next:` row.
- **A refusal has the harness's four parts**: `✗ not installed:` with what
  and why, the facts, what was left as it was, one `next:` row.
- **The script only prints.** Rows are written in order. The one thing it
  rewrites is the last row, with a carriage return, for the file that is
  arriving. It never moves the cursor up.
- **Colour** only when standard output is a terminal, `NO_COLOR` is empty
  and `TERM` is not `dumb`: the palette's hexes when `COLORTERM` says 24-bit,
  else the 16-colour map of `theme.rs`. **ASCII** when the locale is not
  UTF-8 or `WRITFOLD_ASCII=1`, by the harness's glyph map. Nothing is said
  by colour alone.
- **Width** is read with `stty size` (80 when it cannot be read) and rows
  wrap by word under their gutter. A command and a checksum are never cut.
- **Without a terminal** the rows are the same, each written once, with no
  escape sequence and no carriage return.

### Sizes

The release stamps three more lines into the script, beside the three
checksums: the size of each file in bytes. The plan can then show sizes
before any request. A downloaded file of another length is refused before it
is hashed. Free space in the temporary folder and the install folder is
checked before the first request. For `--version V` the sizes are not known
and the column is left out; the opening says that this release is checked
against its own `.sha256` files only.

### PATH

The rule stays: no startup file is edited unless a person asks, having seen
the line and the file. The list is where they can ask. The `PATH` row is
offered when the folder is not on `PATH`, the login shell is bash or zsh, and
its startup file does not already name the folder. Ticked, the script
appends one line, marked `# added by the Writfold installer`, and changes
nothing else. No flag adds it, and nothing adds it without a terminal.

The reason to offer it: on a new Ubuntu or WSL account `~/.local/bin` does
not exist, so the first `writfold` after "installed" is `command not found`.
Without the tick, the last rows say so in the warning tone and `next:`
starts with the `export` line.

### An update, and nothing to update

When `writfold` is already in the folder, the run is an update. Every
Writfold file there is updated in one step, so the files are always one
release. The agent is added if it is missing, unless `--core` is given; this
is how an install from before this RFC gets the agent. The crawler is added
only with `--crawl`. Nothing is asked.

When each file there already has the SHA-256 the script carries for its
version, the run says so and makes no request.

### Uninstall

`--uninstall` removes `writfold`, `writfold-agent` and `writfold-crawl` from
the install folder, each only when it reports a Writfold version. It removes
nothing a person made, and names what it kept with the command that removes
each: the sign-in and settings (`~/.config/writfold`,
`~/.local/state/writfold`), the Claude Code plugin, the `PATH` line. The KBs
are the person's work and are never listed for removal. It asks nothing and
makes no request.

### Every state

| State | What happens |
|---|---|
| No terminal (CI, a container build) | The same rows, once each, no escape. Nothing is asked. One row names what was not offered and its flag. |
| Output sent to a file, a terminal present | As no terminal: the list needs standard output to be a terminal. |
| `NO_COLOR` | No escape for colour. The list is drawn: focus is `❯`, a tick is `[x]`. |
| `TERM=dumb` | No colour, no rewritten row, no list. |
| A locale that is not UTF-8, `WRITFOLD_ASCII=1` | The harness's ASCII map, in the script's rows and in the list. |
| 60 columns | Rows wrap by word under their gutter; a file's words go under its name; the list's rows likewise. Below 40 columns the list is not drawn. |
| Already installed | An update: short, no question. |
| Up to date | One row, no request, exit 0. |
| The folder is not on `PATH` | A warning row and `next:` with the `export` line; or the `PATH` row, ticked. |
| An unsupported system | Refused before anything is touched; `next:` says where it runs. |
| No `curl` or `wget`, no SHA-256 tool | Refused before anything is touched; it never installs unverified. |
| A download fails | Refused, with the whole address. Nothing was installed. A release that does not exist gets its own `next:`. |
| A checksum or the pin differs | Refused, with both checksums whole. Nothing is installed, not even a file that matched. |
| A file does not run | Refused; the staged files are removed. |
| The disk is full | Refused before the first request when the sizes are known; else at the write, and the staged files are removed. |
| Ctrl+C before the receipt | `stopped by you · nothing was installed`; exit 130. |
| Ctrl+C during the renames | Held until both are done, then handled. |
| Ctrl+C in the list | Exit 130. Writfold stays installed; nothing optional was added. |
| Ctrl+C during the plugin step | Writfold stays installed; the row gives the two commands. |
| `claude` is not on `PATH` | The plugin row is not offered. With `--plugin` it is a refusal of that step, and Writfold is still installed. |
| `CLAUDE_CONFIG_DIR` is set | The plugin row is offered and names that folder. |
| Root, in root's own home | Installs; the first row says `for root alone`. |
| Root, in another user's home (sudo) | Refused: the files would belong to root. `next: run the same command without sudo`. |
| `--dry-run` | The short plan, then every address, checksum and path. No request, no write. |
| `--version V` | That release, checked against its own `.sha256` files; no sizes; a row says so. An agent without `choose` means no list. |
| `--uninstall` | Above. |
| `--agent` | Taken; one row; the same install. |
| A cut download of the script | Nothing runs: everything is in `main`, called on the last line. |

### One command to type

What the binaries' own words change to, so that the installer's last row is
true ([#1153](https://github.com/writfold-dev/writfold/issues/1153)):

- `writfold` passes on to the agent: no arguments and `--resume` (today),
  and `login`, `logout`, `status`, and a first word that begins with `--`
  other than `--help` and `--version`. Any other word stays Core's.
- The agent is started under the name `writfold`, so its usage and errors
  say `writfold`.
- `writfold --help` says what Writfold is and the three things to type.
  `writfold help session` shows the session's options.
- Without the agent, `writfold` says that this is Core alone, and gives the
  command with no flags.
- Every message that tells a person what to type says `writfold`. Format
  names, the ledger's `via:` and the name on disk do not change: they are
  data.
- A session with no sign-in says `not signed in · /login` in its opening
  rows. Started in the home folder it is refused with a `next:` (#936),
  which is why the installer's last row says "go to a project".

## Laws

The installer's properties, each with the test that holds it. They are
tests, not theorems: see the next section.

| Law | Statement | Test |
|---|---|---|
| L1 Verified before placed | No file is renamed into the folder unless every file of its step matched the release's `.sha256` and, for the default version, the script's pin and size. | A fault for each file in turn; the folder's names and bytes are unchanged. |
| L2 One release | After every run that ends, by success, refusal or signal, the Writfold files in the folder report one version. | The fault table, and INT during the renames through a `mv` that signals. |
| L3 The plan is what is done | Every path a run makes, changes or removes and every address it requests is named by the same command with `--dry-run`, which itself requests and writes nothing. | The home and temporary folders before and after, and the server's log, compared as sets with the dry run's rows. |
| L4 No question without a terminal | Without a terminal, with `--yes`, `TERM=dumb` or output sent to a file, nothing is asked and nothing optional is done without its flag. | A fake agent that logs each `choose`; the `claude` log; dot files. |
| L5 Unticked means untouched | An empty answer does none of the optional things. An id that was not offered does nothing. In the list, no key sequence without Space or a digit ticks a row. | The fake `choose`; a property test of the reducer. |
| L6 Startup files | No dot file in the home folder changes, except by the one line of a ticked `PATH` row. | Checksums of every dot file; a prefix comparison for the ticked case. |
| L7 Claude Code's folder | The script writes nothing there. `claude` runs only for a ticked row or `--plugin`. | The folder before and after; the `claude` log. |
| L8 An update asks nothing | With `writfold` already there, nothing is asked, and the only file added without a flag is the agent. | A terminal run with nothing typed; the folder's names. |
| L9 Up to date makes no request | For the default version, when the files there have the pinned checksums. | The server's log is empty. |
| L10 The same rows | Terminal output with its escape sequences removed equals the output without a terminal, except for the question. | Both runs, compared. |
| L11 No escape without a terminal | Piped output has no ESC byte and no carriage return; with `NO_COLOR` or `TERM=dumb` no ESC. | A search of the bytes. |
| L12 A cut download runs nothing | Any prefix of the script requests and writes nothing. | The script cut at every twentieth line and at each of its last five. |
| L13 The terminal's mode | The script reads no key and sets no mode. `choose` gives the mode back on every way out. | A static check (no `stty` but `stty size`, no `read` from `/dev/tty`); the PTY and panic tests of `choose`. |
| L14 No sudo | The script never calls it. | The static check that exists. |
| L15 Nothing is cut | At 60 columns and wider no row is longer than the terminal, and a command or checksum is whole. | Line lengths under a 60-column pty. |

The table as one test over every flag and every fault point is
[#1157](https://github.com/writfold-dev/writfold/issues/1157). It includes a
list of small edits that each break one law, so that each check is seen to
fail.

## Proof obligations

None in Lean: no decision of Core's changes. The installer is a shell script
outside the kernel, and `choose` returns what was ticked and decides
nothing. The laws above are tested properties.

What each word the installer prints is about:

- `verified`: the downloaded file's SHA-256 equals the first field of the
  release's `.sha256` file and, for the default version, the script's pin.
- `installed`: every file of the step was written beside its place, ran with
  `--version`, and was renamed.
- `current`: the file there has the pinned SHA-256.
- `added`, of the plugin: both `claude` commands exited 0.
- `ticked by you`: the id came back from the list. `asked for with --plugin`:
  the flag was given.
- `stopped by you`: the script got INT.
- `nothing was installed`: no rename happened, and the staged files and the
  temporary folder are removed.

## Design

`main` runs in this order, and the script's header says the same: read the
flags; the checks that touch nothing (system, tools, folder, space, root);
the plan; with `--dry-run`, every path, and exit; download each file to a
new temporary folder; check length and SHA-256; write each beside its place
and run it; hold the signals and rename; the receipt; on a fresh install on
a terminal, the list; act on each ticked id; the last rows.

The release stamps seven lines: the version, three checksums, three sizes.
`scripts/release site` refuses a script that lacks one, and its check of the
live installer expects both files of the release.

`choose` is a module of the view beside `decide`, reusing its parts, and a
hidden subcommand of the agent. It is not a prompt toolkit.

## Compatibility and reversibility

No format changes. A folder with `writfold` alone, from before, gets the
agent on the next run of the plain command: this is the one change an
existing setup can notice, and it goes into `changes.md`. `--agent` keeps
working. The test `apps/writfold/tests/launch.rs` pins the old
`--agent` sentence and changes with #1153.

Reverting is one file in the website repository. `choose` is an addition
that nothing else calls.

## Alternatives

- **Keep Core as the default and the agent behind a flag.** What exists. The
  person came for the agent.
- **Install all three files always.** No question about the crawler, at the
  price of a network tool on every machine for the few who crawl.
- **Draw the list in `sh`.** Compared above. It works, at 150 lines of
  terminal code in the script a person is asked to read, a second
  implementation of the box, and tests that sleep.
- **A typed line in `sh`** (rustup's `1) 2) 3)`). Robust and small, and not
  what was asked for. It is not kept as a fallback either: one way of
  asking.
- **Ask before the install.** Only `sh` could draw it, and a question nobody
  answers would leave nothing installed.
- **A "Proceed?" question.** It asks for a yes that was already given.
- **A file that remembers the answers.** An update asks nothing, so there is
  nothing to remember; the file would be one more path written and one more
  thing to go stale.
- **`writfold setup`, a command that installs things.** A second installer
  inside the agent, whose writes are not in the script. The helper only
  asks.
- **Edit `PATH` by default** (uv, bun, rustup). It breaks the rule, and a
  flag for it would let a pasted command do what only a tick should.
- **`curl`'s own progress bar.** Its look is not ours, it goes to standard
  error, and `wget` has another.
- **A prompt library in Node or Python** (clack, questionary, rich). It
  needs a runtime the machine may not have; Writfold is static binaries.
- **Put `writfold-agent` out of sight** (a `libexec` folder). Deferred: Core
  finds the agent beside itself or on `PATH`, and moving it changes that for
  no gain a person sees.

## Evidence and tests

For this RFC: the published script was run with `--dry-run` only, in a
temporary home, and its tests and the release's site step were read. The
installers of uv, bun, deno, rustup and Homebrew and the READMEs of clack
and gum were read. No build and no test suite was run.

For the work: `scripts/test_install.sh` in the website repository (expected
outputs byte for byte, the law table, a fake agent, a fake `claude`); golden
frames, a property test and a PTY script for `choose`; `launch.rs` for the
passed-on words; `render.py --check` for the frames.

## Rollout

Each step is safe alone. The website deploys on a push, so a change to the
script is live when it is pushed and must work with the release pinned then.

| Release | What ships |
|---|---|
| v0.6.0-dev.91 | [#1151](https://github.com/writfold-dev/writfold/issues/1151) the regular install, `--core`, `--agent` taken, an update that asks nothing. [#1152](https://github.com/writfold-dev/writfold/issues/1152) the screen. [#1153](https://github.com/writfold-dev/writfold/issues/1153) one command to type. The plugin question is still today's one line. |
| v0.6.0-dev.92 | [#1154](https://github.com/writfold-dev/writfold/issues/1154) sizes. [#1155](https://github.com/writfold-dev/writfold/issues/1155) `choose`. [#1156](https://github.com/writfold-dev/writfold/issues/1156) the list, pushed to the site with the release that has `choose`. [#1157](https://github.com/writfold-dev/writfold/issues/1157) the laws as one test. |
| v0.6.0-dev.93 | [#1158](https://github.com/writfold-dev/writfold/issues/1158) the `PATH` row. [#1159](https://github.com/writfold-dev/writfold/issues/1159) root and sudo. [#1160](https://github.com/writfold-dev/writfold/issues/1160) uninstall. [#1161](https://github.com/writfold-dev/writfold/issues/1161) the row that moves. |

The install part of #449 (a clear install path for Core) is replaced by
`--core` here, and #449 is closed.

## Unresolved questions

None blocks the work. For the owner, each with the default taken:

1. **The `PATH` row.** Default: offered, unticked, the line and the file
   shown. The other choice keeps "never edited" without an exception and
   closes #1158.
2. **The crawler.** Default: a row of the list and a flag. The other choice
   installs it always and the list loses a row.
3. **No "Proceed?" question.** Default: none. The other choice keeps one
   Enter between the plan and the first request.
4. **The first three issues in v0.6.0-dev.91**, as a lane of its own beside
   the four it has. Default: yes; they move to dev.92 if they are not ready
   when dev.91 is cut.
5. **`writfold` passes on `login`, `logout`, `status` and `--` words.**
   Default: yes. The other choice keeps only bare `writfold` and `--resume`,
   and the texts then name a second command.
6. **The plugin row when `CLAUDE_CONFIG_DIR` is set.** Default: offered,
   naming that folder. Today it is not offered at all.

## Decision log

- 2026-12-23: drafted at the owner's request, with the frames. Accepted
  under the owner's accept-by-default rule and blanket approval; the owner
  reviews, amends or rejects afterwards.
