---
rfc: "2026-11-29-set-aside-on-the-record"
title: "A filing a newer rule rejects: set aside on the record, never relabelled, and only when it does not read"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-11-29
updated: 2026-11-29
issue: "https://github.com/writfold-dev/writfold/issues/237"
milestone: "v0.6.0-dev.37"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Set aside on the record

Under law U of [referents, remainders and sites](2026-11-27-referents-remainders-sites.md)
and the owner's direction of 24 November 2026
([#105](https://github.com/writfold-dev/writfold/issues/105)): Writfold is
pre-alpha, no reader is kept for an older format, and "unsupported
historical evidence must never silently count as a current mechanical
pass … do not … relabel historical evidence as passed".

Slice 1 (the law, its kernel, `gate set-aside`) is accepted under the
standing rule. Slice 2 (exceptions for the KB-wide checks) is recorded
here and **held on an owner question**; nothing of it is built on this
RFC's authority until that is answered.

## The law (calculus first)

**Existing law U, one new definition with three laws.** In
`proofs/Calculus/Account.lean` every member of a universe is `judged`,
`declaredOut` or `remainder`, and a word that claims all of it holds only
when no member is left over (`whole_iff_no_remainder`,
`remainder_never_whole`, `declared_out_never_counts`). The calculus says
that a member *may* be declared out. It does not say **who may be**, so a
kernel could declare out a member that was read and failed, and no
theorem would break. This RFC closes that:

```lean
/-- How a member is accounted once the record is read. One that was read
is judged, whatever anyone stated. One that could not be read is left
over, unless a statement on the record, about its bytes as they are now,
sets it aside: then it is declared out. A statement never makes a member
judged, and never takes a judged member out. -/
def account (read stated aboutPresent : Bool) : Member :=
  if read then .judged
  else if stated && aboutPresent then .declaredOut
  else .remainder

/-- A member that was read cannot be set aside: its answer stands. -/
theorem read_never_set_aside (s p : Bool) : account true s p = .judged

/-- Setting a member aside never judges it: it holds nothing. -/
theorem set_aside_never_judged (s p : Bool) : account false s p ≠ .judged

/-- A statement about other bytes sets nothing aside. -/
theorem set_aside_needs_present (s : Bool) : account false s false = .remainder
```

`read_never_set_aside` is the law that answers "does an exemption weaken
a law?": the only member a statement can move is one that already counts
for nothing. A failing receipt, a stale row and an unmet gate are judged
members; this mechanism cannot touch them. The way past a judged `no` is
a waiver, which is a different class with its own word
(`Calculus.Class.waived`, `class_never_promoted`).

### Kernels and links (`proofs/laws.toml`)

| Function | Today | After | Link theorem | Laws |
|---|---|---|---|---|
| `account.member` (new) | none | linked, `Calculus.account` | `member_implements` | `read_never_set_aside`, `set_aside_never_judged`, `set_aside_needs_present` |
| `account.remainder` | linked, `Calculus.remainder` | unchanged; now also counts a run's filings | `remainder_implements` | as today |
| `guard.gates_fact` | linked, `Calculus.Tri.all` | unchanged code; one more theorem, `gates_fact_whole`: with `invalid = remainder(ms)`, `Met` implies `whole(ms)` | `gates_fact_implements` | as today, plus `whole_iff_no_remainder` |
| `gate.about` | `[[out]]` | unchanged: it decides `aboutPresent` here as it does for a statement | | |

## Proof obligations

**Kernel:** `writfold_core::account`.

```rust
/// How one member is accounted: `read`, it was read and judged; `stated`,
/// a set-aside statement names it; `about_present`, that statement is
/// about its bytes as they are now.
pub fn member(read: bool, stated: bool, about_present: bool) -> Member;
```

**Theorems** (`proofs/Writfold/Account.lean`, `Guard.lean`):
`member_spec` (the table); `read_never_set_aside`;
`set_aside_never_judged`; `set_aside_needs_present`;
`no_statement_unchanged` (`member(r, false, p)` is `Judged` when `r`,
else `Remainder`: a run with no set-aside statement counts as today);
`gates_fact_whole`.

**Mutants:**

| Mutant | Breaks |
|---|---|
| `set-aside-hides-read`: `member(true, true, true) = DeclaredOut` | `read_never_set_aside`, `member_spec`, `member_implements` |
| `set-aside-other-bytes`: `about_present` ignored | `set_aside_needs_present` |
| `unstated-set-aside`: an unread member is `DeclaredOut` with no statement | `no_statement_unchanged` |

The shipped `declared-out-counts` and `remainder-skips-last` keep
covering `account.remainder`.

**Tested and unproved:** the statement's codec and digest; reading
whether a filing parses (its existing reader); the file digest; the write
plan; rendering.

**Referent, universe, site** (one claims-register row):

| Word | Referent (chosen by) | Universe | Remainder printed as |
|---|---|---|---|
| `met` / clean (a run's gates) | the run's filings (the run directory) | every receipt, statement and cover row filed in the run | `invalid=N`, each as an `[invalid]` row; `set_aside=M`, each row flagged `!set-aside` with who and why |

## Summary

A receipt, statement or cover row that does not read is `[invalid]` and
counts for nothing. One such file also keeps `gates.met`, `gate status`
and `gate lines` from ever reading clean for that run
(`guard::gates_fact`, `inventory::unplanned_clean`), whatever passes
afterwards. Since v0.6.0-dev.19 a gate receipt written before `seq` is
such a file, and [#125](https://github.com/writfold-dev/writfold/issues/125)
will make more.

`writfold kb gate set-aside FILE --reason TEXT --by WHO` records, in the
run, that a filing which does not read is out of the count. The file is
not edited, deleted or read as anything. It still shows `[invalid]`. The
gate it was filed for still needs a filing that reads. A filing that
*does* read can never be set aside (`read_never_set_aside`).

The trailer then separates the two: `invalid=N set_aside=M`. That is the
`legacy=N new=M` split the reporting team asked for, in words Writfold
can stand behind: it does not claim a file is old, only that someone
named it and said why.

## Motivation

Ask 1 of the follow-up field feedback on v0.6.0-dev.31: "a release adds
an invariant; older records violate it; the aggregate check never goes
green", with a request for `kb adopt RECORD --reason --by`, which "exempts
it from invariants newer than its revision".

Checked on `main@8ec04f20`:

- The class exists here, in one place: `gates_fact(owed, unmet, invalid)`
  is `Met` only when `invalid == 0` (`crates/writfold-core/src/guard.rs:154-160`),
  and `invalid` counts every filing of the run that does not read plus
  every definition problem (`crates/writfold-kb/src/guard/require.rs:284`).
  A gate receipt without `seq` "is not a receipt"
  (`gate/receipt.rs:85-86`, `:299-302`; changes.md, v0.6.0-dev.19). The
  ways out today are to delete the file or to open a new run.
- **Two guide passages still say the opposite of the code**: "a receipt
  written before it carried `seq` reads as 0 and comes first"
  (`assurance.md:260`, the paragraph the team quoted) and "Receipts
  written before `seq` existed count as 0" (`gates.md:202`).
- Three readings of "a record without a later field" are in use at once:

| Record | Without | Reads as | Where |
|---|---|---|---|
| gate receipt | `seq` | `[invalid]` | `gate/receipt.rs:299-302` |
| gate statement | `seq` | 0, first | `gate/statement.rs:163` |
| delivery check receipt, delivery manifest | `seq` | 0, first | `deliver/receipt.rs:195`; `delivery-modes.md:432` |
| delivery candidate | `step` | judged against the run's current step | `agents.md:223` |
| generated cover row | unit digests | the earlier rule: stale when any member moves | `research.md:93` |
| retrieval and edit receipts | (removed tools) | `unresolved` | changes.md, v0.6.0-dev.19 |
| decision | `accepted_revision` | nothing reads the field | `write/decide.rs:75` is its only use outside tests |

- The team's *(inferred)* claim "nothing says how a proposal accepted
  before that field reads" is true of the guide. In the code the field is
  a decision's, it is written at acceptance and compared with nothing, so
  such a decision reads as any other.
- What Writfold already has for the same class elsewhere: a run pins its
  policy and `plan repin --reason --by` adopts a changed one
  (`run-graph.md:300`); a gate under a changed definition is `stale` and
  runs again; evidence never crosses runs, so a new run starts clean.

Why not the verb as asked:

- "Invariants newer than its revision" needs an order between a rule and
  a record. Records carry no writer version, and a rule's age would be
  read from Git history. An exemption that also covered rules not yet
  written would be a remainder nobody counts.
- An exemption for a record that *reads and fails* is a waiver. Gates and
  deliveries have one (`gate waive`, `accept`), shown as `waived`, never
  as satisfied. Slice 2 is that, for the KB-wide checks.

## Behaviour

```text
writfold kb gate set-aside FILE… --reason TEXT --by WHO [--run ID]
```

- `FILE`: one or more receipts, statements or cover rows of the run, by
  path or name, each of which reads `[invalid]` now. Several are one
  write plan.
- Refused, exit 3, nothing written: a file that reads
  (`this receipt reads; a filing that reads is judged. To set a failing
  gate aside: writfold kb gate waive <gate> --reason TEXT --by WHO`); a
  file of another run; a file that is not there; a definition; a missing
  `--reason` or `--by`.
- Writes `runs/<run>/statements/set-aside-<time>-<hex>.json`, create-new:
  `kind: "set-aside"`, `file` (run-relative), `file_digest` (SHA-256 of
  its bytes), `was` (why it read invalid when set aside), `reason`, `by`,
  `recorded`, `seq`, and a digest over the rest.

```text
$ writfold kb gate status
gate unit [satisfied] mechanical pass exit=0 at harbor-api@4be03f7897b6 … @runs/run-…/gates/unit-20261129T101500Z-9c1d04.json:1
receipt unit-20261101T090000Z-71aa3e.json [invalid] seq is missing or not a count; set aside by tarek: written before v0.6.0-dev.19 @runs/run-…/statements/set-aside-20261129T101700Z-0be2f1.json:1 !invalid !set-aside
# … gates=1 met=1 invalid=1 set_aside=1 …
```

- `gates.met`, `gate status`, `gate lines`, `plan advance`, `resume` and
  `kb check`'s gate row count an invalid filing only while it is not set
  aside. With `invalid == set_aside` they read as they would without the
  file.
- A set-aside is about bytes. If the file changes, or comes to read, the
  statement sets nothing aside and is shown `spent`.
- A set-aside statement that does not read is itself an invalid filing.
- A receiver's `handoff check` reads only the run it made; nothing
  changes there.
- `gate set-aside` joins the commands a person decides: the lists in
  `policy.md` ("Approval by a person") and `hooks.md` ("Past a guard"),
  and the ways table of
  [the guard, second round](2026-11-29-guard-second-round.md). It gains
  a row in the table of what each verb writes (#230).

### What an existing setup can notice

- After the calculus slice: nothing.
- A new verb; a new statement kind; `!set-aside` and `set_aside=N`; JSON
  keys of the same names.
- A run with no set-aside statement reads as before
  (`no_statement_unchanged`).

## Design

- `Filings::invalid()` becomes a count over `account::member` for each
  filing, through `account::remainder`.
- The statement reader gains the third kind. The other two keep their
  code.
- Write order: under the run's write lock, re-read each named file, check
  it still does not read and digest it, then publish. A crash leaves a
  complete statement or none. No new protocol; the kill tests of the
  write path cover it.

## Compatibility and reversibility

An older binary reads a `set-aside` statement as "kind … is not attested
or waived" (`gate/statement.rs:141`): one more invalid filing there. The
run then reads no better than before on that machine. Removing the verb
leaves statements that read invalid.

## The rule for records of an earlier release

Recorded here so that it is said once, and for #125 to apply:

1. A filing this release does not read is `[invalid]` (a reference to it:
   `unresolved`) and counts for nothing. No reader is kept for an older
   format, and no message is written for one.
2. It is never read as a pass, never repaired and never rewritten.
3. Where a field's absence still has a reading (the table above), the
   guide states it in one table, and #125 decides for each row whether it
   stays or becomes rule 1.
4. `gate set-aside` is how a run with such a filing reads clean again.
   So it lands before #125 removes another reader.

## Slice 2, held: exceptions for the KB-wide checks

`kb stale`, `kb lint --records` and so `kb check` judge every record
under the kind declarations as they are now. A `required = ["id"]` added
to `.writfold/sources/ticket.toml` makes every earlier ticket token
`unverifiable` (`stale/kinds.rs:191-193`), and a closed record's code
citations turn `changed` as the code moves. Nothing sets a finding aside,
and `kb check`'s `clean` is derived from an exit code in rendering
(`check.rs:233-241`), with no kernel and no claims-register row.

If built, it is the calculus's own L2 said of a universe, and it gives
`complete-with-exceptions` (`policy::summary`) the law it lacks:

```lean
/-- What a word that claims all of something says once statements are
read: every member holds on a check; every member is met, some only by a
statement the policy takes; a judged member is not met; or it could not
be told. -/
inductive Sum where | all | allBut | notAll | unknown

/-- Law X: the plain word is the universal word under the strictest
policy. A statement on the record earns the second word, never the
first, and never accounts for a member that was not read. -/
def summed (allowEmpty : Bool) (a : Accept) (ms : List (Member × Standing)) : Sum
```

Laws: `all_iff_strict`, `all_ignores_policy`, `all_but_has_exception`,
`exception_needs_policy`, `exception_never_fills`. Kernel:
`account::summed`, by counts; `policy.summary`'s
`CompleteWithExceptions` linked to it. Wiring: `kb waive cite
PATH:LINE --reason TEXT --by WHO` (and `--from` the rows `stale --json`
prints), statements under `.writfold/exceptions/`, bound to the token's
exact text and the verdict word it had; `stale` and `kb check` print
`waived=N`, say `clean-with-exceptions`, and exit 2 only on what is not
waived; `--strict` ignores them. A waived citation stays `!changed` in
every reader and never grounds a cover row.

Before it is built, compare law X with law L of
[run records](2026-11-29-run-records.md): "the way past is never the
clean passage" is the same sentence said of one record.

What works today instead: scope the check to the projects that are live
(`writfold kb check <project>` or `<path>`).

## Alternatives

- **`kb adopt RECORD`, exempt from newer invariants** (as asked). Above.
- **Ignore an invalid filing once a newer valid one exists for the same
  gate.** An unreadable file has no trustworthy order, and an edited
  receipt is the case `[invalid]` exists to keep visible.
- **Delete the file.** It works, and it removes a line from a log the
  guide calls a log.
- **A new run.** It works today and is the interim advice. It loses the
  run's checkpoints as the place work continues.
- **Keep a reader for each older format.** Declined by the owner in #105.

## Evidence and tests

- `lake build`, the axiom audit, the laws page, `LAW_COVERAGE`
  `remainder=0`; claims; the three mutants.
- `crates/writfold-kb/tests/gate_set_aside.rs`: a receipt without `seq`
  blocks `gates.met`; set aside, the fact is met once the gate has a
  valid pass; the gate is still `open` without one; a valid failing
  receipt is refused; editing the set-aside file makes it count again;
  removing the digest comparison fails a test; a kill between two files
  of one call leaves each written statement complete.
- Guides: [gates](../guide/gates.md), [assurance](../guide/assurance.md)
  (the two wrong passages, the register row, the table of earlier
  records), [policy](../guide/policy.md), [hooks](../guide/hooks.md),
  [json](../guide/json.md), changes.md.

## Rollout

1. **v0.6.0-dev.33, #227, no RFC needed:** correct `assurance.md:260` and
   `gates.md:202`; add the table of earlier records.
2. **v0.6.0-dev.37, #237 (law and kernel):** `Calculus.account` and its
   three laws; `account::member`; `gates_fact_whole`; links, mutants, the
   laws page; the milestone's claims run. No behaviour change.
3. **v0.6.0-dev.37, #240:** `gate set-aside`, wired, in commits that
   change no file under `crates/writfold-core/` or `proofs/`. Before
   #125 (v0.6.0-dev.40) removes another reader.
4. **#252, held:** slice 2, only on the owner's word.

## Unresolved questions

1. **Owner:** may a person take an unreadable filing out of a run's
   count? It touches the carried default "declaring a run subdirectory
   out of a handover: not built" (#226, question 13) and the pre-alpha
   policy (#226, question 7). *Default: yes, as drafted, for filings that
   do not read and nothing else.*
2. **Owner:** should `kb check`'s exit code be something a team can hold
   at 0 in a KB with history (slice 2)? *Default: not built; `Later`,
   until it is asked for again or the owner's own KB shows the need.*

## Decision log

- 2026-11-29: drafted from ask 1 of the follow-up field feedback on
  v0.6.0-dev.31, after checking each claim against `main@8ec04f20`.
  Slice 1 accepted under the owner's standing acceptance of 21 November
  2026; not yet reviewed by the owner. Slice 2 held on question 2.
  Calculus first: the law says which member a statement may move before
  any verb does. Declined as asked: an exemption from rules newer than a
  record's revision.
- 2026-11-29: groomed with the plan for the same team's first report.
  Not law L: a set-aside declares out a member that could not be read
  (law U); it is no way past a judged `no`. It is still a command a
  person decides, so it joins the ways table of
  `2026-11-29-guard-second-round` and the table of what each verb
  writes. The guide corrections are #227 in v0.6.0-dev.33; the law is
  #237 and the verb #240, both in v0.6.0-dev.37; slice 2 is #252, held.
- 2026-11-29 (as built, v0.6.0-dev.35, #221): `Calculus.account` with its
  three laws and `account::member` (`member_spec`, `read_never_set_aside`,
  `set_aside_never_judged`, `set_aside_needs_present`,
  `no_statement_unchanged`, linked by `member_implements`) landed early,
  because the excuse checklist of #221 is the same rule: a bare block is
  a member nobody judged, and a reviewer's row about its present bytes
  declares it out. Kernel mutants `set-aside-hides-read`,
  `set-aside-other-bytes` and `unstated-set-aside` break `member_spec`;
  calculus mutants `account-read-set-aside`, `account-other-bytes` and
  `account-set-aside-judges` break the three laws. #237 keeps
  `gates_fact_whole` only.
- 2026-11-30: `gates_fact_whole` proved (#237, v0.6.0-dev.37): with the invalid count the remainder of an account, `gates.met` is met only over a whole account. Nothing else of #237 was left; the rest landed in v0.6.0-dev.35.
