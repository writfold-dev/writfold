---
rfc: "2026-11-29-run-records"
title: "Law L, passage, and two instances of laws R and U: a run opened once per key, closed on the record, and published"
status: accepted
implementation: not-started
authors:
  - tknawara
created: 2026-11-29
updated: 2026-11-29
issue: "https://github.com/writfold-dev/writfold/issues/241"
milestone: "v0.6.0-dev.38"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Run records

Three changes to the life of a run record: how it is opened, how it is
closed, and whether the record has left the machine it was written on.
The laws and kernels land first (#241 and #242, the first two issues of
v0.6.0-dev.38), with no change to any verb. The verbs are wired after
that milestone's claims run (#243 to #246), in commits that change no
file under `crates/writfold-core/` or `proofs/`. A KB that sets none of
the new keys and passes none of the new flags behaves as it does today,
except for one new session-start line.

The first draft held a fourth change, a lint for a gate command that
cannot run. It moved to
[an unresolved referent is not a `no`](2026-11-29-unresolved-is-not-no.md),
which owns every diagnostic about a gate's `argv`.

## The laws (calculus first)

Three decisions, three laws. One law is new; two are existing laws said
of a new referent and a new universe.

### Law L, passage: new, in `proofs/Calculus/Word.lean`, built on L4 (`Calculus.admit`)

The calculus has `admit` for an operation that passes or takes a rule's
action. It has no word for the *way past*: the waiver, the skip, the
repin, the close of an unfinished run. Each is built, each leaves a
record, and each has its own kernel linked to `admit` or to nothing.
Law L says what they have in common, once.

```lean
/-- How a change to a record's state is answered. -/
inductive Passage where
  | clean      -- every requirement held, or none was asked
  | onRecord   -- the declared way past, taken by name, with its reason
  | refused

/-- Law L: a record changes state cleanly only when every requirement its
policy names holds. The way past is asked for by name, needs a reason and
is never the clean passage. With no policy the change is clean: a declared
exemption, as `open` is for a site. -/
def pass (policy : Option (List Tri)) (past reasoned : Bool) : Passage :=
  if past then (if reasoned then .onRecord else .refused)
  else match policy with
    | none => .clean
    | some reqs => if (Tri.all reqs).admits then .clean else .refused
```

| Law | Doc comment | Kind |
|---|---|---|
| `Calculus.pass_clean_iff` | A change is clean exactly when no way past was asked for and every requirement of the policy holds, or there is no policy. | new |
| `Calculus.unknown_never_clean` | A requirement that could not be told never gives a clean passage. | extends `unknown_never_passes` |
| `Calculus.past_never_clean` | The way past never reads as the clean passage. | new |
| `Calculus.past_needs_reason` | The way past is on the record only with a reason. | new |
| `Calculus.no_policy_is_declared` | The only clean passage over an unmet requirement is under no policy: the exemption is declared, never implied. | mirrors `open_is_declared` |
| `Calculus.pass_refines_admit` | Under a policy and with no way past, a change is clean exactly when `admit` passes. | ties law L to L4 |

### Law R, said of a run (existing: `Calculus.resolve`)

"Which run does this key name" is a referent decision with three
outcomes. `proofs/Calculus/Referent.lean` already lists "a run" among the
referents it is about. The candidates are the open runs that carry the
key, all at one level, each offering itself. No new law; one new link.
Laws that then hold of the kernel: `resolve_nil` (with no candidate there
is no referent), `resolve_one_mem`, `resolve_one_agree` (two that
disagree never give a referent), `resolve_order_free` (no first-listed
winner).

### Law U, said of a clone's records (existing: `Calculus.universal`, `whole_iff_no_remainder`)

`published` is a word that claims all of something: every record in this
clone is on its upstream. Its universe is the clone's KB records. A
record is **judged** (it is on the upstream as last fetched or pushed:
yes; it is not: no), **declared out** (files Git ignores, stashes) or
**left over** (the upstream could not be read). No new law; one new
universe. Laws that then hold: `universal_yes_iff`,
`remainder_never_whole` (an unreadable upstream is never "published"),
`universal_no_of_witness` (one unpublished record is a witness, whole or
not). The empty universe is allowed: a clone with nothing to publish is
published. A branch that tracks no upstream is modelled as holding at
least one unpublished record, its own tip; a branch with no commit yet
is read as `Unreadable`. The link theorem states both.

