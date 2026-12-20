---
rfc: "2026-12-19-wired-and-used"
title: "Wired and used: a declared thing nothing names, and one no record names"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-19
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/747"
milestone: "Flow gaps 5: closure"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Wired and used: a declared thing nothing names, and one no record names

From a review of field experience running agent flows under Claude Code
hooks ([#704](https://github.com/writfold-dev/writfold/issues/704)). One
RFC for two issues:
[#747](https://github.com/writfold-dev/writfold/issues/747) (the
definitions) and
[#727](https://github.com/writfold-dev/writfold/issues/727) (the
records).

## Summary

Two questions about every declared skill, gate, agent profile, delivery
mode, tool, guard rule and flow row, answered from one reading:

- **Is it wired?** Does anything that a site reads name it, directly or
  through other definitions. `kb lint` warns `def.unreferenced` when
  nothing does. A definition that only a person calls says so with one
  key, `called_by = "person"`.
- **Is it used?** Does any record on this clone name it. `writfold kb
  policy --use` prints both answers per definition, with the span of time
  the records cover. The answer is never "unused"; it is "no record on
  this clone".

The first is a warning a gate can deny. The second is a report and always
exits 0. No decision at any site changes, and no new law is needed.

## Motivation

In the field flow, about a third of the declared skills had never been
loaded and several tools had never been run. Other things were built and
owed by nothing: tools no workflow and no hook called, checks defined and
required nowhere. Each was found by a hand search over definitions or a
hand count over transcripts, once.

An adoption decision needs both questions. A thing that is neither wired
nor used is a candidate to remove. A thing that is wired and never used
is a rule or a gate whose scope names nothing, or a way of working nobody
follows. A thing that is used and not wired is held by nobody.

Writfold's state, read from `main`:

- `kb lint` resolves references forwards: a name that is not defined is
  `ref.undefined`. Nothing reads the same edges backwards.
- The records exist and are separate: session ledgers and the guard log
  are local to a clone; run records (receipts, statements, invocations,
  delivery candidates) are tracked. No verb sets them beside the
  definitions.
- `kb policy` prints the policy as it is and what it leaves open. It does
  not say what names what.

## Behaviour

**The lint.**

```text
warning[def.unreferenced]: gate links is named by nothing
  --> .writfold/gates/links.toml:2
  = a gate is named by a plan step, by gate:links or gates.met in a rule, a flow row or close_requires, by a delivery mode, by needs, or by handoff.toml
  = help: name it where it is owed, delete the file, or add called_by = "person" if only a person runs it
```

What names what is the set of references `kb lint` already resolves for
`ref.undefined`, read in the other direction, plus the words that name a
whole kind:

| Definition | Named by |
|---|---|
| skill | `saw:skill:<id>` in a rule or flow row; a profile's `skills` |
| gate | a plan step; `gate:<id>` in a rule, a row or `close_requires`; a delivery mode's `gates`; `needs` of a skill or profile; `handoff.toml`; another gate's `use`. `gates.met`, in a rule, a row or `close_requires`, names every gate it could owe: each gate whose subject is a repository |
| agent profile | `invocation.prepared:<id>`; a `spawns` pattern that takes its id; a delivery mode that names it |
| delivery mode | a plan step's `deliver:<id>`; `delivery.ready:<id>`; a route of the delivery guard. `delivery.ready` with no mode names every mode |
| tool | a skill's or a profile's `tools` |

A definition is wired when a chain of these leads to it from something a
site or a person starts from: a guard rule, a flow row, a plan template,
the run policy, `handoff.toml`, the delivery guard's routes, or a
definition with `called_by = "person"`. So a skill named only by a profile
that nothing names is reported, and so is the profile. Guard rules, flow
rows and plan templates are starting points and are never reported here;
whether a rule ever matched is the guard log's `!unmatched`
([#719](https://github.com/writfold-dev/writfold/issues/719)).

A reference found in instruction text
([references in instruction text](2026-12-19-instruction-references.md))
counts as naming, and is shown as such: the thing is not dead, and
nothing owes it.

When a definition file that could have named the thing did not parse, the
lint does not claim "nothing": it prints one note, `def.unreferenced not
judged: 2 files did not parse`, and the file's own errors stand.

**The key.**

```toml
# .writfold/skills/release-notes.toml
schema = "writfold-skill/1"
id = "release-notes"
called_by = "person"
instructions_file = "docs/release-notes.md"
```

Accepted on a tool, a skill, an agent profile, a gate and a delivery
mode. Its one value is `"person"`. It says: a person starts this, and
nothing else needs to name it. It is in no digest and changes no
judgement. There is no other way to silence the warning.

**The table.**

```text
$ writfold kb policy --use
records: 14 session ledgers 2026-12-01..2026-12-19 (this clone only); guard log from 2026-12-03 (this clone only); 31 runs from 2026-11-02 (tracked, as last fetched)
skill rust           named-by=flow change.guideline       record=9 sessions, last 2026-12-19
skill diagrams       named-by=agent writer                record=none on this clone
skill release-notes  named-by=person                      record=2 sessions, last 2026-12-08
gate  unit           named-by=gates.met (2 rules)         record=41 receipts in 17 runs, last 2026-12-19
gate  links          named-by=none !unreferenced          record=none on this clone
agent reviewer       named-by=rule review-by-a-reviewer   record=6 invocations, last 2026-12-18
mode  pr-comment     named-by=template change#review      record=11 candidates, last 2026-12-18
tool  git.diff       named-by=skill verify-claims         record=unknown: ledger 41f0… was not read whole
rule  no-force-push  named-by=-                           record=matched in 0 of 14 sessions
row   change.publish named-by=-                           record=matched in 6 of 14 sessions
# coverage=complete definitions=21 unreferenced=1 no-record=2 unknown=1
note: "no record on this clone" is not "unused": ledgers and the guard log are local and never committed. Another clone or host adds its own by running this there.
```

`--json` gives each row `kind`, `id`, `path`, `named_by` (a list, each
with the file and line that names it), `called_by`, and `record` with
`count`, `first`, `last`, `sources` and `whole`.

Which records name what:

| Definition | A record that names it |
|---|---|
| skill | a ledger line of kind `skill` with its name, or a whole read of its instruction file; an invocation whose package holds it |
| gate | a receipt, a statement or a cover row for it in a run |
| agent profile | an invocation of it in a run; a ledger line of kind `spawn` with its id |
| delivery mode | a delivery candidate of that mode in a run |
| tool | an invocation whose package grants it; a ledger line whose tool is its id |
| guard rule, flow row | a guard log entry for it: a first match, a refusal, an audit evaluation |

It reads records only. It reads no transcript of any host, no clock, and
no file outside the KB and its Git directory, and it writes nothing. The
span is taken from the records' own stamps.

Exit 0, always. `kb check` gains an area `use` that carries the trailer;
it never raises `kb check`'s exit code.

**What an existing setup can notice.** `kb lint` may print new warnings,
which `--deny-warnings` turns into a failure; `kb check` has one more
row.

## Proof obligations

No decision at a site changes, and no new law is needed. The two outputs
each make a claim of absence, and both go through the proved kernel for
that:

- "Nothing names it" is `account::search(whole, found)`: `found` when a
  namer was found, `whole` when every definition file that could name it
  was read. The warning is printed only on `Unmet`
  (`Calculus.absence_needs_whole`).
- "No record on this clone" is the same call per record source: `whole`
  when the source was read whole. A torn ledger line or a log past its
  cap gives `unknown` for the definitions that source could have named,
  never `none`.
- A "named by" chain shown to the user is one `walk::chain` accepts
  (`chain_spec`, proved).

**Theorems, mutants.** None new. The kernels above have theirs.

**Tested and unproved.** Reading the edges out of definition files (it is
the reading `ref.undefined` uses, and one test asserts the two agree on
every fixture KB); the traversal, compared with a reference search over
generated graphs, as `walk` is; reading the record sources; the table.
Lint tests for each kind, for a pair that name only each other (both
reported), for a chain through an unreferenced definition, for
`called_by`, and for a file that did not parse (the note, no warning).

**Referent** (law R). "Named" means a tracked definition file in view
holds a reference that resolves to this definition. "Record" means a line
or file Writfold itself wrote. Neither says a model followed anything.

**Universe** (law U). For the lint: the definition files of the KB root
and the repository in view. A definition in another repository that names
a KB-root definition is not in view; the lint says which roots it read.
For the table: the record sources of this clone, each with its span and
whether it was read whole, printed in the first line.

**Site.** None.

## Design

One module reads the definition graph: nodes are definitions, edges are
"names". `kb lint`'s forward check, `def.unreferenced`, `kb policy --use`
and the reading of instruction text all take it from there, so they
cannot disagree about what names what. It is built first, on its own
([#766](https://github.com/writfold-dev/writfold/issues/766)).

The record readers exist: the ledger reader, the guard log reader and the
run-record index. The table reads each once and keeps counts and first
and last stamps per definition.

## Compatibility and reversibility

Nothing is kept for compatibility. `called_by` is a new key in five
schemas whose unknown keys are refused, so a binary without it refuses
such a file. The lint code and the verb's flag can be removed without
touching any tracked file but those that hold the key.

## Alternatives

- **`--deny-unused` on the table.** Not proposed. The ledgers and the
  guard log are local, so a fresh clone has no record of anything: the
  flag would fail on every machine but the one with history, and pass
  there for things used once long ago. What a gate may deny is the half
  that is the same on every clone: `kb lint --deny-warnings` for
  `def.unreferenced`, and `guard log`'s exit 2 for a rule that never
  matched, which the flow-health recipe
  ([#750](https://github.com/writfold-dev/writfold/issues/750)) runs when
  the flow's own files change.
- **A tracked summary of use, so clones can be compared.** Declined by the
  owner under the census RFC: the log is local by design.
- **Read the host's transcripts for use.** Declined: it ties Core to one
  host's private files, and it is how the field counted, once.
- **A comment or an allow list to silence the warning.** No. One key with
  one meaning, shown by `kb policy`, is the only way; a definition that
  nothing names and no person calls is deleted.
- **Report guard rules and flow rows as unreferenced.** They are what the
  sites read; nothing needs to name them. Their question is "did it ever
  match", and the guard log answers it.
- **Count an instruction-text reference as no reference.** Considered: a
  site is what holds, and text is advice. Declined for this warning: a
  skill that another skill's text sends an agent to is in use, and
  reporting every one of them would teach people to ignore the code. The
  table shows such a definition as named by text only.

## Evidence and tests

The lint and table tests listed above. A golden file for the table on a
fixture KB with one definition of each state. A test that the table
writes nothing and opens no file outside the KB and its Git directory.
The two-direction agreement test. Docs: `docs/guide/policy.md` gains the
table and the key; the flow-health recipe names the two commands.

## Rollout

1. The definition graph, behind the existing forward check, with no
   change in output:
   [#766](https://github.com/writfold-dev/writfold/issues/766).
2. `def.unreferenced` and `called_by`:
   [#747](https://github.com/writfold-dev/writfold/issues/747), after the
   instruction-text edges of
   [#749](https://github.com/writfold-dev/writfold/issues/749), so the
   warning does not fire for what text names.
3. `kb policy --use` and the `use` area:
   [#727](https://github.com/writfold-dev/writfold/issues/727), after the
   first-match entries of
   [#719](https://github.com/writfold-dev/writfold/issues/719).

## Unresolved questions

None for the owner.

## Decision log

- 2026-12-19: Drafted from
  [#747](https://github.com/writfold-dev/writfold/issues/747) and
  [#727](https://github.com/writfold-dev/writfold/issues/727) after
  reading `defs/lint_refs.rs`, `agents/refs.rs`, `guard/log.rs` and
  `walk.rs` on `main`. Decided here: the key is `called_by = "person"`;
  the report is `kb policy --use` and an area of `kb check`, exit 0;
  `--deny-unused` is not built; a reference in instruction text counts as
  naming. Accepted under the owner's standing policy (blanket approval of
  the closure programme, 19 December 2026). Nothing is implemented.
