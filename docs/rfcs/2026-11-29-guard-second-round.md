---
rfc: "2026-11-29-guard-second-round"
title: "Law S, extended: which rules judge an event, existential words at the guard, and a requirement that never holds"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-11-29
updated: 2026-11-29
issue: "https://github.com/writfold-dev/writfold/issues/229"
milestone: "v0.6.0-dev.33"
supersedes: []
superseded_by: []
blocked_on:
  - "2026-11-27-session-ledger"
---

# RFC: The guard, second round

Under law S of
[referents, remainders and sites](2026-11-27-referents-remainders-sites.md)
and on top of [guard check and posture](2026-11-27-guard-check-and-posture.md).
It amends the kernel of the [session ledger](2026-11-27-session-ledger.md)
(#186) before that kernel is written, so that one law covers `agents`,
`repos`, `spawns`, `@declared`, `saw:` and `invocation.prepared`. The
laws and kernels land first (#229, in v0.6.0-dev.33, ahead of the ledger),
with no change to any verb. The rule words are wired afterwards (#186 in
v0.6.0-dev.34; #247 to #250 in v0.6.0-dev.39, a milestone that changes no
file under `crates/writfold-core/` or `proofs/`). A KB whose rules use
none of the new words decides every call as it does today.

## The laws (calculus first)

### Law S, extended: which rules judge an event. New, in `proofs/Calculus/Site.lean`

`Site.decide` says what a site answers once the rules were judged. No law
says which rules judge an event. Today that is `scope::in_scope` over a
repository name (`writfold-kb/src/guard/require.rs:182`), and #186 plans a
second matcher for `agents`. Both take booleans, so neither can say "the
repository could not be read" or "the harness did not report an actor".

```lean
/-- Whether a rule judges an event, from what its scope says of the
event: `included` (some entry takes it) and `excluded` (some `!` entry
does). A rule is left out only on a told answer; a doubt keeps the rule. -/
def Site.applies (included excluded : Tri) : Bool :=
  !(included == .no || excluded == .yes)
```

| Law | Doc comment | Kind |
|---|---|---|
| `Calculus.skip_needs_told` | A rule is left out only when its scope is told not to take the event, or told to exclude it. | new |
| `Calculus.doubt_keeps_rule` | A scope that could not be told never leaves a rule out. | extends `Tri.unknown_never_admits` to a rule's scope |
| `Calculus.excluded_never_applies` | An exclusion that holds leaves the rule out, whatever else is listed. | new |
| `Calculus.applies_told` | Over told answers a rule judges an event exactly when some entry takes it and no `!` entry does. | new; the rule `scope::covers` has today |

### Existential words at the guard (existing: `Calculus.search`, `Account.lean`)

`search` is the calculus's word for "some member exists" ("saw",
"found"): a witness is enough; saying there is none needs the whole
universe. Three shipped kernels implement it (`delivery.guard_any`,
`pin.nothing_found`, `graph.plan`). Three more words at the guard are
the same law said of new universes. No new law.

- **`saw:`** (#186): some line of the session's ledger matches. Universe:
  the ledger's lines. Laws: `search_yes_iff`, `absence_needs_whole`.
- **`@declared`**: some remote of this repository is at a declared URL.
  Universe: the clone's remotes. A clone whose remotes cannot be read is
  not "undeclared": by `absence_needs_whole` it is unknown, and by
  `doubt_keeps_rule` the rule still judges the call.
- **`invocation.prepared:<profile>`**: some invocation of that profile,
  in the current run and at its current step, has no report yet.
  Universe: the run's invocation records. Records that could not all be
  read never say "none is prepared" (`absence_needs_whole`): the fact is
  unknown, and the matched rule takes its action.

What the ledger holds is of class `reported` (`Calculus.Event.cls`), and
`reported_never_met` already says no policy takes it. An invocation
record is tracked text, not a ledger line: `invocation.prepared` reads no
ledger.

### A requirement that never holds (existing: L4, `Calculus.admit`; one new corollary in `Word.lean`)

```lean
/-- A requirement that does not hold: the operation never passes. -/
theorem no_never_passes (a : Action) {reqs : List Tri} (h : .no ∈ reqs) :
    admit a reqs ≠ .pass
```

It follows from `admit_pass_iff` and sits beside `unknown_never_passes`.
`never` is the requirement whose fact is always `no`. An empty
requirement list is not the same thing: in the calculus `admit` over no
requirements passes, so `require = []` stays refused.

### Kernels linked (`proofs/laws.toml`)

| Function | Today | After | Link theorem | Laws |
|---|---|---|---|---|
| `account.search` (new, beside `account.whole`) | none | linked: `Calculus.search` | `search_implements` | `search_yes_iff`, `absence_needs_whole` |
| `guard.require.saw_fact` (#186) | not written | linked: `Calculus.search`, through `account.search` for a ledger that reads | `saw_fact_implements` | `search_yes_iff`, `absence_needs_whole` |
| `guard.applies` (#186, amended to take facts) | not written | linked: `Calculus.Site.applies` | `applies_implements` | `skip_needs_told`, `doubt_keeps_rule`, `excluded_never_applies`, `applies_told` |
| `guard.decide` | linked: `Calculus.admit` | the link gains `Calculus.no_never_passes` | `decide_implements` (unchanged) | + `no_never_passes` |

No kernel is added for `never`, for `@declared`, for `repos`, for
`spawns` or for `invocation.prepared`: `never` is a constant fact handed
to `guard.decide`; `@declared` is `account.search` handed to
`guard.applies`; `spawns` is one more scope key whose two told answers go
to `guard.applies`; `invocation.prepared` is `account.search` handed to
`guard.decide` as a requirement fact. One law for each class, and no
kernel for each rule word.

## Proof obligations

**Kernel.**

```rust
// writfold_core::account
/// A word that claims some member exists: a witness is enough; saying
/// there is none needs the whole universe.
pub fn search(whole: bool, found: bool) -> Fact;

// writfold_core::guard::require (#186, unchanged in shape)
pub fn saw_fact(ledger: Ledger, current: bool, stale: bool) -> Fact;

// writfold_core::guard (#186's `applies(listed, included, excluded)`, amended)
/// Whether a rule judges an event. A rule with no scope key is
/// `applies(Met, Unmet)`.
pub fn applies(included: Fact, excluded: Fact) -> bool;
```

`applies` is false exactly when `included` is `Unmet` or `excluded` is
`Met`.

**Theorems:**

- `proofs/Writfold/Account.lean`: `search_spec`.
- `proofs/Writfold/Guard.lean`:
  - the seven of #186 for `saw_fact` (`saw_fact_spec`, `saw_met_iff`,
    `absence_needs_whole`, `unreported_never_quiet`, `stale_never_meets`,
    and for `applies`: `applies_spec`, `no_agents_unchanged`, the last now
    stated as `applies(Met, Unmet) = true`);
  - `saw_is_search`: for a ledger that is `Whole` or `Partial`,
    `saw_fact(l, c, s) = search(l is Whole, c)`;
  - `skip_needs_told`, `doubt_keeps_rule`, `excluded_never_applies`;
  - `decide_never`: for every action and every list of facts that holds
    `Unmet`, `decide(true, action, facts)` is not `Pass`.
- `proofs/Writfold/Scope.lean`: `repos_agree_with_covers`: for every list
  of name patterns and every name, `scope::covers(patterns, name)` equals
  `applies(inc, exc)`, where `inc` and `exc` are the told answers "some
  pattern without `!` matches" and "some `!` pattern matches" (by the
  proved `scope::segments`). An existing rule file decides as before.
  `scope::covers` is order-free (`core/src/scope.rs:182-196`), which is
  what makes this provable.
- Corollaries, stated for the guide: `sole_selector_iff_declared` (with
  the one entry `@declared` and remotes that read, the rule applies
  exactly when the repository is declared) and
  `unread_remotes_keep_rule`.

**Mutants:**

| Mutant | Breaks |
|---|---|
| `search-partial-no`: `search(false, false) = Unmet` | `search_spec`, `search_implements`, `saw_is_search` |
| `skip-on-doubt`: `applies(Unknown, _) = false` | `doubt_keeps_rule`, `applies_implements` |
| `applies-ignores-exclusion` (#186) | `applies_spec`, `excluded_never_applies` |
| `partial-unmet`, `unreported-unmet`, `stale-meets` (#186) | `saw_fact_spec` |

`decide_never` needs a mutant that breaks it. If no shipped mutant of
`guard.all_met` does, add `unmet-admits` (an `Unmet` fact is skipped).

**Model.** A small TLA+ module for the ledger's append and cut line,
before #186 is wired (the session-ledger RFC says none is needed; the
triage of 28 November asked for one, and the repair race was found that
way).

**Tested and unproved:**

- Reading `@declared` and `!@declared` in `repos`, `never` in `require`,
  with `kb lint` diagnostics.
- Whether a remote is at a declared URL: the comparison naming step 2
  already uses ([hooks](../guide/hooks.md#how-repos-names-a-repository)).
- Building `inc` and `exc`; mapping `never` to `Fact::Unmet` (a kill
  test: mapping it to `Met` fails).
- The ways table and its JSON. Tested by running each printed command.
- Reading `spawns` and `invocation.prepared:<profile>`, with `kb lint`
  diagnostics; finding a prepared invocation with no report (the state
  `resume` already derives as `prepared`), and whether every invocation
  record of the run was read. A kill test: handing `account::search` a
  whole universe for a record directory that could not be listed fails.

**Referent, universe, site.**

- Referent of `@declared`: the repository a matched command acts on,
  resolved as today; declared or not is read from tracked text.
- Universe of `@declared`: the clone's remotes. Remainder: remotes that
  could not be read, said in the refusal ("cannot tell whether this
  repository is declared").
- Referent of `invocation.prepared:<profile>`: the current run of the
  judged session and work tree, at its current step. Universe: that
  run's invocation records. Remainder: records that could not be read,
  said in the refusal ("cannot tell whether an invocation of reviewer is
  prepared").
- Site: the guard site. Its posture is unchanged.

## Summary

1. **`repos = ["@declared"]`.** A rule can apply only to repositories the
   KB declares (`.writfold/repos/`).
2. **`require = ["never"]`.** A matched rule always takes its action.
   With `action = "ask"` it is "a person decides this call"; with
   `agents` (#186) it is "this call is not for these actors". The guides
   already describe such a rule; today it cannot be written.
3. **Ways past as data.** `guard check --json` says, for each thing a
   refusal owes, the way past, who it is for and the record it leaves.
   `guard status --ways` lists the table for the whole KB. Each way that
   sets an obligation aside is a passage `onRecord` in the sense of law L
   ([run records](2026-11-29-run-records.md)); the table is data, not a
   decision.
4. **A spawn waits for a prepared invocation.** `require =
   ["invocation.prepared:<profile>"]`, on a rule selected by `spawns =
   ["<type>"]`, refuses a harness spawn of that agent type until the run
   holds a prepared invocation of the profile with no report yet. The
   worker's report can then be bound; a report with no invocation never
   grounds.

The text a refused agent reads does not change for any existing rule.

## Motivation

Reported from a week of daily agent work on v0.6.0-dev.31:

- A scratch clone of a gist matched `repos = ["*", …]` and was guarded as
  work.
- The sanctioned way past a guard is prose in a guide. The team's agent
  tried it and was refused by the harness's own permission classifier, so
  two layers disagreed about one policy.
- 13 of 13 advisory nudges were ignored; every block was obeyed.
- From the same team's follow-up (ask 3): their reviewer is started by
  the harness's own spawn tool. Nobody prepared an invocation, so its
  report binds to nothing, and they learn that at `gate cover`, after the
  reviewer ran. They asked for `agent prepare --adopt-spawn`: an
  invocation recorded from the `spawn` event afterwards.

Checked on `main@8ec04f20`:

- `repos` takes names with `*` and `!` only (`guard/rule_lists.rs:69-81`).
- `require` needs at least one requirement (`defs/fields.rs:234`), and
  each is a fact about the run. So "always ask before `gate attest`" is
  not expressible. [Policy](../guide/policy.md) ("Approval by a person")
  and [adopting](../guide/adopting.md) §3 describe such a rule, and no
  test exercises one.
- `guard check --json` carries `owes` per rule and no way past. The table
  of ways is in [hooks](../guide/hooks.md#past-a-guard), as prose.
- When the repository a command acts on cannot be located, the rule is
  not skipped (`guard/require.rs:175-180`). That is `doubt_keeps_rule`,
  held today by a `match` arm and no theorem.
- `deliver prepare --invocation` refuses an id the run has no record of
  (`agents.md:221`), and a `delivery:` reference grounds only when it
  passes `invocation.bound` (`core/src/ground.rs:35-41`). Preparing
  first and handing the package to the harness's own spawn works on main
  today; nothing refuses the spawn that skipped it.

## Behaviour

### `@declared`

```toml
# .writfold/guards/commit-needs-gates.toml
schema = "writfold-guard-rule/1"
id = "commit-needs-gates"
event = "pre-tool-use"
commands = ["git commit", "git push"]
repos = ["@declared", "!dotfiles"]
require = ["run.current", "gates.met"]
action = "deny"
```

- `@declared` takes a repository when one of its remotes is at the URL of
  a repository the KB declares. `!@declared` leaves those out.
- Entries combine as they do today: a repository is taken when some entry
  without `!` takes it and no `!` entry does.
- A name pattern may no longer start with `@`.
- `guard status` shows, per rule, how many declared repositories it takes.
- A gist, a scratch clone or a fork at an undeclared URL is not taken.

### `never`

```toml
# .writfold/guards/waive-is-for-a-person.toml
schema = "writfold-guard-rule/1"
id = "waive-is-for-a-person"
event = "pre-tool-use"
commands = ["writfold kb gate waive", "writfold kb gate attest", "writfold kb plan skip", "writfold kb plan repin"]
require = ["never"]
action = "ask"
description = "a person decides a waiver, an attestation, a skip or a repin"
```

```text
writfold guard rule waive-is-for-a-person (a guard, not enforcement): a person decides a waiver, an attestation, a skip or a repin; this rule always asks (rule: .writfold/guards/waive-is-for-a-person.toml)
```

- `never` may stand alone or beside other requirements.
- With `agents` (#186): `agents = ["*", "!reviewer"]`, `require =
  ["never"]`, `action = "deny"` on `writfold kb gate cover review` reads
  "only the reviewer covers the review checklist".
- Refused on a `stop` rule (`value.unmeetable`).
- `kb lint` warns (`policy.always-deny`) for `never` with `action =
  "deny"` and no `agents`, `repos` or `paths`.
- `mode = "audit"` works as for any rule.

### A spawn waits for a prepared invocation

```toml
# .writfold/guards/reviewer-is-prepared.toml
schema = "writfold-guard-rule/1"
id = "reviewer-is-prepared"
event = "pre-tool-use"
spawns = ["reviewer"]
require = ["invocation.prepared:reviewer"]
action = "deny"
description = "prepare the reviewer's invocation before spawning it"
```

```text
writfold guard rule reviewer-is-prepared (a guard, not enforcement): prepare the reviewer's invocation before spawning it; owes: run run-… holds no prepared invocation of reviewer without a report at change#1/review; next: writfold kb agent prepare reviewer --input FILE --out DIR --for review.errors
```

- `spawns` takes patterns over the agent type of an event of kind
  `spawn`, with `*` and `!` as in `repos`. A rule with `spawns` judges
  spawn events only. A rule without it is unchanged.
- `invocation.prepared:<profile>` is met when the current run holds an
  invocation of that profile, at the run's current step, with no report
  delivered against it yet. It is judged from tracked text; the session
  ledger is not read. Once the report is delivered, the next spawn is
  refused again.
- It is unknown, and says so, when the run's invocation records could
  not all be read or there is no current run.
- Not built: `agent prepare --adopt-spawn`. A spawn event is a fact of
  class `reported`. An invocation written from it after the work would
  carry it into `invocation.bound`, a mechanical pass
  (`class_never_promoted`), and what the record binds (the closure in the
  package, the input's digest, the step) never reached that worker.

### Ways past as data

`guard check --json`: each judged rule object gains `way_past`:

```json
{"id": "commit-needs-gates", "decided": "deny", "owes": ["gate unit [stale]"],
 "way_past": [
   {"for": "gate unit [stale]", "actor": "agent", "kind": "meet",
    "command": "writfold kb gate run unit", "record": "runs/<run>/gates/"},
   {"for": "gate unit [stale]", "actor": "person", "kind": "waive",
    "command": "writfold kb gate waive unit --reason TEXT --by WHO", "record": "runs/<run>/statements/"}
 ]}
```

| The refusal names | Ways |
|---|---|
| a gate that is open, stale, failed or unknown | `meet` (agent): the gate's `next:`. `waive` (person), only when the gate's `accept` takes a waiver |
| no current run, or a closed one | `meet` (agent): `writfold kb checkpoint --new-run …` |
| an undefined gate, or no gate owed | `edit` (person): the gate file to define, or `repos` in the rule |
| "cannot tell which repository" | `meet` (agent): the command with the directory written literally |
| a KB that cannot be read, or a rule that matches what it should not | `edit` (person): `mode = "audit"` in the rule file |
| `never` with `ask` | `approve` (person): no command; the harness asks |
| `never` with `deny` | none |
| `saw:` (#186) | `meet` (agent): the call that would be reported |
| `invocation.prepared:<profile>` | `meet` (agent): `writfold kb agent prepare <profile> …` |

`actor` is who the way is for, as this table declares it. Writfold does
not know who runs a command.

`writfold kb guard status --ways [--json]` prints the table for the KB,
with the fixed list of commands that set an obligation aside, each
`actor: person`: `gate waive`, `gate attest`, `gate set-aside`
([set aside on the record](2026-11-29-set-aside-on-the-record.md)),
`plan skip`, `plan repin`, `deliver waive`, `deliver withdraw`,
`status --set closed --incomplete`, `guard record` (#186), and edits
under `.writfold/guards/`,
`.writfold/gates/` and `.writfold/runs.toml`.

Two recipes use it: `docs/guide/recipes/person-verbs.sh` prints
`never`/`ask` rules for that list, and
`docs/guide/recipes/claude-permissions.sh` prints the `permissions.ask`
block for `.claude/settings.json`.

### What an existing setup can notice

- After the calculus slice: nothing.
- After the wiring: nothing in the decision of any existing rule. New:
  `@declared`, `!@declared`, `never`, `spawns`,
  `invocation.prepared:<profile>`; `way_past`; `guard status --ways`;
  two lint diagnostics. A repository name pattern starting with `@` is
  refused. The refusal text shown to an agent is byte-identical for
  existing rules.

## Design

- `rule_lists.rs` `repos` parses each entry into a name pattern or the
  selector. `guard/require.rs` `judged` computes `inc` and `exc` as facts
  and calls `guard::applies`. `agents` (#186) and `paths` use the same
  call.
- `Require` gains `Never`, mapped to `Fact::Unmet`.
- `Require` gains `Prepared(profile)`: `guard/require.rs` counts the
  run's prepared invocations of the profile that have no report and
  calls `account::search(read, found)`. A rule gains `spawns`, read as
  `repos` is.
- The ways table is one module (`guard/ways.rs`) read by `check.rs`,
  `status.rs` and a test that checks the guide's table against it.
- No file is written and no protocol changes beyond #186's ledger.

## Compatibility and reversibility

An older binary accepts `@declared` as a name pattern (it holds no `/`,
`guard/rule_lists.rs:74`), matches no repository with it, and so the rule
silently never applies there. This is the one unsafe direction.
Mitigation: a rule that uses a new word is listed in `required` of
`.writfold/guards.toml` only after every machine has the release, and
the release note says so first. An older binary refuses `never` and
`invocation.prepared:…` as unknown requirements, and `spawns` as an
unknown key. Removing the words restores today's rules.

## Alternatives

- **Put the waive command in the denial.** An agent that is refused would
  be told how to excuse itself. The data goes to `--json` and to the
  people who write harness rules.
- **Allow `require = []`.** `admit` over no requirements passes; an empty
  list meaning "always act" would be the opposite reading of the same
  syntax.
- **A kernel per word** (`guard::require::never()`, a `declared` matcher,
  a second `applies` for repositories; the first draft). Three functions
  where two laws and one existing link do.
- **Keep #186's `applies(listed, included, excluded)` over booleans.** It
  cannot say "the harness reported no actor" or "the remotes did not
  read", and would decide them by whatever the caller defaults to.
- **`repos = ["declared"]`** (as asked). `declared` is a legal repository
  name today.
- **`agent prepare --adopt-spawn`** (as asked in the follow-up). It
  promotes a reported fact into a bound report. The spawn is held until
  an invocation is prepared instead.
- **A `prepared_fact` kernel** (the follow-up plan's first shape). The
  fact is `Calculus.search` over a universe the caller counts, and
  `account.search` already is that.

## Evidence and tests

- The calculus builds, the axiom audit passes, the laws page is
  regenerated, `LAW_COVERAGE` has no remainder; claims with the mutants
  above; the ledger's TLA+ module run by hand and recorded.
- `guard_declared.rs`, `guard_never.rs`, `guard_ways.rs`,
  `guard_prepared.rs`: as listed in #247 to #250. Every existing guard
  fixture decides as before.
- Guides: [hooks](../guide/hooks.md), [policy](../guide/policy.md),
  [adopting](../guide/adopting.md), [json](../guide/json.md),
  [errors](../guide/errors.md), changes.md.

## Rollout

1. **v0.6.0-dev.33, #229 (laws and kernels):** `Site.applies` and
   `no_never_passes` in the calculus; `account.search`, `saw_fact`,
   `applies`; `repos_agree_with_covers`; the ledger's TLA+ module
   (`spec/SessionLedger.tla`). No behaviour change: `repos` moves onto
   `applies` with every guard golden byte-identical.
2. **v0.6.0-dev.34, #186:** the ledger, `saw:`, `agents`.
3. **v0.6.0-dev.39:** #247 (`never`), #248 (`@declared`), #249 (ways past
   and the two recipes), #250 (`invocation.prepared`, `spawns`).

Steps 2 and 3 touch no file under `crates/writfold-core/` or `proofs/`.

## Unresolved questions

1. **Owner, for review:** is the KB's own repository declared without an
   entry? *Default: no.*
2. The older-binary direction for `@declared`. *Default: accept it with
   the release note; pre-alpha, one team in the field.*
3. Whether a `spawn` event's agent type reaches `pre-tool-use` as the
   event's subject under every binding (`spawns` needs it). *Default:
   check the built-in Claude Code binding while #186 is built; a binding
   that does not report it makes the selector's answer unknown, and by
   `doubt_keeps_rule` the rule still judges the call.*

## Decision log

- 2026-11-29: drafted from asks 7b and 7c of the field feedback on
  v0.6.0-dev.31, after checking each claim against `main@8ec04f20`, and
  from a gap found while checking: the guides describe an always-ask rule
  that `require` cannot express. Accepted under the owner's standing
  acceptance of 21 November 2026; not yet reviewed by the owner.
- 2026-11-29: restructured on the owner's direction that the calculus
  comes first: law S gains `Site.applies`; `saw:` and `@declared` are
  instances of `Calculus.search` through one kernel; `never` is a
  corollary of L4 with no kernel; #186's `applies` is amended to take
  facts before it is written; all of it in a milestone ahead of the
  wiring.
- 2026-11-29: groomed with the plan for the same team's follow-up
  report. One section added for its ask 3 (`invocation.prepared:<profile>`
  and `spawns`): an instance of `Calculus.search` through
  `account.search`, with no kernel of its own. `agent prepare
  --adopt-spawn` is declined. `gate set-aside` joins the ways table. The
  laws and kernels are #229 in v0.6.0-dev.33, sized so the ledger's
  wiring can start as soon as they are on main; the rule words are wired
  in v0.6.0-dev.39.
- 2026-11-29: laws and kernels landed (#229, v0.6.0-dev.34). `Site.applies` and its four laws, `unscoped_applies` and `no_never_passes` are in the calculus; `account.search`, `guard.require.saw_fact` and `guard.applies` are linked. `repos` is judged through `guard.applies`: the two told facts are computed in `writfold-kb` with the shipped `scope::glob` (tested), and `repos_agree_with_covers` states over them that `scope::covers` answers what `applies` does. `decide_never` joins the claim on `guard.decide`, which the shipped mutant `decide-ignores-facts` kills, so `unmet-admits` was not added.
- 2026-11-29 (#223): implementation `partial`: the laws (#229) and the ledger's first slice shipped in v0.6.0-dev.34; #247-#250 are left (v0.6.0-dev.39).
