---
rfc: "2026-12-19-site-census"
title: "The census of sites, a self-test, and a rule's first match"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-19
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/708"
milestone: "Flow gaps 1: laws"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: The census of sites, a self-test, and a rule's first match

From a review of field experience running agent flows under Claude Code
hooks ([#704](https://github.com/writfold-dev/writfold/issues/704)).

## Summary

A guard that did not run must not look like a guard that passed. Three
additions, all about evidence and none about a decision on a call:

1. **A census.** Every hook site leaves a mark for the session. The marks a
   session left imply others; an implied mark that is missing is a hole, and
   `kb check`, `guard status` and the next session's start say so.
2. **A self-test.** `writfold kb guard selftest` runs the registered hook
   commands of a host with a probe and reports what would not run.
3. **A first match.** The first time a rule matches in a session the guard
   log gets one line, so an enforcing rule nothing ever matched can be told
   from one that matched and passed.

The plugin also says, at session start, that the binary is missing, under
every posture.

## Motivation

Seen in the field flow:

- For some minutes every hook failed to start, and every call passed. The
  failure left no trace; it was found later, by reading transcripts.
- A package of hook code was half deployed on one host. Hooks ran and
  decided nothing.
- Missing helper programs made individual hooks exit early with success.
- No refusal was logged anywhere durable, so a hook that had never refused
  could not be told from a hook that was broken, and several registered
  hooks had no recorded firing at all.

Writfold's own state, read from `main`:

- Seven of the plugin's eight registrations begin `command -v writfold
  >/dev/null 2>&1 || exit 0`, and the eighth does the same under the default
  posture (`plugins/writfold/hooks/hooks.json`). A host that lost the binary
  runs unguarded and silent. The posture option closes the call site when it
  is set to `ask` or `deny`; nothing says anything under `open`.
- `kb check` lists tools seen after a call and never before one
  (`crates/writfold-kb/src/guard/seen.rs`). It is the only liveness evidence
  there is, and `docs/guide/hooks.md` states its limit: a session in which
  the host never ran PostToolUse looks the same as one that used no tools.
- The guard log (`guard/log.rs`) records audit evaluations, refusals and
  passes on a waiver. A match of an enforcing rule that passes leaves
  nothing, so `!unmatched` exists for audit rules only.

## Behaviour

**Marks.** Each hook event appends one line to
`<KB Git directory>/writfold/seen/<session>.seen`: `site session-start`,
`site stop`, `pre Bash pass`, `post Bash`, and so on. As today the file is
local, never committed, holds no command text and is written only where
guard rules or a site file apply.

**Holes.** A mark implies others:

| Present | Implies |
|---|---|
| any mark | `site session-start` |
| more `post <tool>` than `pre <tool>` | a `pre <tool>` (a call ran unjudged) |
| `site post-compact` | `site pre-compact` |
| `site subagent-stop` | `site subagent-start` |

`kb check` (area `hooks`) lists each hole per retained session and exits 2.
`guard status` flags `!hole` for the current session. The session-start
packet has one line when the previous session on this clone left a hole,
and no line otherwise. A session with passed `pre` marks, a stop and no
`post` mark at all is reported as a doubt, not a hole: every call may have
failed.

**Self-test.**

```text
$ writfold kb guard selftest
site session-start   ok  writfold <version>
site pre-tool-use    ok  posture=open rules=7 problems=0
site post-tool-use   ok
site subagent-stop   MISSING  not registered in plugins/writfold/hooks/hooks.json
rule publish-gates   UNSEEN   scopes kind tool; the PreToolUse matcher does not show mcp__forge__*
next: reinstall the plugin, then run this again
```

`writfold kb guard selftest [--hooks FILE] [--json]` reads a host's hook
registrations (the plugin's own file by default), runs each registered
command line as it is written with a probe event on stdin, and expects the
probe's answer within the registration's timeout. `kb hook <event>` answers
a probe with one fixed line and writes nothing. Exit 0 when whole, 2 on any
finding.

**First match.** The first time a rule matches in a session the guard log
gets a `matched` entry: rule id, rule digest, session, time, decision. No
command text. `guard log` shows per rule the sessions that matched it out of
the sessions the log covers, and flags an enforcing rule with none as
`!unmatched` (exit 2, as for an audit rule).

**A missing binary.** The SessionStart registration prints one line to the
operator when `writfold` is not on `PATH`. It does not block under `open`.

## Proof obligations

**Kernel.** `census::holes` in `crates/writfold-core`: from the present
marks, the implied marks that are missing.

**Law.** It is `Calculus.Listing.owedOf` (law U over law R) with the implied
marks as the listing and the present marks as the cover. Linked theorems,
all proved: `unnamed_is_owed` (an implied mark nobody left is a hole),
`owed_whole_iff` (no hole exactly when every implied mark is present),
`strangers_cover_nothing` (a mark nothing implies fills no hole). No new
law. One new theorem for the implication table, `implied_is_closed`: an
empty session implies nothing, and every implied mark is implied by a
present one.

**Mutants.** `hole-is-dropped`, `post-implies-nothing`.

**Tested and unproved.** Writing and reading the marks file, the self-test
(it runs programs), the probe line, the log entry, every output.

**Referent.** A hole means: on this clone, for this session, a site that
some other site's mark implies left no mark. It does not mean the site was
not registered; the host may have skipped or killed it.

**Universe.** Sessions that left at least one mark on this clone. A session
in which no hook ran at all is declared out: nothing local can see it, and
the self-test before the session is what covers it. A second host's
sessions are out; its own `kb check` sees them.

**Site.** None of this decides a call. The first-match entry and the marks
are written by the sites and change no decision; a mark or a log line that
cannot be written is said on stderr, as today.

## Design

The marks file keeps its place and its one-`write` rule; lines gain a
leading word. `seen::unseen` becomes a caller of `census::holes`. The probe
is an input key (`"writfold_probe": true`) that `hook::run` answers before
it looks for a KB. The self-test reads only the registration file it is
given; it does not look for a host's settings.

## Compatibility and reversibility

Marks files of earlier versions have no `site` lines and are read as
sessions with no session-start mark; they are dropped from the report by
their age (the retained window). The guard log gains an entry kind; older
readers skip kinds they do not know. Nothing tracked changes.

## Alternatives

- **A requirement word (`sites.whole`) so a stop or delivery rule can refuse
  a session with a hole.** Not proposed yet. It would turn a report into an
  obligation at the place where it matters most, and it is one more word.
  Reopens if holes are reported and left standing.
- **A closed posture by kind of call** (undecided shell and tool calls
  denied, reads open). Declined. The posture already closes the site, and
  the plugin option closes the missing binary. What the field showed is not
  that a closed posture was missing but that an open one failed without a
  sound; this RFC gives it the sound. Reopens with a case where `ask` or
  `deny` was tried and was too wide.
- **Read the host's transcripts to find sessions with no marks.** Declined:
  it ties Core to one host's private files.
- **A heartbeat process.** There is nothing running between hook calls, and
  adding a daemon to watch a hook is more to break.
- **Log every pass.** Unbounded, and it would hold command text. The first
  match per rule and session is bounded by rules times sessions.

## Evidence and tests

Kernel property tests against `owedOf`. Hook tests that leave each hole.
The self-test against the fake harness with: an empty `PATH`, a file with a
registration removed, a matcher narrowed, a required rule broken. Timing
inside the budgets of `docs/guide/hooks.md`.

## Rollout

1. Laws: [#708](https://github.com/writfold-dev/writfold/issues/708).
2. Marks and reports:
   [#716](https://github.com/writfold-dev/writfold/issues/716). The
   self-test: [#717](https://github.com/writfold-dev/writfold/issues/717).
   The missing binary:
   [#718](https://github.com/writfold-dev/writfold/issues/718). The first
   match: [#719](https://github.com/writfold-dev/writfold/issues/719).

The native harness asks every site by construction and denies an undecided
one (`native::policy::judge`), so it needs none of this for itself; its
sessions leave the same marks through the shared site code.

## Unresolved questions

None open.

1. **Owner:** should the guard log's counts be exportable as a small tracked
   summary, so two hosts can be compared? *Answered on 19 December 2026:
   no. The log is local by design; each host runs `guard log`.* The field
   flow's evidence was per host too, and its one cross-host review stopped
   being run.

## Decision log

- 2026-12-19: Drafted from the review in
  [#704](https://github.com/writfold-dev/writfold/issues/704) after reading
  the plugin's registrations, `guard/seen.rs` and `guard/log.rs` on `main`.
  Accepted under the owner's standing policy. Nothing is implemented.
- 2026-12-19: Owner decisions: accepted as written, with no cross-host
  export. A second host is therefore not seen from the first; what closes
  that is that each host reports and refuses for itself, over the same
  tracked rules. The owner also asked that every gap of the review be
  closed and not only reported, which meets the condition this RFC set for
  two things it left out. The requirement word over the census
  (Alternatives, first item) is reopened as
  [#745](https://github.com/writfold-dev/writfold/issues/745)
  (`sites.whole`, read at stop and from Git's hooks, with its own proof
  obligations first). The self-test is run again by the session-start site
  when the binary or the registrations changed
  ([#746](https://github.com/writfold-dev/writfold/issues/746)); a schedule
  and a daemon stay declined.
- 2026-12-19: The requirement word is designed in
  [`sites.whole`](2026-12-19-sites-whole.md). It amends one row of the
  table above: where the host gives a call id, a `post` mark implies the
  `pre` mark of the same call, not one more `pre` by count, so a refused
  or failed call's `pre` cannot stand in for another's
  ([#765](https://github.com/writfold-dev/writfold/issues/765)). `census::holes` is unchanged.
- 2026-12-20: Laws step ([#708](https://github.com/writfold-dev/writfold/issues/708)).
  Design call, made by the proofs builder under the owner's standing policy:
  `census::holes` returns a plain list, deduplicated, in the order the
  listing was built, and is specified by membership laws
  (`holes_mem_iff`: a mark is a hole exactly when it is implied and nobody
  left it), not by a sorted set. Reason: the callers print the holes and
  test membership; nothing needs an order, and a sorted set would add a sort
  kernel and an order proof that no law uses. `post` implies `pre` by
  presence, not by counts (two `post` marks of one tool imply one `pre`),
  which is what `owedOf` over a listing of distinct members says. Tools are
  numbered by the caller; the kernel only compares ids. The universe of the
  link is the sessions that left at least one mark: a session in which no
  hook ran is declared out (the self-test covers it). Proved:
  `holes_spec`, `implied_spec` (each once, none repeated), and the link
  `census_holes_implements` to `owedOf`.
