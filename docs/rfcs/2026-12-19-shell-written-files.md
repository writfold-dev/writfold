---
rfc: "2026-12-19-shell-written-files"
title: "A file a shell call wrote where a write rule applies"
status: accepted
implementation: partial
authors: [Fable]
created: 2026-12-19
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/748"
milestone: "Flow gaps 5: closure"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A file a shell call wrote where a write rule applies

From a review of field experience running agent flows under Claude Code
hooks ([#704](https://github.com/writfold-dev/writfold/issues/704)). It
closes the row "a file written by a shell command past an edit guard" of
that tracker for Core under Claude Code, as far as it can be closed
without running the command.

## Summary

Under Claude Code, where a rule scopes writes by `paths`, Core compares
the work tree before and after each shell call. A file that changed, that
such a rule's `paths` take and that no judged write accounts for is
written to the session's ledger and judged by that rule after the call,
with the effect of an audit rule: the judgement is logged and decides
nothing. Nothing is refused after the fact and nothing is reverted.

What this buys: the write is on the record for the actor that made it, a
stop rule scoped by writes is brought in by it
([a stop rule scoped by what was done](2026-12-19-stop-scope.md)), and a
write that the rule would have refused is counted where `guard status`,
`guard log` and `kb check` show it.

The host's failed-call event becomes a site, because a shell call that
exits non-zero has often written first.

## Cost

This is the first hook cost that grows with the work tree, so it comes
first.

- **When.** Only for a call of kind `shell`, only where a loaded
  `pre-tool-use` rule or `[[before]]` row has `paths` and scopes writes
  (`kinds` holds `write`, or `tools` names the binding's write tools), and
  only in the repositories the call acts on: the ones its members name, as
  `repos` resolves them, up to the four directories one call judges. A KB
  with no such rule pays nothing.
- **What.** Per repository, one `git status --porcelain=v2 -z
  --untracked-files=all` before the call and one after, and one `lstat`
  per listed path. No file is opened or hashed. The state before the call
  is one small local file, removed after the call.
- **Bound.** Each state has a deadline inside the site's own. A state not
  taken in time is not taken; the call is not held for it, and the report
  for that call reads `unknown`.
- **Measured** (20 December 2026, Git 2.53.0, a 32-core WSL2 host; the cost is
  Git's own, so there is no writfold build to time yet). A plain repository of 100,000 tracked files (1,000
  directories of 100), on tmpfs, so a disk-backed tree is slower by what
  its reads cost; no root, so the page cache could not be dropped. The
  command is the one above, wall time of the spawn, median and worst of
  nine calls, one at a time under nice, the host's load average 8 to 30:

  | State of the tree | median | worst |
  |---|---|---|
  | clean, no untracked cache | 67 ms | 74 ms |
  | clean, untracked cache | 69 ms | 77 ms |
  | 200 files modified, no cache | 69 ms | 71 ms |
  | 200 files modified, untracked cache | 69 ms | 70 ms |
  | 200 modified and 200 untracked, no cache | 69 ms | 76 ms |
  | 200 modified and 200 untracked, untracked cache | 69 ms | 75 ms |
  | every mtime changed (a fresh checkout), the first call | 550 to 590 ms (five trials) | |
  | the next call after that | 66 to 76 ms | |
  | the same, `core.preloadIndex=false` (one thread) | 173 to 192 ms | |
  | the very first call of the session on a tree not yet read | 12.2 s (once) | |
  | 200 `lstat` calls | 0.5 ms | |
  | a bare `git version` (the spawn floor) | 1.6 ms | |

  The untracked cache changes nothing here (nothing is untracked to
  skip), so the wiring does not turn it on. `core.fsmonitor` was not
  tried. The session-start mark measures about 26 ms on the fixture KB.
- **Verdict: it fits, with the bound doing real work.** The budgets are the
  10 s hook timeout and the site's 8 s deadline of `docs/guide/hooks.md`.
  A shell call that scopes writes pays two states: about 140 ms warm on
  this tree (about 380 ms with one thread), 1.2 s once when the index is
  stat-dirty, which is well inside both, and 0.5 ms for the `lstat`s. The
  one case that does not fit is the first read of a tree after its files
  left the cache: 12.2 s was seen once, past the 8 s deadline. That is
  what **Bound** is for: the state is not taken, the call goes on, and its
  report says `unknown`, so a cold tree costs a call its deadline once and
  no more.
- **The shape to wire.** Take the before state in `PreToolUse` and the
  after state in `PostToolUse`, each with its own deadline of 2 s (not the
  site's 8 s), so a cold tree holds a shell call for at most 2 s per side
  and a warm one for about 70 ms; keep `core.preloadIndex` as Git has it
  (do not set `core.untrackedCache`, which the table says is worth
  nothing here); read nothing but the porcelain output; and when the
  before state was not taken, skip the after state (a pair is one
  comparison). A repository whose state is not taken in time is then reported
  `unknown` rather than slow, the way the
  other bounded reads are.

What it cannot see, each stated in the guide:

- a path outside every repository, and a file Git ignores;
- a repository the command line does not name (a script that writes
  somewhere else);
- a file changed and changed back within the call;
- a file written and committed within one call: it is clean afterwards,
  and the commit is its own site
  ([#722](https://github.com/writfold-dev/writfold/issues/722));
- a write by a process that outlives the call (a background command);
- which of two calls running at once wrote a file: it is reported for
  each shell call that was running when it changed;
- a call the operator cancels: the host reports nothing after it.

## Motivation

The [members RFC](2026-12-19-opaque-members-and-valued-words.md) says why
a shell call's writes cannot be judged before the call: a redirection can
be read, a program's writes cannot. It leaves them to the commit. The
field shows what that leaves open: a guard on the edit tools, and the same
files changed by `sed -i`, `cp`, a redirection or a script, in a directory
that is never committed or long before any commit. An actor described as
read-only held a shell.

Writfold's state, read from `main`:

- A `kinds = ["write"]` rule judges the host's edit tools. A shell call is
  of kind `shell` and is judged by rules that name commands.
- The native harness observes the tree around its `run` and attributes
  what changed (`native::run`, `Calculus.Run`: `violation_survives_gap`,
  `clean_needs_complete`). Core under Claude Code has nothing like it.
- `PostToolUse` fires for a call that completed. The plugin does not
  register the host's failed-call event, so a failed shell call is not a
  site at all.

## Proof obligations

No new law. Three existing ones, instantiated.

**Kernel.** A new `crates/writfold-core/src/guard/after.rs`:

```rust
pub fn owed(taken: &[bool], judged: &[bool]) -> Vec<usize>
pub fn found(before: Looked, after: Looked, owed: usize) -> Fact
```

`owed` is over the files that changed between the two states, by index:
`taken[i]` says some write rule's `paths` take file `i`, and `judged[i]`
says a judged write of that path lies between the two states. It returns
the indices that are taken and not judged. `found` says whether the call
left an unjudged write: met when `owed` is not zero, unmet only when both
states were taken, unknown otherwise.

The judgement of each reported file is the existing `guard::decide` for
the rule, and its effect on the call is the existing
`guard::effect(Mode::Audit, decided)`.

**Theorems** (in `proofs/Writfold/After.lean`, over existing calculus):

- `owed_implements`: `owed` is `Calculus.Listing.owedOf` with the taken
  files as the listing and the judged ones as the cover.
- `unjudged_write_is_reported`: a changed file that a write rule takes and
  nobody judged is in the report (`unnamed_is_owed`).
- `outside_paths_never_reported`: a file no write rule's `paths` take is
  never in the report.
- `judged_write_not_reported`, and `other_path_covers_nothing`: a judged
  write of another path covers nothing (`strangers_cover_nothing`).
- `report_whole_iff`: the report is empty exactly when every taken file
  was judged (`owed_whole_iff`).
- `clean_needs_both_states`: "this call wrote nothing a rule names" is
  said only from two states that were both taken
  (`Calculus.absence_needs_whole`; the same law as the harness's
  `clean_needs_complete`).
- `after_never_refuses`: whatever the rule would have decided, the call's
  decision is unchanged (`effect_audit_passes`).

**Mutants.** `unjudged-write-dropped`, `missing-state-is-clean`,
`judged-elsewhere-covers`.

**Tested and unproved.** Taking a tree state; which files changed between
two states; which repositories a call acts on (the reader); matching
`paths`; which ledger lines lie between two states; every output.

**Calculus.** `owed` implements `Calculus.Listing.owedOf` (law U over law
R). `found` implements `Calculus.search`.

**Referent** (law R). "Written by a shell call" means: after the call the
path differs from the commit or is untracked, and it was not listed with
the same size, time and mode before the call. It does not say which
program wrote it, and with calls running at once it does not say which
call.

**Universe** (law U). The files that changed in the repositories the call
acts on. The remainder is the list under Cost; a state that was not taken
makes the call's report `unknown`, never empty.

**Site.** `post-tool-use`, and the new `post-tool-use-failure`. Neither
can refuse. A report that cannot be written is said on stderr.

## Behaviour

With this rule loaded:

```toml
schema = "writfold-guard-rule/1"
id = "source-edits-need-a-run"
event = "pre-tool-use"
kinds = ["write"]
paths = ["src/**"]
require = ["run.current", "saw:skill:rust"]
action = "deny"
```

| The call | Today | With this RFC |
|---|---|---|
| `Edit src/a.rs` | judged before the call | unchanged |
| `sed -i s/x/y/ src/a.rs` | not judged | reported and judged after the call |
| `echo x > src/new.rs` | not judged | reported and judged after |
| `cp /tmp/b.rs src/b.rs` | not judged | reported and judged after |
| `./gen.sh`, which writes `src/gen.rs` | not judged | reported and judged after |
| `sed -i … src/a.rs && false` | not a site | reported and judged at the failed-call site |
| `sed -i … docs/a.md` | not judged | nothing: no write rule names the path |
| `cargo fmt`, with a run and the skill loaded | not judged | reported; the rule would have passed |
| `sed -i … src/a.rs && git commit -am x` | the commit is judged | unchanged: clean after the call |

**The ledger line.** One per reported file, at most 64 per call, then one
line that counts the rest:

```json
{"schema":"writfold-session-event/1","event":"post-tool","kind":"file.write",
 "found":"tree","tool":"Bash","call":"toolu_01…","subject":"/home/u/src/api/src/a.rs",
 "path":"src/a.rs","repo":"api","actor":"a1f3","actor_type":"explorer","via":"hook:claude-code"}
```

`"found": "tree"` says the write was not a call the host showed: it was
found by comparing the tree. The line holds no file contents. It carries
the `stop_scope` answers of a write to that path by that actor, so a stop
rule scoped `kinds = ["write"]` is brought in. It meets no `saw:`
requirement, and `checkpoint.fresh` counts it as the write it is.

**The judgement.** Each write rule that takes the path judges it as it
would have judged an edit of that path by that actor, with the facts as
they are after the call. The guard log gets one entry per rule and call:

```json
{"schema":"writfold-guard-log/1","event":"after","rule":"source-edits-need-a-run",
 "rule_digest":"sha256:…","session":"…","actor_type":"explorer","tool":"Bash",
 "found":"tree","paths":2,"first":"src/a.rs","decided":"deny","effect":"pass",
 "owes":["no current run"]}
```

When the rule would have refused, one line goes to stderr:

```text
writfold kb hook: guard rule source-edits-need-a-run did not judge 2 files a shell call wrote (src/a.rs, src/b.rs); it would have denied: no current run. Nothing was refused or reverted.
```

Nothing is added to the model's context.

**Where it is read.**

- `guard log` counts, per rule, the calls with unjudged writes and how
  many of them the rule would have refused, and exits 2 when that second
  count is not zero, as for an audit rule that would have refused.
- `guard status` flags the rule `!unjudged-write` for the current session
  with both counts.
- `kb check` (area `hooks`) lists them per retained session and exits 2
  on one the rule would have refused, or on a call whose report is
  `unknown`.
- A stop rule or flow row scoped by writes owes what its author wrote for
  it. This is how a write that went past the edit guard is held before
  the turn ends:

```toml
[[stop]]
id = "source-held"
kinds = ["write"]
paths = ["src/**"]
require = ["run.current", "saw:skill:rust"]
limit = 2
say = "A turn that wrote to source ends with a current run and the Rust guideline loaded."
```

**The failed-call site.** The plugin registers the host's failed-call
event for every tool, as it does `PostToolUse`. `kb hook
post-tool-use-failure` takes the state after a shell call and makes the
same report, and leaves the mark `fail <tool>`. It writes no `post-tool`
line for the call itself: a failed call meets no `saw:`.

**A read-only actor.** The guide gains the rule that says it, which
exists today: `kinds = ["write", "shell"]`, `agents` naming the actor
types, `require = ["never"]`. This RFC is for the actors that may hold a
shell.

**What an existing setup can notice.** Where a write rule has `paths`,
shell calls take longer by the cost above, a `trees/` directory appears
beside the ledgers, and `guard log` and `kb check` can exit 2 for a write
they did not count before.

## Design

**The state.** For each repository: the `HEAD` commit id, and for each
path `git status` lists (changed against the commit, or untracked and not
ignored) its size, modification time in nanoseconds and mode. Written by
the `pre-tool-use` site when it lets a shell call through, to `<KB Git
directory>/writfold/trees/<session>/<call>.json`, mode 0600, keyed by the
host's call id. Read and removed by whichever site reports the call's end.
A state file older than the retained window is removed by `kb check`.

**Changed.** A path listed after the call that was not listed before, or
was listed with another size, time or mode. A path listed before and not
after is clean now: it was committed or restored, and is left out.

**Covered.** A `file.write` line without `found`, for the same path, that
the session's ledger gained between the call's `admit` line and the
report. That is a write an edit tool made while the shell call ran, by
this actor or another, and it was judged at its own call.

**No state before.** When the site finds no state for the call (the
`pre-tool-use` site did not run, or missed its deadline), it reports
`unknown` for the call: one log entry with `"paths": null`, and no ledger
line. The census shows the missing `pre` mark where the site did not run.

**Order of writes.** Ledger lines first, then the log entries, then the
state file is removed. A crash between leaves a state file with no
report; `kb check` reports a state file with no report as `unknown`.

**The harness.** Its `run` already attributes what changed. It writes the
same ledger line and log entry from that attribution, so one fixture row
shows the same file reported by both hosts.

## Compatibility and reversibility

Nothing is kept for compatibility. The ledger gains a key and the guard
log an entry kind; a reader that does not know them skips them. A host
version without the failed-call event ignores the registration, and a
failed shell call is then not compared, which the self-test reports as a
site that is not registered. Removing the registration and the two calls
removes the feature; no tracked file changes.

## Alternatives

- **Judge the write before the call by reading redirections.** Declined
  in the members RFC, and still: it would catch `>` and miss `sed -i`,
  `cp`, `tee` and every script, and a guard that holds for one spelling is
  the field's list of spellings again.
- **Count each unjudged write as a hole of the census,** as the issue
  proposed, so `sites.whole` refuses on it. Not proposed. A hole means a
  site did not run; here every site ran and the reader could not see what
  a program would do. A hole also cannot be repaired within a session
  ([`sites.whole`](2026-12-19-sites-whole.md)), so one `sed -i` would
  refuse every later commit of that session, and the rule would be
  loosened. The write is instead judged by the rule that names it, and
  what that rule owed can be owed at the stop.
- **Revert the file, or refuse after the fact.** Never. A revert destroys
  work on the strength of a comparison that cannot tell which program
  wrote the file.
- **Tell the model after the call.** Not proposed. Reminders after calls
  were not acted on in the field; a stop rule is what holds.
- **Hash the files, or snapshot the tree.** Exact for "changed and changed
  back" and for two writes with one timestamp, and its cost grows with
  the bytes of the tree. Reopens if the size and time comparison is shown
  to miss a write in practice.
- **A file watcher.** Declined: nothing of Writfold runs between hook
  calls under Claude Code, and a daemon is more to break.
- **Compare every repository on the machine.** The rule set in view names
  no list of repositories. The ones the command names are the ones a
  `repos` key would have read.
- **Protect the files themselves.** Right, and not Writfold's under Claude
  Code: read-only files and the host's sandbox are the operating system's
  and the host's. The guide says so. The native harness contains `run`.

## Evidence and tests

Kernel property tests against `owedOf` and `search`. Hook tests with the
fake harness: `sed -i`, a redirection, `cp` and a script that writes, each
into a path a write rule names, by the main agent and by a child; the same
`sed -i` in a call that fails; a write outside the rule's paths; an edit
tool's write during a shell call (covered); a call with no state before
(`unknown`); 70 files (the cap). A stop rule scoped by writes brought in
by a shell-written file. The timing rows listed under Cost. One row in the
two-host fixture. The guide: where such a write is still held (the
commit), and that a directory outside Git needs the operating system's
own protection.

## Rollout

1. The failed-call site and call ids on marks:
   [#765](https://github.com/writfold-dev/writfold/issues/765).
2. The kernel, its link theorems and mutants, then the timing
   measurement, then the two sites, the log entry and the reports:
   [#748](https://github.com/writfold-dev/writfold/issues/748). After the
   `admit` line of
   [#754](https://github.com/writfold-dev/writfold/issues/754).
3. The harness's line and the fixture row:
   [#767](https://github.com/writfold-dev/writfold/issues/767).

## Unresolved questions

None for the owner. The one for the wiring, the cost on a large tree, is
answered under Cost: it fits, and step 2 is built as written with the
shorter per-side deadline given there.

## Decision log

- 2026-12-19: Drafted from
  [#748](https://github.com/writfold-dev/writfold/issues/748) after
  reading `native/run.rs`, `guard/ledger.rs`, `guard/log.rs` and the
  plugin's registrations on `main`, and after checking the host's hook
  documentation for which event follows a failed call. Two changes from
  the issue's sketch: an unjudged write is not a hole of the census, and
  it is judged after the call by the rule that names it, so a write the
  rule would have passed is told from one it would have refused. Accepted
  under the owner's standing policy (blanket approval of the closure
  programme, 19 December 2026). Nothing is implemented.
- 2026-12-20: The kernel (`guard::after::{owed, found}`), its eight link
  theorems (`owed_implements` and the five laws it carries,
  `found_implements`, `clean_needs_both_states`, `after_never_refuses`) and
  the three mutants are in; the cost is measured above and fits. The two
  sites and the reports are not yet wired.
- 2026-12-20: The two sites, the ledger line, the guard log entry, the
  stderr line and the three reads (`guard log`, `guard status`, `kb check`)
  are in, with `post-tool-use-failure` taking the same report. Two choices
  where this text left a gap. The `admit` line of #754 does not exist yet,
  so a call's state records the ledger's length when it is taken, and a
  write an edit tool made while the call ran is a `file.write` line past
  that length. A write rule here is `kinds = ["write"]` with `paths` and no
  `tools`: a rule naming a host's tool judges that tool. Still open: the
  harness's own line and fixture row (#767), and the stop rule scoped by
  writes, which waits for the stop scope.
- 2026-12-20: The native harness reports the same way (#767). Its `run`
  already attributes what a command changed, so no state is taken: `run`
  leaves the files it attributed (or `None` when it could not, an
  incomplete inventory, a stopped command or a tree someone else changed),
  and the post-tool site hands them to `guard::after::native::written`,
  which ends in the same `owed` and `found`, the same `found: "tree"`
  ledger line (via the harness) and the same `after` log entry. A fixture
  row runs the one `sed -i` under both hosts and compares the two lines.
  The text the hook puts on stderr is not shown: a terminal UI has none.
