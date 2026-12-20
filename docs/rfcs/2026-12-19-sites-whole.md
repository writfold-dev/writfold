---
rfc: "2026-12-19-sites-whole"
title: "The census as a requirement: sites.whole"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-19
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/745"
milestone: "Flow gaps 5: closure"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The census as a requirement: `sites.whole`

From a review of field experience running agent flows under Claude Code
hooks ([#704](https://github.com/writfold-dev/writfold/issues/704)). The
[census RFC](2026-12-19-site-census.md) left this word out, to be reopened
"if holes are reported and left standing". The owner reopened it on 19
December 2026.

## Summary

One requirement word, `sites.whole`: the session has its session-start
mark and its census has no hole. It is read where a rule's author puts
it. Two places matter:

- a `stop` rule or flow `[[stop]]` row, so a session with a hole does not
  end quietly;
- a `pre-tool-use` rule on `git commit` and `git push`, which
  `writfold kb guard check` also judges from Git's `commit-msg` and
  `pre-push` hooks ([#722](https://github.com/writfold-dev/writfold/issues/722)),
  so a commit from a session whose start site never ran is refused where
  the effect happens.

A hole is a fact about a session and is not repaired within it. The way
on is a new session, which starts whole; the run and its evidence carry
over with a checkpoint. A person's own commit in a plain terminal is not
asked.

No new law: the word is `owed_whole_iff` read as a requirement.

## Motivation

In the field flow, for some minutes every hook failed to start and every
call passed. On another host the hook code was half deployed, and hooks
ran and decided nothing. Both were found later, by a person reading
transcripts. Every report there that waited for someone to come and read
it was left standing.

The census gives the report: marks, holes, `kb check`, `guard status`,
one line at the next session's start. Read against the field, that is one
more thing waiting for a reader. Nothing at the call can see a hook that
did not start. Two sites still run afterwards: the stop site of a session
whose hooks came back, and Git's own hooks, which Git runs whatever the
agent host did.

## Proof obligations

**Kernel.** In `crates/writfold-core/src/census.rs`, beside
`census::holes` ([#708](https://github.com/writfold-dev/writfold/issues/708)):

```rust
pub enum Session { Named, Unnamed, NoAgent }
pub fn whole_fact(session: Session, marks: Looked, started: bool, holes: usize) -> Fact
```

| `session` | `marks` | | Fact |
|---|---|---|---|
| `Named` | `Read` | started, no hole | met |
| `Named` | `Read` | a hole, or no session-start mark | unmet |
| `Named` | `Failed`, or `No` | | unknown |
| `Unnamed` | any | | unknown |
| `NoAgent` | any | | met: nothing was owed a site |

`Named`: the event or the caller names a session. `Unnamed`: no session is
named and the caller runs in an agent host's shell. `NoAgent`: no session
is named and nothing says an agent host is here. `holes` is the length of
`census::holes` for the session's marks. A marks file that does not exist
for a named session is `No`: the session left no mark, so its start mark
is missing too, and the answer is unknown rather than whole.

**Theorems** (in `proofs/Writfold/Census.lean`, beside the census's own):

- `whole_iff_no_hole`: for a named session whose marks were read, the
  fact is met exactly when the start mark is present and
  `census::holes` is empty (`Calculus.Listing.owed_whole_iff`).
- `hole_never_whole`: a present hole is never met.
- `no_start_never_whole`: marks without a session-start mark are never
  met.
- `unread_marks_unknown`: marks that were not read whole give unknown;
  with `Calculus.Tri.unknown_never_admits` the rule takes its action. A
  hole is an absence, so it is not claimed from a partial read either.
- `unnamed_never_whole`: an agent's shell with no session is never met.
- `no_agent_not_asked`: `NoAgent` is met for every other input. This is
  the one permissive branch, and it is stated as such below.

**Mutants.** `hole-is-whole`, `missing-start-is-whole`,
`unread-marks-are-whole`, `unnamed-shell-is-whole`.

**Tested and unproved.** Reading the marks file; which marks imply which
(the census's table); how a caller tells `Unnamed` from `NoAgent` (the
binding's shell marker, below); the words of the refusal; the Git
recipes.

**Calculus.** For marks read whole, `whole_fact` is the wholeness of
`Calculus.Listing.owedOf` over the census's listing, with the start mark
as one more listed member (law U over law R); for anything less it is
unknown. Link theorem `whole_fact_implements`. It is not
`Calculus.every`: there one counterexample refutes in any universe, and
here the counterexample is itself an absence.

**Referent** (law R). "Whole" means: on this clone, for this session,
every site that some mark implies left its mark, and the session-start
site left one. It does not mean every call was judged well, and it says
nothing of a session on another host.

**Universe** (law U). The marks of one session on this clone. A session
in which no hook ran at all has no marks and no exported id: from Git's
hooks it is `Unnamed` when the host's shell marker is there, and
unknown. An agent host that sets no marker and runs no hook reads as
`NoAgent`; that remainder is printed by `guard check` and listed in the
guide.

**Site.** `stop`, `pre-tool-use`, and `guard check` from any caller. The
word is unknown, never met, when the site cannot read the marks; the
rule's action follows.

## Behaviour

```toml
schema = "writfold-guard-rule/1"
id = "whole-session-delivers"
event = "pre-tool-use"
commands = ["git commit", "git push"]
require = ["sites.whole"]
action = "deny"
```

```toml
[[stop]]
id = "whole"
require = ["sites.whole"]
limit = 1
say = "A session in which a guard did not run says so before it ends."
```

**At a stop**, with a hole:

```text
writfold guard rule change.whole (a guard, not enforcement): A session in which a guard did not run says so before it ends; owes: this session is not whole: 3 Bash calls ran with no pre-tool-use mark (first at 10:02:11Z); next: writfold kb guard selftest, then tell the operator: a new session starts whole (writfold kb checkpoint carries the run)
```

The block is bounded by the rule's `limit`, per turn, as for every
blocking stop rule. A stop rule without `action` nudges once per session
instead. The author chooses.

**From Git's hook**, in an agent's shell that has no `WRITFOLD_SESSION`:

```text
guard whole-session-delivers [deny] git commit owes: no session: the session-start site did not run here; next: writfold kb guard selftest @.writfold/guards/whole-session-delivers.toml
commit-msg: refused by the KB's guard rules (see the reason above)
```

**In a plain terminal**, with no session and no agent host's marker, the
word is met and `guard check` says why on stderr: `sites.whole: no agent
session here (no WRITFOLD_SESSION, no host marker); not asked`.

**Where the word is accepted.** `pre-tool-use` and `stop` rules, and
`[[before]]` and `[[stop]]` rows. Not `close_requires`: a run is not a
session. `kb lint` knows the word. With no current run it is judged: it
is about the session, like `kb.published` is about the clone.

**What counts as a hole** is the census's table, unchanged, with the two
additions other closure work makes: an unwhole self-test at session start
([#746](https://github.com/writfold-dev/writfold/issues/746)), and a
`post` or `fail` mark whose call has no `pre` mark (below). A session
with passed `pre` marks and no `post` mark at all stays a doubt and does
not make the word unmet.

**The way on.** `guard status --ways` gains one row:

| For | Actor | Kind | Command | Record |
|---|---|---|---|---|
| a session that is not whole | person | new session | `writfold kb checkpoint --note TEXT`, then start a new session | the checkpoint |

There is no way to make a session whole again. The self-test tells the
operator whether the sites run now; it does not un-run the calls nobody
judged.

**What an existing setup can notice.** Nothing until a rule requires the
word.

## Design

**Marks name their call.** Where the host gives a call id, a mark carries
it: `pre Bash pass toolu_01…`, `post Bash toolu_01…`, `fail Bash
toolu_01…`. A `post` or `fail` mark implies the `pre` mark of the same
call. Counting ("more `post` than `pre`", the census RFC's row) lets the
`pre` of a refused or failed call stand in for the missing `pre` of
another, and once a hole refuses a commit that matters in both
directions. Without a call id the reader counts, as that RFC says.
`census::holes` is unchanged: it takes implied and present marks, and
this is how the reader names them. The id is the host's and holds nothing
of the call.

**Telling an agent's shell from a person's.** A hook site always has the
session from its event. `guard check` has `--session`, else
`$WRITFOLD_SESSION`. With neither, it asks the bindings in view whether
their host's shell marker is in its own environment:

- Claude Code's binding names `CLAUDECODE`. The host's documentation
  lists it as set in the shells it spawns for its shell tool and for hook
  commands, and not in a person's terminal. A Git hook is a child of that
  shell and inherits it. To be checked when wiring, and recorded under
  "Checked against" in `docs/guide/hooks.md`: that it reaches a Git hook
  in a manual run, and what the host's option that scrubs a subprocess's
  environment does to it.
- The native harness always exports `WRITFOLD_SESSION` to its `run`, so
  it is never unnamed.
- A binding file (`writfold-harness/1`) gains one optional key,
  `shell_marker = "NAME"`, for another host.

The recipes of #722 do not change: they already pass the session when
they have one, and the binary reads the marker.

Where no marker can be relied on, the fallback is the issue's: scope the
rule by `repos`, to the repositories only agents commit in.

**At the stop.** The stop site writes its own mark first, then reads the
marks file whole, then asks `whole_fact`.

**The harness.** It asks every site by construction and denies an
undecided one, and its sessions leave the same marks through the shared
site code. The word is judged there by the same kernel; the fixture row
shows it met.

## Compatibility and reversibility

Nothing is kept for compatibility. A binary without the word refuses a
rule that requires it; the rule is skipped and reported, or makes the
site undecided when it is required. Removing the rule removes the
refusal. Marks without call ids are read by counting.

## Alternatives

- **A hole answered by a self-test that passes after it,** so the word
  can be met again within the session. Considered at length, because a
  requirement nobody can meet is a dead end, and a dead end gets its rule
  loosened. Declined: the agent that is refused would run the self-test
  and be let through, and the calls nobody judged would be as unjudged as
  before. The dead end is avoided another way: the stop block is bounded,
  the way on is named in the refusal, and a new session costs one
  checkpoint.
- **A waiver verb for a person.** Not proposed: a new verb and a new
  record for what a new session already does. Reopens if operators are
  seen keeping sessions with holes alive for their context.
- **Unknown, and so refused, whenever no session is named.** The simplest
  kernel, and it refuses every commit a person makes in a terminal. The
  permissive branch is narrow (no session and no marker), printed when
  taken, and listed in the claims register.
- **Put the marker test in the recipe.** Declined. A shell script copied
  into each clone drifts; the binding is where a host's facts are
  declared, and `kb lint` reads it.
- **Read the word at every stop without a rule.** No: a requirement is
  something an author writes, with its action and its limit.
- **A daemon, a heartbeat, or reading a host's transcripts.** Declined in
  the census RFC, and still declined.

## Evidence and tests

Kernel property tests against the model. Hook tests with the fake
harness: a session with a `post` mark and no `pre` mark is blocked at
stop with the hole named, at most `limit` times; a whole session passes;
a session with marks and no start mark is unmet; a marks file with a torn
line is unknown; a refused call's `pre` does not cover another call's
`post`. Recipe tests (`kb_git_hooks_recipe`): a commit from a shell with
the marker and no session is refused; a commit with no marker and no
session passes this word and is still held by `gates.met`; a commit from
a session with a hole is refused. Lint tests for the word and for
`shell_marker`. One row in the two-host fixture.

## Rollout

1. Laws: the kernel, six theorems and four mutants, in
   [#745](https://github.com/writfold-dev/writfold/issues/745), after
   [#708](https://github.com/writfold-dev/writfold/issues/708).
2. Call ids on marks, with the failed-call site:
   [#765](https://github.com/writfold-dev/writfold/issues/765), after
   [#716](https://github.com/writfold-dev/writfold/issues/716).
3. The word at the sites, the binding's marker, lint, the recipe tests
   and the guide: #745.
4. The harness's fixture row:
   [#767](https://github.com/writfold-dev/writfold/issues/767).

## Unresolved questions

None for the owner.

## Decision log

- 2026-12-19: Drafted from
  [#745](https://github.com/writfold-dev/writfold/issues/745) after
  reading `guard/seen.rs`, `site.rs`, the Git recipes and the host's
  documentation of its environment variables. Three things the issue left
  to the RFC are decided: a hole is not repaired within a session and the
  way on is a new one; a shell is an agent's when a binding's marker says
  so, and a person's terminal is not asked; marks carry the host's call
  id so a hole is one call and not a difference of counts. Accepted under
  the owner's standing policy (blanket approval of the closure programme,
  19 December 2026). Nothing is implemented.
- 2026-12-20: Laws step ([#745](https://github.com/writfold-dev/writfold/issues/745)).
  `census::whole_fact` is beside `census::holes`, with `Session`, `started`
  and the length of the holes as inputs, as the RFC gives it. The only
  permissive branch is `NoAgent`, stated as `no_agent_not_asked`. A named
  session whose marks were not read, or which has no marks file, is unknown,
  never whole (`unread_marks_unknown`); marks with no start mark are always
  a hole too (`no_start_is_a_hole`), so the two unmet causes agree. No new
  law: the link is `whole_fact_implements`, and `whole_iff_no_hole` ties the
  fact to `Calculus.Listing.owedOf` over the census's listing.
