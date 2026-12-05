---
rfc: "2026-12-04-refusal-accounts-for-its-call"
title: "A refusal accounts for its call: the command that decided it, the commands refused with it, and the run that was read"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-04
updated: 2026-12-04
issue: "https://github.com/writfold-dev/writfold/issues/392"
milestone: "v0.6.0-dev.71"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A refusal accounts for its call

Asks 2.1 and 2.2 of the second feedback of 4 December 2026
([#391](https://github.com/writfold-dev/writfold/issues/391)), a user
report from a gated agent setup on v0.6.0-dev.66. The two asks are one
law. It extends [guard check and posture](2026-11-27-guard-check-and-posture.md)
and the [outbound remainder](2026-11-27-outbound-remainder.md) under laws
U, R and S of [referents, remainders and sites](2026-11-27-referents-remainders-sites.md).
The law comes first, then the kernels, then the wiring.

## Summary

The calculus gains a statement of what a refusal says about the call it
refused: which members' own decisions are the call's (its witnesses), which
members would have passed alone and are refused with it, and which members
nobody judged. Two small kernels implement it.

Every refusal of the guard site (a guard rule, the delivery guard, a stop
rule that blocks, `guard check`) then names the command that caused it,
counts the commands refused with it, and names the run it read with the
pointer that chose that run. Without an `unclassified` policy the delivery
guard judges every routed or listed command of a line, not the first
([#393](https://github.com/writfold-dev/writfold/issues/393)).

No decision changes except that one. What passes today passes; a refusal
says more.

## Why the proofs missed it

The field cases. An agent chained `git commit && <post>`; the post was
refused, so the call was, and the agent went on as if the commit had
happened. In another session several runs were open and a guard judged one
the agent did not expect; the refusal did not say which run, or why that
one.

1. **The combined decision is proved; its witness is not stated.** One
   call's decision is `Decision.join` over its members, linked twice:
   `guard.call.decide_all` (`guard_decide_all_implements`) and
   `delivery.outbound.outbound` (`outbound_implements`). The laws above
   them say when a call passes (`Decision.join_eq_pass`) and that order
   does not matter. No law says that a call which is not passed has a
   member whose decision it is. Law U has that statement for a universal
   word (`universal_no_of_witness`: a failing member is a witness in any
   universe); the call's decision has none, so nothing obliges a site to
   keep the witness.
2. **The site holds the witness and drops it.** `Group.commands`
   (`crates/writfold-kb/src/guard/matched.rs:150-156`) is the command each
   rule matched. `pre::judge` writes it to the guard log and to `guard
   check`'s row (`guard/pre.rs:45-66`, `:103-118`); the reason the agent
   reads is built by `reason(rule, owed, tail)` (`guard/mod.rs:73-90`) from
   the rule and its unmet facts only. The delivery guard names an
   unclassified member (`guard/outbound.rs:61-66`) and does not say which
   member a routed denial was for, nor how many members there were.
3. **The pointer decision is proved; its answer is dropped.**
   `pointer.level` is linked to `Calculus.resolve` and returns which
   pointer decided (`Level`, declared in `laws/laws.toml` as "a referent
   of `Calculus.resolve`"). `seat::current` returns it
   (`crates/writfold-kb/src/seat.rs:158-173`). `runs::current_in` and
   `runs::current_at` (`crates/writfold-kb/src/runs.rs:90-92`, `:107-110`)
   keep the id and discard the level, and every guard reads the run through
   them. `guard status` prints the level only when it is narrower than the
   shared pointer (`guard/status.rs:92`), so the one case where the run may
   be another session's, the shared pointer, is the case with no note.
4. **Two sites gather the run differently.** A guard rule reads the run of
   the work tree its command acts in (`guard/require.rs:208-212`,
   `current_at`). The delivery guard reads the run of the event's own
   directory (`guard/delivery.rs:108`, `current_of`). For `cd ../api && gh
   pr comment …` the two can name different runs. Neither says which it
   read.
5. **One decision is outside the kernel.** With no `unclassified` key the
   delivery guard takes the first covered member of a line
   (`guard/delivery_body.rs:91-95`, called at `guard/delivery.rs:74-83`)
   and never calls `outbound`. A second routed post in the same line is
   not judged. `default_unchanged` is true of `outbound` under `pass`; it
   says nothing of an absent key, and the guide reads as if absent and
   `pass` were the same
   ([delivery modes](../guide/delivery-modes.md#everything-else-local-and-unclassified)).
6. **The claims register has a row for `pass` and none for a refusal**
   ([assurance](../guide/assurance.md#claims-register)): the referent of
   `owes:` (which run, which command) and its universe (the call's
   members) are written nowhere.

Root causes, in the terms of the triage: 1 is a missing law; 2 and 3 are a
proved answer with no link to the text that carries it; 4 and 5 are
decisions outside a kernel. Had the law below existed, a refusal without
its witness would have had no theorem to stand on, and "the first covered
member" would have been an account with a remainder, which law U never
calls whole.

## The law (calculus first)

New, in `proofs/Calculus/Site.lean`, each with a doc comment. Sketches;
the names are fixed here and the proofs are by cases and by induction on
the list.

```lean
/-- One member of a call (a simple command of a line, or the one tool
call) as a site accounts for it. -/
inductive Part where
  | judged (d : Decision)   -- a rule, a route or a list decided it
  | out                     -- declared out: the team's list says it stays here
  | left                    -- not judged: opaque, unclassified, or past what one call judges

/-- What a member gives the call; `over` is what the policy gives a member
that was left. -/
def Part.gives (over : Decision) : Part → Decision
  | .judged d => d
  | .out => .pass
  | .left => over

/-- One call's decision: every member's, joined. -/
def Call.decide (over : Decision) (ps : List Part) : Decision :=
  ps.foldl (fun d p => d.join (p.gives over)) .pass

/-- A member is a witness of the call's decision when the decision is not
a pass and is the member's own. -/
def Call.witness (over : Decision) (ps : List Part) (p : Part) : Bool :=
  Call.decide over ps != .pass && p.gives over == Call.decide over ps

/-- Law A: a call that is not passed has a witness among its members. -/
theorem refused_has_witness (over : Decision) (ps : List Part)
    (h : Call.decide over ps ≠ .pass) :
    ∃ p ∈ ps, Call.witness over ps p = true

/-- A member that would pass alone is never named as the cause. -/
theorem passing_never_witness (over : Decision) (ps : List Part) (p : Part)
    (h : p.gives over = .pass) : Call.witness over ps p = false

/-- A passed call has no witness: nothing is named when nothing is refused. -/
theorem passed_no_witness (over : Decision) (ps : List Part) (p : Part)
    (h : Call.decide over ps = .pass) : Call.witness over ps p = false

/-- The members refused only because they share the call: they would pass
alone, and the call does not. -/
def Call.carried (over : Decision) (ps : List Part) : List Part :=
  if Call.decide over ps = .pass then [] else ps.filter (·.gives over = .pass)

/-- A carried member is never a witness, and a witness is never carried. -/
theorem carried_disjoint (over : Decision) (ps : List Part) (p : Part)
    (h : p ∈ Call.carried over ps) : Call.witness over ps p = false

/-- Law U at a call: the account of its members. -/
def Call.account (ps : List Part) : List Member :=
  ps.map fun | .judged _ => .judged | .out => .declaredOut | .left => .remainder

/-- A call is judged whole exactly when no member was left. A site that
judged one member of several has a remainder. -/
theorem call_whole_iff (ps : List Part) :
    whole (Call.account ps) = true ↔ Part.left ∉ ps
```

`Call.decide` is `delivery.outbound.outbound` with its classes read as
parts, and `guard.call.decide_all` with each judged rule as a part; both
keep their links. The run is not a new law: it is `Calculus.resolve`'s
referent, which the site must stop discarding.

## Proof obligations

- **Kernels**, in `crates/writfold-core/src/guard/call.rs`:
  - `witness(own: Decision, call: Decision) -> bool`: `call` is not
    `Pass` and `own` is `call`.
  - `carried(owns: &[Decision], call: Decision) -> usize`: `0` when `call`
    is `Pass`, else the number of `Pass` among `owns`.
- **Theorems**, in `proofs/Writfold/Guard.lean` and
  `proofs/Writfold/Outbound.lean`:
  - `witness_spec`, `carried_spec`: the tables, for every input.
  - `decide_all_has_witness`: when `decide_all rules` is not `Pass`, some
    rule's `ruled` is a witness of it.
  - `outbound_has_witness`: the same for `outbound classes policy` over
    `contribution`.
  - `carried_never_witness`: a member counted by `carried` is not a
    witness.
- **Links**, in `laws/laws.toml`:
  - `guard.call.witness` implements `Calculus.Call.witness`
    (`witness_implements`), under `refused_has_witness`,
    `passing_never_witness`, `passed_no_witness`.
  - `guard.call.carried` implements `Calculus.Call.carried`
    (`carried_implements`), under `carried_disjoint`.
  - `delivery.outbound.outbound` and `guard.call.decide_all` keep their
    links and gain `refused_has_witness` in `laws`.
- **Mutants:** `witness-any-member` (a passing member is a witness; breaks
  `passing_never_witness`); `witness-on-pass` (breaks `passed_no_witness`);
  `witness-first-only` (only the first member can be one; breaks
  `outbound_has_witness`); `carried-counts-refused` (breaks
  `carried_never_witness`).
- **Tested and unproved, and said so:** which simple commands a line has
  (the command reader, its corpus); the run's lookup; every text below. In
  `crates/writfold-kb/tests/guard_rules.rs` and `guard.rs`, one test per
  row of the table under Behaviour, each written so that removing the
  member, the count or the run from the text fails it. A test per delivery
  denial form for the run and the pointer.
- **Referent:** the command is the simple command as the reader split it,
  shown by its first three words (what `outbound` already prints). The
  run is the one the pointer kernel chose for the directory the member
  acts in; the resolver is `pointer.level`, and its level is printed. Both
  guards gather it through one function.
- **Universe:** the members of the call: every simple command of a shell
  line, or the one tool call. The remainder is printed in the refusal
  (`not judged: …`). Two rows in the
  [claims register](../guide/assurance.md#claims-register): the refusal's
  `owes:` and "refused with it".
- **Site:** the guard site. Its posture is unchanged: an undecided event
  gets the posture, and its cause is the text.
- **Model:** none changes. Nothing is written but the guard log line,
  which gains one key.

## Behaviour

A guard rule's refusal, today:

```text
writfold guard rule commit-needs-gates (a guard, not enforcement): commit only when the run's gates are met; owes: gate unit [stale]; next: writfold kb gate run unit (rule: .writfold/guards/commit-needs-gates.toml)
```

With this RFC, for `cargo fmt && git add -A && git commit -m x`:

```text
writfold guard rule commit-needs-gates (a guard, not enforcement): commit only when the run's gates are met; refused for `git commit -m`; run run-20261204T101500Z-ab12cd (this session's pointer); owes: gate unit [stale]; next: writfold kb gate run unit (rule: .writfold/guards/commit-needs-gates.toml)
writfold guard: the refusal is for the whole call. 2 other commands of it (`cargo fmt`, `git add -A`) were not refused on their own; a harness that honours this refusal ran none of them. Re-issue them on their own.
```

| The call | What the refusal adds |
|---|---|
| one command, or one tool call | `refused for …` and the run; no second line |
| several commands, one refused | the witness in the first line; the second line counts and names the carried commands (the first three, then `and N more`) |
| several refused by different rules | each rule's reason names its own command; the second line counts what is left |
| a member nobody judged (a program that runs its arguments, a fifth directory) in a refused call | `not judged: bash -c … (runs its arguments)` in the second line |
| a rule in `mode = "audit"` | nothing is refused; the stderr line gains the command and the run |
| `action = "ask"` | the same two lines; the person decides for the whole call |
| the run came from the work tree's pointer or the clone's shared one | `run <id> (the work tree's pointer)` or `(the clone's shared pointer: the run last made current here, perhaps by another session)`, and `if this session works in another run: writfold kb resume <run> --here (writfold kb runs --open lists them)` |
| no current run, or the pointer names a closed run | as today; the pointer that said so is named |

The second line states the decision, which Writfold made, and attributes
the fact that nothing ran to the harness, which Writfold does not see
([hooks are best effort](../guide/assurance.md#trusted-not-checked)).

**The delivery guard.** Its prefix becomes `writfold delivery guard (a
guard, not enforcement; run <id>, <pointer>): `, once, in place of the
three denial forms that name the run and the seven that do not
([denials](../guide/delivery-modes.md#denials)). A routed or listed denial
names its command (`for gh pr comment`). The second line is the same.

**Every covered member is judged** (#393). With no `unclassified` key, a
line with two routed or listed commands is judged for both, joined as
under a policy. `gh pr comment --body-file ready.md && gh pr comment
--body "anything"` is refused for the second. This is the one change of
decision, and it only withholds.

**`guard check`.** The text row already names the command. `--json` gains,
per call, `run`, `pointer` (`session`, `tree`, `shared` or `null`),
`members` (one object per member: `command`, `decided`, `witness`) and
`carried`; each rule's object gains `run`. The guard log line gains
`pointer`.

**A stop rule that blocks** names the run and the pointer in the same
words.

**What an existing setup can notice:** longer refusal texts; the new JSON
keys; a second routed post in one line refused where it passed (#393).

## Design

1. `runs::current_in` and `runs::current_at` return `seat::Found` (id and
   level). The id-only forms go, so a guard cannot read a run without its
   pointer. `require::Context` and the delivery guard's `decide` carry it.
2. One gatherer for both guards: the run of the work tree the member acts
   in (`current_at`), falling back to the event's directory when the
   member's cannot be told. The delivery guard stops using `current_of`.
3. `pre::judge` and `outbound::judge` build the list of members with each
   one's own decision, call `witness` and `carried`, and hand the names to
   `reason`.
4. `delivery::judge` without a policy calls `outbound::judge` with
   `Unclassified::Pass`: every covered member is judged, an unlisted one
   passes without a log line, as today.
5. Texts are assembled in one place (`guard/mod.rs`).

## What this does not give

- **Not what ran.** Writfold decides before a call and sees nothing after
  it. "Ran none of them" is said of a harness that honours the refusal.
- **Not which run the agent meant.** The refusal names the run it read and
  how to attach to another. It does not guess.
- **Not a remainder on a call that passes.** A program that runs its
  arguments beside a passing `git commit` is still a miss for a guard
  rule, as [hooks](../guide/hooks.md#how-a-command-is-read) says. Counting
  those is the delivery guard's `unclassified` policy, and
  [defaults in view](2026-12-04-defaults-in-view.md) lists a policy that
  leaves it off.

## Compatibility and reversibility

Texts and JSON keys only, apart from #393. An older binary reads a newer
guard log line and ignores `pointer`. Reverting restores the shorter
texts. #393 can be reverted on its own; it has its own tests.

## Alternatives

- **Only the sentence the report asked for** ("the other N commands did
  not run"). Declined as written: it states something Writfold does not
  observe. The decision's scope is first hand; what ran is the harness's.
- **Split the call and let the passing members through.** Not possible: a
  hook answers for a whole call, and a guard that rewrote a command line
  would be running the agent.
- **Name the run only when several are open.** Declined: it needs a second
  lookup to decide whether to speak, and the pointer level is the useful
  fact. It is printed always.
- **Texts only, no law.** That is how the witness came to be dropped. The
  kernels are two comparisons and a count; with them a refusal without a
  witness is a broken theorem, not a missing string.

## Evidence and tests

- Read on `main` at `d02f3239`: the sites listed under "Why the proofs
  missed it". Nothing was run.
- The sibling sites, for the
  [decision-site inventory](../writfold/decision-sites.md), added there in
  step 1:

| # | Site | Decides | Lean | Class |
|---|---|---|---|---|
| A1 | `guard/mod.rs:73-90` `reason` | what a guard rule's refusal names | – | C: drops the command and the run |
| A2 | `guard/pre.rs:120-185` `judge` | one call's decision over its groups | L `guard_decide_all_implements` | K; the witness is not kept |
| A3 | `guard/outbound.rs:83-128` `judge` | each member's class and the reasons | L `outbound_implements` | K; no member on a routed denial, no count |
| A4 | `guard/delivery.rs:74-83`, `delivery_body.rs:91-95` | which member is judged with no policy | – | C: the first covered member |
| A5 | `guard/delivery.rs:108`, `guard/require.rs:208-212` | which run a guard reads | L `pointer.level`, level discarded at `runs.rs:91`, `:109` | C: two gatherers |
| A6 | `guard/status.rs:92` | when the deciding pointer is named | – | C: silent for the shared pointer |
| A7 | `guard/stop.rs:71` | what a blocking stop rule's reason names | – | C: as A1 |
| A8 | `guard/matched.rs:191` | a fifth directory in one call | – | C: documented; now printed as `not judged` |

- Gates: proofs (drift, `lake build`, axiom audit, mutants), then quality
  and unit.

## Rollout

1. **The law and the inventory rows.** `Part`, `Call.decide`,
   `Call.witness`, `Call.carried`, `Call.account` and their theorems in
   `proofs/Calculus/Site.lean`; `laws.md` regenerated; rows A1 to A8 in
   `decision-sites.md`. No kernel and no caller changes. (v0.6.0-dev.73)
2. **Kernels, theorems, links and mutants**, recorded by the claims run.
   (v0.6.0-dev.73)
3. **#393:** the delivery guard judges every covered member without a
   policy. Its own commit and tests. (v0.6.0-dev.73)
4. **Wiring:** `Found` through both guards, the texts, `guard check
   --json`, the guard log key, the two claims-register rows, the guides
   and `changes.md`. (v0.6.0-dev.73)

## Unresolved questions

1. **Owner:** should the shared pointer deciding for a hook whose session
   is known be more than a printed fact, such as a requirement `run.own`
   that the session's or the work tree's pointer must name the run?
   *Default: no. A new day's session reading its work tree's run is the
   continuity the mission asks for; the pointer is printed and the way to
   attach is named.*
2. **Owner:** the second line on every refused compound call, or only when
   some member would have passed? *Default: only then; a call whose every
   member is refused needs no second line.*

## Decision log

- 2026-12-04: drafted from asks 2.1 and 2.2 of #391 after reading the
  guard site on `main`. The two asks share one law. Found while checking:
  the delivery guard judges only the first covered member of a line when
  no `unclassified` policy is written (#393), and the two guards gather
  the run differently. Accepted under the owner's standing acceptance; not
  yet reviewed by the owner. Nothing is implemented.
- 2026-12-04: built for v0.6.0-dev.69 (#392, #393), not yet gated. The law
  is in its own file, `proofs/Calculus/Call.lean`, not `Site.lean`, so the
  mutant cones that hold `Site.lean` do not move (aeneas.md); `Call.decide`
  folds with `foldr`, as the existing links do. The issue calls it "law A";
  that letter is the referents' law, so the page names it "a refusal
  accounts for its call (law S at a call, with law U)". The kernel theorems
  are in `proofs/Writfold/Witness.lean`. Mutants: `witness-any-member`,
  `witness-on-pass`, `carried-counts-refused` as named; `witness-first-only`
  cannot be stated over a kernel that judges one member, so
  `witness-never-asks` (an asked call names no member) breaks
  `decide_all_has_witness` and `outbound_has_witness` instead;
  `carried-counts-refused` breaks `carried_loop_spec` (a counted member is a
  passing one, which `carried_never_witness` states of `witness`); one more,
  `carried-on-pass`. Core mutants `call-witness-on-pass`, `call-decide-over`,
  `call-carried-refused`, `call-left-judged`. `refused_has_witness` is listed
  under the `witness` link; the `decide_all` and `outbound` links are
  unchanged. Left open: per-member run lookup for the delivery guard
  (design 2), `not judged: …` for a fifth directory (A8, `Call.account` has
  no site yet), `guard status` naming the shared pointer (A6), and the id-only
  `current_in`/`current_of` (design 1 kept them for the other callers).
- 2026-12-05: the rows left open, built for v0.6.0-dev.71 (#392), not yet
  gated. Design 2: the delivery guard reads each covered member's run in
  the directory that member acts in (`Matched.acts`, the reader's told
  directory), else the event's, through `runs::found_at`; the post-tool-use
  reminder reads the same run. A8: a refused call's second line names the
  members nobody judged (`not judged: … (runs its arguments)`, `(more
  directories than one call judges)`, and for the delivery guard `(no route,
  list or local entry names it)`), counted by the proved
  `account::remainder` over `Calculus.Call.account`'s members; no new
  kernel. `guard check --json` members gain `not_judged`. A6: `guard
  status` names the deciding pointer at every level, the shared one with
  the way to attach. The id-only `current_in`/`current_of` stay for the
  verbs that do not judge a call.
