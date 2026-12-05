---
rfc: "2026-12-04-defaults-in-view"
title: "Defaults in view: `kb policy` lists what a policy leaves open, and `kb init --example strict` leaves nothing open"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-04
updated: 2026-12-05
issue: "https://github.com/writfold-dev/writfold/issues/394"
milestone: "v0.6.0-dev.71"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Defaults in view

Ask 2.3 of the second feedback of 4 December 2026
([#391](https://github.com/writfold-dev/writfold/issues/391)), a user
report from a gated agent setup on v0.6.0-dev.66, and the report's main
finding: of 15 gaps, 7 are covered by a mechanism and almost every one of
those is off until a team writes a key. It extends
[user-defined policy](2026-11-16-user-defined-policy.md) under law U of
[referents, remainders and sites](2026-11-27-referents-remainders-sites.md).

## Summary

No default changes. A key that is absent keeps meaning what it meant, and
keeps its definition's digest.

What changes is that absence is printed. `kb policy` gains one `left-open`
row for each permissive default in force, saying in one sentence what
passes because of it, and a `soaking` row for each mechanism that judges
and does not yet decide. The trailer counts both. The list of permissive
defaults is data in `laws/laws.toml`, each row naming the theorem that
says what the absent key does, and the quality gate refuses such a theorem
with no row.

`kb init --example strict` writes an example policy with nothing left
open: each closing mechanism written, in its soak form where it has one.
"Strict" is defined by the listing, not by taste: the example's test is
that `kb policy` prints `left_open=0` for it.

## Why the proofs missed it

The field case: a team that adopts Writfold to stop a week's gaps gets
none of them stopped, because `unclassified`, `evidence = "own"`, `takes`,
`close_requires` and a stop rule on `kb.published` are all things it must
write first, and nothing says which it has not written.

1. **Every permissive default is stated and proved, as compatibility.**
   Each opt-in key landed with a theorem that an absent key changes
   nothing: `default_unchanged` (`proofs/Writfold/Outbound.lean:126`,
   `unclassified`), `takes_all_unchanged` (`Bind.lean:436`, `takes`),
   `need_without_default` (`Bind.lean:306`, `evidence`),
   `default_accept_is_before` (`Delivery.lean:614`, `accept` and
   `waivable`), `no_policy_unchanged` and `no_names_unchanged`
   (`Passage.lean:55`, `:142`, `close_requires`), `no_min_unchanged`
   (`Claims.lean:204`, `min_citations`). They are true. Each was written to
   show an existing setup notices nothing. None is read the other way: as
   the statement of what gets through while the key is absent.
2. **One default is declared as an exemption; the others are not.** The
   calculus says of the site's posture that `open` "is a declared
   exemption from 'unknown never admits'; nothing else is"
   (`proofs/Calculus/Site.lean:34-35`, `open_is_declared`), and the guide
   and `kb policy` print the posture. The other defaults are exemptions of
   the same kind, from "a remainder is never silent", and no law or verb
   declares them.
3. **No site reads them.** `kb policy` lists what is written
   (`crates/writfold-kb/src/verbs/policy.rs`). The only line about what is
   not written is `policy: none configured`, and it is printed only when
   nothing at all is ([policy](../guide/policy.md)). A policy with one
   gate and nothing else prints no such line.

Root cause: proved, and silent. The meaning is in the proofs; it is
unlinked to anything a person reads. This is the same shape as the plan's
standing in #377, a proved meaning with no site.

What "not determined at all" covers here, and what it does not: whether a
team's evidence is adequate is the team's
([assurance](../guide/assurance.md#not-determined-at-all)), so Writfold
does not choose `takes` for anyone. That a key is absent, and what the
absent key lets through, is mechanical and is Writfold's to print.

## The law (calculus first)

No new law. Law U as it stands, said of a new universe: the places a
permissive default can be closed.

```lean
/-- How a policy stands at one place a default can be closed (a key of the
KB, or of one gate, checklist or mode). -/
inductive Stand where
  | closed     -- written, with a value that withholds; or closed by default
  | soaking    -- written, judging and recording, not deciding
  | open       -- absent, or written with the value absence has

/-- The account of a policy's defaults. A soaking place is judged: it is
on the record and named. Only an open place is left over. -/
def Stand.member : Stand → Member
  | .closed => .judged
  | .soaking => .judged
  | .open => .remainder

/-- "Nothing is left open" holds exactly when no place stands open. An
instance of `whole_iff_no_remainder`. -/
theorem none_open_iff (ss : List Stand) :
    whole (ss.map Stand.member) = true ↔ Stand.open ∉ ss
```

"Nothing is left open" is a claim of none, so it also needs every policy
file to have read: it goes through `Calculus.search`
(`absence_needs_whole`). A policy with a file that does not parse prints
`left_open=unknown`, never `0`.

## Proof obligations

- **Kernel:** none new. The count of open places is `account.remainder`
  over the members above; "none open" is `account.search(whole, found)`
  with `whole` = every policy file read and `found` = some place open.
  Both are linked today (`Calculus.whole`, `Calculus.search`).
- **Theorems:** `none_open_iff` in `proofs/Calculus/Account.lean`, with its
  doc comment, so [laws.md](../writfold/laws.md) carries it.
- **A coverage rule** in `laws/laws_page.py` (rule 9, `DEFAULT_COVERAGE`):
  `laws/laws.toml` gains `[[default]]` rows, each with `key`, `where`,
  `open` (the values that stand open, `absent` among them), `soak` (the
  values that soak, if any), `passes` (the sentence `kb policy` prints)
  and `theorem`. The quality gate refuses a theorem whose name ends in
  `_unchanged`, or is listed as an absent-key theorem, that no `[[default]]`
  row names and no `[[out]]` row sets aside with a reason. The product
  reads the same rows (generated into a table in `writfold-core`, as the
  laws page is generated), so the listing cannot fall behind the proofs.
- **Mutants:** none new; `account.remainder` and `account.search` are
  calibrated.
- **Tested and unproved, and said so:** reading each key's effective value
  from the policy files; the rows' text. One test per `[[default]]` row:
  the row appears when the key is absent, appears when the key is written
  with an open value, is `soaking` under a soak value and is gone under a
  closing one.
- **Referent:** a `left-open` row is about one key at one place (a file,
  or a definition in it), chosen by the `[[default]]` table. The sentence
  is the table's, never composed.
- **Universe:** every place of every row of the table, over the policy
  files of the KB root and the repository in view. The remainder is the
  rows themselves and `left_open=N`; an unread file is `left_open=unknown`.
  A row in the [claims register](../guide/assurance.md#claims-register).
- **Site:** `kb policy`, a read. It decides no call and changes no exit
  code.

## Behaviour

```text
$ writfold kb policy
gate review checklist items=4 … @.writfold/gates/review.toml:1
guard commit-needs-gates (a guard, not enforcement) mode=audit … @.writfold/guards/commit-needs-gates.toml:1
…
left-open unclassified (absent) @.writfold/deliveries/guard.toml: a command or tool no list names passes and leaves no trace; "log" records each one
left-open takes (absent) in 1 checklist: review: any issuer answers an item, a statement with nothing behind it included
left-open evidence (absent) in 1 checklist: review: one reference may answer every item (shown as !shared, never refused)
left-open close_requires (no .writfold/runs.toml): every close is clean
left-open kb.published (no stop rule requires it): a session can end with records that exist on this machine only
soaking guard commit-needs-gates mode=audit: judged and logged, decides no call
# coverage=complete … left_open=5 soaking=1 …
```

The first table of defaults, each with the theorem its row names:

| Key | Where | Stands open when | What passes | Soak form |
|---|---|---|---|---|
| `unclassified` | `deliveries/guard.toml` | absent, `pass` | a command or tool no list names | `log` |
| `posture` | `guards.toml` | absent, `open` | a call the site could not decide | none |
| `takes` | a checklist | absent, or naming `statement` | an item answered by a statement alone | none |
| `evidence` | a checklist | absent | one reference answering several items | none (`!shared` shows it) |
| `not_applicable` | a checklist | absent | any item covered `not-applicable` | none |
| `accept` | a gate | absent, or naming `waived` | a gate met by a waiver | none |
| `waivable` | a delivery mode | absent | any built-in check waived | none |
| `min_citations`, `claims.accounted` | a delivery mode | neither written | a draft with no citation at all | none |
| `unskippable` | `plans/required.toml` | absent | a required step skipped | none |
| `close_requires` | `runs.toml` | no file | a run closed with gates owed | none |
| a stop rule on `kb.published` | `guards/` | none | a session ending with unpublished records | a stop rule that nudges |
| `mode` | a guard rule | `audit` | every call the rule matches | `audit` is the soak form |

Defaults that withhold are not listed: `agents` and `repos` absent judge
every actor and every repository, `none_found` absent takes no item,
`gates.met` is not met by an empty set.

A key is listed where its file or definition exists, and the KB-wide rows
(`close_requires`, `kb.published`, `posture`) once any policy is
configured. A KB with no policy keeps its one line, `policy: none
configured`. Rows for the same key are grouped: one row, the count and
the first three names. `--json` gives one object per place.

Not at session start and not in `resume`: the hook path gains nothing to
read.

**`kb init --example strict`** writes, create-new as every example
([policy](../guide/policy.md)), the files of `fixtures/kb/strict`:

| The report asked for | The example writes | Soak form |
|---|---|---|
| `unclassified = "ask"` | `unclassified = "log"`, a starter `local` list and a comment naming `ask` as the next step | `log`: on a new KB `ask` would ask at every command |
| `evidence = "own"`, `takes` without bare statements | a `review` checklist with `evidence = "own"` and `takes = ["check", "report", "look", "citation"]` | none: these refuse a `gate cover` row, a verb of Writfold's, and name the way past |
| `close_requires` | `runs.toml` with `close_requires = ["gates.met"]` | none: a close has `--incomplete --note` |
| a stop rule on `kb.published` | `guards/publish-before-stop.toml`, a nudge, with `action = "block"` in a comment | the nudge |
| all of it in `mode = "audit"` | `mode = "audit"` on the example's one pre-tool-use rule; `posture = "ask"` in `guards.toml` | `mode` exists on pre-tool-use rules only |

The last row is where the report's request cannot be met as written:
`mode = "audit"` is a key of a pre-tool-use rule. The delivery guard's
soak form is `log`, a stop rule's is the nudge, and a checklist key and
`close_requires` have none because they refuse Writfold's own writes, each
with a named way past, not a tool call.

**What an existing setup can notice:** new rows and two counts in `kb
policy`, and `init --example strict`. No decision, digest or exit code
changes.

## Design

1. `[[default]]` rows in `laws/laws.toml`, and the generated table.
2. `verbs/policy.rs` gathers each row's places from the definitions it
   already loads, reads the effective value, and emits the rows after the
   guard rules.
3. `fixtures/kb/strict/.writfold/` and `init --example strict`.
4. [policy](../guide/policy.md) gains "What your policy leaves open" with
   the table above; the claims-register row; `changes.md`.

## What this does not give

- **Not a judgment of the policy.** A row says what passes. Whether that
  is acceptable is the team's.
- **Not the gaps no key closes.** A convention that is only prose, a link
  nobody checks and a check nobody wrote are not defaults; they are in
  [#397](https://github.com/writfold-dev/writfold/issues/397),
  [#398](https://github.com/writfold-dev/writfold/issues/398) and "not
  determined at all".
- **Not a gate.** `left_open` changes no exit code. A team that wants it
  held writes a mechanical gate over `kb policy --json`.

## Compatibility and reversibility

Rows and counts only. An older binary ignores nothing new, because
nothing new is written. Reverting removes the rows.

## Alternatives

- **Change the defaults.** Declined. Each absent key is bound by a theorem
  and by the rule that a key joins a definition's digest only when written
  ([policy](../guide/policy.md#what-the-policy-may-say)): a flipped
  default either makes every receipt of every adopter stale at once, or
  changes a decision with no change of any definition. The mission puts
  the policy with the team and labels a hook a guard
  ([mission](../writfold/mission.md)), and the report's own list is not
  another team's: `unclassified = "ask"` on a new KB asks at every
  command.
- **One master key (`strict = true`).** Declined: one key that changes a
  dozen decisions, none of them visible in the policy identity. The
  example writes each key, so each is in the identity and each can be
  loosened by name.
- **`kb init --preset strict`, as asked.** The same thing under the name
  examples already have: files a team owns and edits, held equal to a
  fixture by a test.
- **A warning at session start.** Declined: it is advice on the hook
  path, and the report's own numbers say advice is not heeded.
- **Do nothing.** The guides say each key is opt-in, key by key. The
  report shows that a reader of all of them still had to infer the list.

## Evidence and tests

- Read on `main` at `d02f3239`: the theorems above, `verbs/policy.rs`,
  and the guides' statements of each default
  ([gates](../guide/gates.md#checklist-gates),
  [delivery modes](../guide/delivery-modes.md#everything-else-local-and-unclassified),
  [feeding back](../guide/feeding-back.md#closing-runs),
  [hooks](../guide/hooks.md#failing-open)). Nothing was run.
- Tests: one per `[[default]]` row (above); the new example beside the
  other `init --example` tests, with `kb policy` on it printing
  `left_open=0` and `kb lint` clean on it.
- Gates: quality and unit. The proofs gate runs for the one calculus
  theorem and the coverage rule; no kernel changes.

## Rollout

1. **The table and the rule.** `[[default]]` rows, `none_open_iff`,
   `DEFAULT_COVERAGE`; `laws.md` regenerated. (v0.6.0-dev.73)
2. **The listing** in `kb policy`, text and JSON, with the guide and the
   claims-register row. (v0.6.0-dev.73)
3. **The example** and its test. (v0.6.0-dev.73)

## Unresolved questions

1. **Owner:** should `kb policy` take `--expect none-open` (exit 2 while a
   place is open or unknown), so a team's gate needs no JSON parsing?
   *Default: no; add it when a team asks.*
2. **Owner:** is a checklist whose `takes` names `statement` open?
   *Default: yes, it is listed; the sentence says a statement alone
   answers an item, which is what the key was written to allow.*
3. **Owner:** `posture = "ask"` or `"deny"` in the strict example?
   *Default: `ask`, so a broken rule file stops a person, not the work.*

## Decision log

- 2026-12-04: drafted from ask 2.3 of #391 and the report's scorecard
  after reading each default's theorem and `kb policy` on `main`. No
  default changes; the preset is an example defined by the listing. The
  request for everything in `mode = "audit"` is answered per mechanism.
  Accepted under the owner's standing acceptance; not yet reviewed by the
  owner. Nothing is implemented.
- 2026-12-05: built for v0.6.0-dev.71 (#394), not yet gated. The law is in
  a file of its own, `proofs/Calculus/Defaults.lean`, not `Account.lean`,
  which is in more than half the mutant cones (aeneas.md): `Stand`,
  `Stand.member`, `none_open_iff`, and, for "none open" over the files
  read, `leftOpen` with `none_open_needs_read`, `open_place_is_witness` and
  `none_open_read_iff`. Core mutants `stand-soaking-open`,
  `left-open-ignores-read`, `left-open-misses-open`. No kernel: the count
  is `account::remainder`, the answer `account::search`. Rule 9 lives in
  `laws/law_coverage.py` beside rules 7 and 8 and runs in both gates;
  `[[default]]` rows carry `theorems` (a list: `close_requires` has two),
  and a theorem set aside is a `[[default_out]]` row (`[[out]]` is keyed
  by function); 21 are set aside, each with its reason. The table the
  binary reads is generated into `writfold-kb`
  (`verbs/policy_defaults.rs`), not `writfold-core`: it is data, not a
  decision, and a change to it then moves no proof cone. Values: a mode
  file's `min_citations` is `absent` while neither it nor
  `claims.accounted` is written; `close_requires = []` stands open
  (`empty`). The strict example also writes `not_applicable = []`,
  `accept = ["attested"]` and a `scope`, without which its checklist would
  be open or would not lint; it prints `left_open=0 soaking=3`. The owner
  questions keep their defaults: no `--expect none-open`; `takes` naming
  `statement` is open; `posture = "ask"`.
