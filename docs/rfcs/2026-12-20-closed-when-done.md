---
rfc: "2026-12-20-closed-when-done"
title: "run.closed-when-done: a stop requirement on the session's own finished run"
status: accepted
implementation: not-started
authors: [Claude]
created: 2026-12-20
updated: 2026-12-20
issue: "https://github.com/writfold-dev/writfold/issues/399"
milestone: "Flow gaps 5: closure"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: run.closed-when-done: a stop requirement on the session's own finished run

From a user report of about 60 open runs, regrown within a week of a sweep
([#399](https://github.com/writfold-dev/writfold/issues/399)), and the
field review of agent flows under Claude Code hooks
([#704](https://github.com/writfold-dev/writfold/issues/704)).

## Summary

A stop rule may require `run.closed-when-done`. It is unmet when the
session's own current run has finished its plan, a close would pass clean
under the run policy, and the run is still open. Its refusal names the one
command that closes it. It reads no clock and no other session's run.

## Motivation

Nothing closes a run on its own: closing is a command a person runs
(`docs/guide/feeding-back.md`), and every brief lists the open runs besides
the newest, up to five. The session that finishes the work is never asked
to close it, so open runs regrow after every sweep.

What the proofs say, and where it is read:

- A run's life is law T (`life::change` over `runs::way`). Whether a close
  would be clean is law L (`passage::pass`, `pass_named`;
  `proofs/Writfold/Passage.lean`).
- Only the close verb and the bulk close ask `passage::pass`. No guard
  requirement speaks of closing, and `close_requires` and the guard
  requirements are two vocabularies. A proved meaning has no site, as the
  plan's standing had none before #377.

Nothing passed that should not have; the missing piece is a site.

## Behaviour

The table first, as the verdict on the issue decided it:

| Asked as in the issue | Decided |
|---|---|
| `runs.tidy`: open runs idle beyond AGE, at most COUNT | Declined. A clock in a standing is one more instance of the age rule (#45); idle is not finished (`runs --idle` says no liveness is claimed); a block over other sessions' runs makes the stopped session pay for runs it knows nothing about |
| Usable in a session-start rule | Not available: a rule's `event` is `pre-tool-use` or `stop` |
| A requirement on the session's own finished run | Built here |

```toml
schema = "writfold-guard-rule/1"
id = "close-when-done"
event = "stop"
require = ["run.closed-when-done"]
action = "block"
limit = 1
```

The requirement is met or unmet by three facts about the session's current
run: `done` (the plan reads complete: yes, no, or unknown when it could not
be read), `clean` (a close would pass clean under the run policy, from
`passage::pass_named`) and `open` (the run is open).

- No current run for the session: met. There is nothing to close.
- A run with a plan that still owes work: met. Nothing is ready to close.
- A finished plan, a clean close and an open run: unmet.
- A finished plan whose close would not pass clean: met. The requirement
  does not ask for a close that would be refused.
- A run with no plan and no run policy: unknown. Every close is clean there
  and "finished" has no meaning, so the requirement never passes it, and an
  unknown is never met (`unread_plan_never_met`).
- A plan that could not be read: unknown.

The refusal: `run <id> finished its plan and is still open; next: writfold
kb status <id> --set closed`. It asks for the session's own run only, by the
verb that exists, which writes a tracked file a person reviews as a Git
diff.

What stays a person's command: `status --set closed --idle 14d` and
`--incomplete --note`. A run abandoned half way is not finished, and closing
it as unfinished is a judgment.

`kb lint` accepts the word on a `stop` rule and refuses it on a
`pre-tool-use` rule (a call is not the end of anything). It reads like
`gates.met` in the requirement vocabulary: no new key.

## Proof obligations

**Kernel.** `guard::require::closed_when_done` in `writfold-core`, linked to
the Lean definition; `clean` is `passage::pass_named`'s answer and `done` the
plan's summary (`policy.summary`), both linked today.

```lean
/-- A stop requirement on the session's own run. `done`: the plan reads
complete (unknown when it could not be read); `clean`: a close would pass
clean under the run policy; `open`: the run is open. -/
def closedWhenDone (done : Tri) (clean open : Bool) : Tri :=
  match done with
  | .unknown => .unknown
  | .no => .yes
  | .yes => if open && clean then .no else .yes
```

**Theorems.**

- `finished_open_never_met`: `closedWhenDone .yes true true = .no`.
- `owing_run_met`: `closedWhenDone .no c o = .yes` for every `c`, `o`.
- `unread_plan_never_met`: `closedWhenDone .unknown c o ≠ .yes`.
- `unclean_close_not_asked`: `closedWhenDone .yes false o = .yes`.

**Mutants.** `closed-when-done-asks-unclean-close`,
`closed-when-done-met-when-unread`.

**Tested and unproved.** The reader of the session's run and of the plan's
summary, the wording of the refusal, the lint.

**Referent.** "Finished" is the plan's own summary reading complete, not that
the work is good. A met requirement says nothing was left to close.

**Universe.** The session's own current run. No other session's run, no idle
count, no clock.

**Site.** `stop`, under both hosts: the same rule file, read at the end of a
turn.

## Design

The requirement reads the current-run pointer of the session (`seat`), the
run's manifest status, the plan summary (`plan status`'s own) and
`passage::pass_named` over the run's gates, as `status --set closed` does,
without writing. It is read-only, like the other stop requirements
(`step.settled`, `gates.met`).

## Compatibility and reversibility

A new requirement word. An older binary refuses a rule that names it as an
unknown requirement, so a project that wants it ships it with the binary.
Removing the rule removes the requirement.

## Alternatives

- **`runs.tidy` with AGE and COUNT.** Declined, see the table; the idle
  count is re-read when the single age rule (#45) is decided.
- **Close the run automatically at the end of a session.** Declined: closing
  writes a tracked file and states that the work is done, which is a
  person's or an explicit command's judgment.
- **A session-start nag counting open runs.** It grew fourfold in the field
  without being acted on; advice was not acted on.

## Evidence and tests

Kernel property tests against the model. Hook tests: no run; an owing run; a
finished open run (blocked, with the `next:` line); a finished run whose
close is not clean; a run with no plan and no run policy; a closed run.
Lint tests. A harness test for the same rule.

## Rollout

1. The RFC (this document).
2. Laws: the Lean definition, the four theorems, the kernel and its row in
   `laws/laws.toml`.
3. Wiring: the requirement word, the reader, lint, the `hooks.md`
   requirements row and tests.

## Unresolved questions

None. The two edge cases are decided above.

## Decision log

- 2026-12-20: Drafted from the verdict on
  [#399](https://github.com/writfold-dev/writfold/issues/399) (shrink): one
  requirement on the session's own finished run, no idle count. The two edge
  cases take the issue's defaults: a session with no run is met, and a run
  with no plan and no run policy is unknown. Accepted under the owner's
  blanket approval of RFCs. Nothing is implemented.

- 2026-12-20: Laws step (#399). `guard::require::closed_when_done` is linked by
  `closed_when_done_implements` to `Calculus.ClosedDone.closedWhenDone`; the four
  theorems are as above. No reader, lint or site is wired.