A second universe lands in the same issue (#242): a bundle's parts
(`delivery.parts_match`, the kernel slice of #188). It is defined by
[outbound completeness](2026-11-27-outbound-remainder.md), slice 2; it
shares this RFC's claims run and nothing else.

### Kernels linked (`proofs/laws.toml`)

| Function | Implements | Link theorem | Laws |
|---|---|---|---|
| `passage.pass` (new module `writfold_core::passage`) | `Calculus.pass` | `pass_implements` | `pass_clean_iff`, `unknown_never_clean`, `past_never_clean`, `past_needs_reason`, `no_policy_is_declared` |
| `runs.keyed` (new) | `Calculus.resolve` | `keyed_implements` | `resolve_nil`, `resolve_one_mem`, `resolve_one_agree`, `resolve_order_free` |
| `guard.require.published_fact` (new) | `Calculus.universal` | `published_implements` | `universal_yes_iff`, `remainder_never_whole`, `universal_no_of_witness` |

`passage.pass` is general on purpose. Closing a run is its first caller.
`plan.skip_check` and `policy.repin.repin_check` (linked to `admit`
today) and the waiver path are candidates to move onto it later, each as
its own proved change; none moves in this RFC.

The laws page is regenerated in the same commit, and `LAW_COVERAGE` keeps
a remainder of zero.

## Proof obligations

### Kernels

```rust
// writfold_core::passage
pub enum Passage { Clean, OnRecord, Refused }
/// `asked`: a policy names requirements; `facts`: what each one is now;
/// `past`: the request takes the way past; `reasoned`: it carries a reason.
pub fn pass(asked: bool, facts: &[Fact], past: bool, reasoned: bool) -> Passage;

// writfold_core::runs
pub enum Keyed {
    New,       // no open run carries the key: create one
    Existing,  // exactly one does: continue it
    Ambiguous, // more than one does: refuse and name them
}
pub fn keyed(open_with_key: usize) -> Keyed;

// writfold_core::guard::require
pub enum Upstream {
    Tracked,    // the branch tracks a remote-tracking ref that exists
    Absent,     // it tracks none, or the one it tracks is gone
    Unreadable, // HEAD is detached, or Git could not be read
}
/// `kb.published`.
pub fn published_fact(upstream: Upstream, ahead: u64, unpublished_files: u64) -> Fact;
```

`pass`:

| `past` | `reasoned` | `asked` | `facts` | Passage |
|---|---|---|---|---|
| true | true | any | any | `OnRecord` |
| true | false | any | any | `Refused` |
| false | any | false | any | `Clean` |
| false | any | true | all `Met` | `Clean` |
| false | any | true | otherwise | `Refused` |

`published_fact`, first row that applies:

| Condition | Fact |
|---|---|
| `unpublished_files > 0` | `Unmet` |
| `Tracked` and `ahead > 0` | `Unmet` |
| `Absent` | `Unmet` |
| `Unreadable` | `Unknown` |
| `Tracked`, both counts zero | `Met` |

### Theorems

`proofs/Writfold/Passage.lean`: `pass_spec` (the table);
`no_policy_unchanged` (`pass(false, fs, false, r) = Clean`: a KB without
the policy closes as today); `clean_needs_met`; `unknown_never_clean`;
`past_needs_reason`; `past_never_clean`.

`proofs/Writfold/Runs.lean`: `keyed_spec`; `keyed_new_iff_none`;
`ambiguous_never_chooses`.

`proofs/Writfold/Guard.lean`: `published_spec`; `published_met_iff`
(`Met` exactly when `Tracked` and both counts are zero);
`unpublished_is_witness` (a file count above zero is `Unmet` whatever
the upstream); `no_upstream_never_published`; `unreadable_never_met`.

### Mutants

| Mutant | Breaks |
|---|---|
| `pass-ignores-policy`: `pass(true, unmet, false, _) = Clean` | `pass_spec`, `clean_needs_met`, `pass_implements` |
| `past-without-reason` | `past_needs_reason` |
| `past-reads-clean` | `past_never_clean` |
| `keyed-first-wins`: two or more is `Existing` | `keyed_spec`, `ambiguous_never_chooses`, `keyed_implements` |
| `ahead-ignored`: `Tracked` with `ahead > 0` is `Met` | `published_met_iff` |
| `no-upstream-met` | `no_upstream_never_published` |
| `unreadable-met`: `Unreadable` with zero files is `Met` | `unreadable_never_met`, `published_implements` |

The shipped mutant `admits-unknown` must also break
`unknown_never_clean`; its `broken` set gains that theorem.

### Model

`spec/RunKey.tla`, written and run before the key is wired: two writers
and one key in one clone, with crash points between the read, the staged
directory and the rename; a `Merge` action for two clones. Invariants
`OneOpenPerKeyPerClone` and `NeverChoosesBetweenTwo`. Mutant `NoRecheck`
must violate the first.

### Tested and unproved

- Reading and writing `key` in the run's sidecar, and finding the open
  runs that carry a key. Kill tests of the write as for every write plan.
- The check-and-create under the write lock, with a two-process test.
- Reading `.writfold/runs.toml`, with `kb lint` diagnostics.
- Gathering the facts for `close_requires`: the code guard rules use
  today (`guard/require.rs`).
- Counting `ahead` and unpublished files; the session-start line's text.

### Referents, universes, sites

Rows for the [claims register](../guide/assurance.md#claims-register):

| Word | Referent (chosen by) | Universe | Remainder printed as |
|---|---|---|---|
| `published` | this clone's KB against the upstream its `HEAD` branch tracks, as last fetched or pushed (the branch's own tracking configuration; never a remote's name) | commits reachable from `HEAD` and not from the upstream ref; KB input paths Git lists as modified, added, deleted or untracked | `other branches: N`; files Git ignores and stashes are declared out; an upstream that cannot be read is said, not skipped; what the remote received since the last fetch is not known, and the line gives the fetch time |
| `closed` (clean) | one run (the run named) | every requirement in `close_requires` | each unmet requirement with its `next:` |
| the run a key names | the open runs carrying the key (`runs.keyed`) | every run directory the run list reads; a directory it cannot read is the run list's own remainder (#98) | `!duplicate-key`; the refusal names each run |

Site: closing a run is a fifth place evidence is consulted, beside the
four in [agents](../guide/agents.md#where-evidence-is-consulted). Its
posture without a policy is "closed as asked", declared by
`no_policy_is_declared`.

## Summary

1. `checkpoint --new-run --key K` opens a run for a key, or continues the
   one open run that already carries it. Two open runs with one key are
   never chosen between.
2. A run policy file, `.writfold/runs.toml`, may say
   `close_requires = [...]`. `status RUN --set closed` is then refused
   while a requirement is unmet or unknown. `--incomplete --note TEXT`
   closes anyway and records what was owed.
3. `status --set closed --idle AGE` closes, in one reviewed step, the
   idle runs a single close would close clean. It needs `close_requires`.
4. Session start says what the KB clone holds that is on no other
   machine, and a requirement `kb.published` lets a stop rule or a guard
   rule ask for it.

Writfold still never stages, commits or pushes, and still closes no run
on its own.

## Motivation

Reported from a week of daily agent work on v0.6.0-dev.31:

- Four runs for one proposal were opened within 40 seconds.
- 69 runs sat open over seven days.
- A run was closed over a gate that could not run: its `argv` named a
  shell builtin, so the check could not start and stood `unknown`.
- A cloud host held 29 run records (191 files) that were never committed
  or pushed, for weeks. Nothing said so.

Checked on `main@8ec04f20`:

- `--new-run` always makes a new id from the time, the process id and a
  salt (`write/run.rs:158-186`).
- Closing writes `state`, `closed` and `closed_note` and judges nothing
  (`write/status.rs:136-180`). The note about an incomplete plan is
  printed only when the run has a plan (`plan/mod.rs:265-292`); a run
  with no plan and an `unknown` gate closes with no remark.
- `kb lint` reads files only (`docs/guide/errors.md:91`).
- The session-start line is printed only when the branch is behind:
  `hook/remote.rs:27` returns nothing when `behind == 0`, although
  `KbUpstream.ahead` is already counted (`kb_upstream.rs:19`).

The last item is the mission's own failure case: a cold session on
another machine cannot answer from records that never left the first.

## Behaviour

### One open run per key

```text
$ writfold kb checkpoint --new-run --key proposal/2026-11-28-ledger-retry --project harbor --task "Retry ledger connections" --note "start"
run run-20261129T091500Z-4c1e2a [open] Retry ledger connections key=proposal/2026-11-28-ledger-retry @runs/run-…/manifest.json:8 !current
$ writfold kb checkpoint --new-run --key proposal/2026-11-28-ledger-retry --project harbor --task "Retry ledger connections" --note "start"
run run-20261129T091500Z-4c1e2a [open] Retry ledger connections key=proposal/2026-11-28-ledger-retry @runs/run-…/manifest.json:8 !current
# note: run run-20261129T091500Z-4c1e2a is already open for this key; no run was created
```

- The key is one line of 1 to 200 characters with no control character,
  compared byte for byte. It is written to the sidecar as `key`.
- **None open:** the run is created, as today, with the key.
- **One open:** no run is created. That run becomes the current run of
  this session and work tree. The note is appended as a checkpoint entry
  unless the last entry already holds it. Exit 0.
- **Two or more open** (two clones each opened one, then merged):
  refused, exit 3, naming each.
- A closed run with the key does not count. A note names it.
- `runs --key K` lists the runs with a key. Run rows and `--json` carry
  `key` when it is set.
- Without `--key`, when an open run has the same project and the same
  task text, a note says so and names `resume RUN --here`.

### A close judged when the policy asks

```toml
# .writfold/runs.toml
schema = "writfold-run-policy/1"
close_requires = ["gates.met"]
```

`close_requires` takes `gates.met`, `gate:<id>`, `step.met` and
`step.settled`, with the meanings they have in a guard rule. So an empty
gate set is not met, and a gate that could not run is not met. It refuses
`run.current`, `saw:` and `kb.published`: a close must read the same on
every clone.

```text
$ writfold kb status run-… --set closed
writfold kb: refused: run run-… is not closed: close_requires (@.writfold/runs.toml:2) owes: gate unit [unknown] the check could not start: `cd` is a shell builtin; next: fix argv in .writfold/gates/unit.toml, or writfold kb gate waive unit --reason TEXT --by WHO; or close it as unfinished: writfold kb status run-… --set closed --incomplete --note TEXT
```

- `--incomplete --note TEXT [--by WHO]` is the way past (law L). The
  sidecar records `closed_incomplete: true` and `closed_over: [...]`.
  `runs`, `resume` and the session-start inbox show such a run as
  `[closed] … closed incomplete: owing gate unit [unknown] (note)`.
  `--incomplete` without a note is refused.
- Without `.writfold/runs.toml`, `--set closed` is unconditional as
  today. Two additions: the closing note also names unmet gates of a run
  with no plan, and `--incomplete --note` is accepted and recorded.
- `kb policy` lists the file and counts it in the policy identity.
- A run held by a filing that does not read (`invalid=N`) is not clean
  under `gates.met`. The refusal's `next:` then names
  `writfold kb gate set-aside FILE --reason TEXT --by WHO`
  ([set aside on the record](2026-11-29-set-aside-on-the-record.md),
  #240), which is on main before this is wired.



### Closing idle runs in one step

```text
$ writfold kb status --set closed --idle 14d --note "idle 14d, requirements met" --dry-run
would close run-A [open] idle: 21d since 2026-11-08T14:02:11Z (gate receipt)
would close run-B [open] idle: 16d since 2026-11-13T09:40:00Z (checkpoint)
skip        run-C [open] idle: 30d …; owes: gate unit [stale]; next: writfold kb gate run unit
# note: dry run; nothing was written
# coverage=complete idle=3 would-close=2 skipped=1
```

- The rows are those `runs --idle AGE [--project P]` lists.
- Each is closed only when `passage::pass` answers `Clean` for it now. A
  run that owes something is skipped and shown with what it owes.
  `--incomplete` is refused with `--idle`. No new kernel.
- It needs `close_requires`. Without a run policy every close is clean by
  `no_policy_is_declared`, and closing every idle run at once is not
  offered.
- Each run is its own write plan. `runs` stays a read verb.

### What this clone has not published

Session start, after the behind-remote line and under the same rule
(local refs only, never a fetch):

```text
KB has 12 commits not on origin/main and 191 uncommitted files (29 run directories never committed); they exist on this machine only until you commit and push. Oldest: run-20261102T081200Z-9a41c7, created 2026-11-02
```

- Printed when `published_fact` is `Unmet`. For `Absent`:
  `KB branch main tracks no upstream: 31 commits and 4 uncommitted files exist on this machine only`.
  For `Unknown` nothing is printed, as the behind line does today.
- A KB with no remote at all prints nothing unless a rule asks for
  `kb.published`.
- "Oldest" is the oldest uncommitted run's `created` stamp, else the
  committer date of the oldest unpublished commit. No push time is
  claimed: Git records none that every clone keeps.
- `other branches: N` is appended when local branches hold commits on no
  remote-tracking ref.
- The reader's end of the same fault is `!dangling`
  ([an unresolved referent is not a `no`](2026-11-29-unresolved-is-not-no.md),
  #239): a row committed without the file it cites. This line counts
  what never left the writer; that flag names it where it is read.

The requirement, in a stop rule or a pre-tool-use rule:

```toml
# .writfold/guards/publish-before-stop.toml
schema = "writfold-guard-rule/1"
id = "publish-before-stop"
event = "stop"
require = ["kb.published"]
action = "block"
limit = 1
description = "commit and push the KB before ending"
```

There is no Stop output without a rule.

### What an existing setup can notice

- After the calculus slice: nothing.
- After the wiring: one new session-start line, when the clone is ahead
  of its upstream or has uncommitted KB files.
- New: `--key`, `runs --key`, `key` in rows and JSON; `--incomplete`;
  `--idle` on `status --set closed`; `.writfold/runs.toml`; the
  requirement `kb.published`; `closed_incomplete` and
  `closed_over` in the sidecar.
- Nothing is refused that was allowed, unless `.writfold/runs.toml`
  exists.

## Design

- **The key and the write lock.** "No open run carries the key" is read
  when the plan is made and checked again under the KB write lock before
  the run directory is renamed into place (`write/mod.rs:97`).
- **Across clones** nothing can be exclusive. After a merge both runs are
  listed, flagged `!duplicate-key`, and `keyed` refuses rather than
  choose (`resolve_one_agree`).
- **The sidecar keeps what it does not know.** `write/status.rs:160-169`
  rewrites the sidecar from a fixed list of keys, so today a close would
  drop `key`. The rewrite carries every key it read.
- **`close_requires` is read at close time**, like a guard rule, and is
  not part of a run's policy pin. It joins `kb policy`'s identity.
- **Session start cost.** The upstream read is the `for-each-ref` already
  made. If session start takes no `git status` today, this adds one and
  must stay inside the latency budget of #222. The line is skipped, not
  delayed, when the deadline is near.

## Compatibility and reversibility

- An older binary ignores `key` when reading, and drops it when it closes
  the run; the run is then closed and unkeyed, which is safe.
- An older binary does not read `.writfold/runs.toml` and closes
  unconditionally. A team that depends on the refusal rolls the release
  out first.
- An older binary refuses a guard rule with `kb.published` as an unknown
  requirement: skipped and reported, or undecided under a posture.
- Deleting `.writfold/runs.toml` restores unconditional closing.

## Alternatives

- **`close_requires = ["no-unknown"]`** (as asked). A new word beside a
  vocabulary that already says it and is already linked to the calculus
  (`guard.gates_fact`, `Calculus.Tri.all`).
- **`--force --reason`.** Kept in substance as `--incomplete --note`: by
  law L the way past is named and reasoned.
- **A kernel for closing alone** (`runs.close`, the first draft). It
  would have been the fourth private kernel for one idea. `passage.pass`
  is the idea.
- **Refuse every close of a run that owes something, with no key.**
  Changes a documented behaviour for every existing KB.
- **`runs --idle AGE --close`** (as asked). A read verb that writes
  tracked files. The write lives on `status --set closed`.
- **Close runs automatically after an age.** Writfold records and never
  schedules; an age deciding a state is the clock rule held in #45.
- **Print "last push N days ago".** Git keeps no push time every clone
  has.
- **Have Writfold commit or push.** Against the write rule.

## Evidence and tests

- The calculus builds, the axiom audit passes, the laws page is
  regenerated, `LAW_COVERAGE` has no remainder; claims with the mutants
  above; `spec/RunKey.tla` run by hand and recorded in
  [assurance](../guide/assurance.md#model-checked).
- `run_key.rs`, `run_close.rs`, `run_close_idle.rs`, `kb_diagnostics`,
  `kb_hook.rs`, `guard.rs`: as listed in #243 to #246.
- Guides: [feeding back](../guide/feeding-back.md),
  [run graph](../guide/run-graph.md), [hooks](../guide/hooks.md),
  [policy](../guide/policy.md), [errors](../guide/errors.md),
  [json](../guide/json.md), [adopting](../guide/adopting.md), changes.md.

## Rollout

1. **v0.6.0-dev.38, #241 (law and kernels):** law L in
   `proofs/Calculus/Word.lean`; `passage.pass`; `runs.keyed` linked to
   `Calculus.resolve`; `spec/RunKey.tla`.
2. **v0.6.0-dev.38, #242 (law and kernels):** `published_fact` linked to
   `Calculus.universal`, with the bundle's parts (#188's kernel slice).
3. **v0.6.0-dev.38, after its claims run:** #243 (session start's line
   and `kb.published`), #244 (`--key`), #245 (`close_requires`,
   `--incomplete`), #246 (`--idle`; droppable).

Step 3 touches no file under `crates/writfold-core/` or `proofs/`.

## Unresolved questions

1. **Owner, for review:** `close_requires` makes closing a place where a
   policy can refuse. The guide said "closing stays unconditional"
   (v0.6.0-dev.3). *Default: built as opt-in; with no file nothing
   changes (`no_policy_is_declared`).*
2. **Owner, for review:** the session-start line appears for every KB
   that is ahead or has uncommitted files. *Default: print it; one line,
   no switch.*
3. A policy key that makes `--new-run` without `--key` a refusal.
   *Default: not built until a team asks.*
4. Moving `plan skip`, `plan repin` and the waiver onto `passage.pass`.
   *Default: not in this RFC; each is its own proved change, and #102's
   backlog is the place to schedule them.*

## Decision log

- 2026-11-29: drafted from asks 4 and 5 of the field feedback on
  v0.6.0-dev.31, after checking each claim against `main@8ec04f20`.
  Accepted under the owner's standing acceptance of 21 November 2026; not
  yet reviewed by the owner. Changed from the asks: `gates.met` in place
  of a new `no-unknown` word; `--incomplete --note` in place of
  `--force --reason`; the bulk close on `status`, not on `runs`; the
  oldest unpublished record's date in place of a push time.
- 2026-11-29: restructured on the owner's direction that the calculus
  comes first: law L stated once and a general `passage.pass` in place of
  a kernel for closing alone; the key as an instance of law R and
  `published` as an instance of law U; all three in a milestone ahead of
  the wiring.
- 2026-11-29: groomed with the plan for the same team's follow-up
  report. The lint for a gate command that cannot run moved to
  `2026-11-29-unresolved-is-not-no`, which found that an `&&` element
  records `pass` and makes it a definition error. A close refused over a
  filing that does not read names `gate set-aside`. The laws and kernels
  are the first two issues of v0.6.0-dev.38 (#241, #242), and the wiring
  follows that milestone's claims run (#243 to #246).
