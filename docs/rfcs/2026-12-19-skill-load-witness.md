---
rfc: "2026-12-19-skill-load-witness"
title: "A skill load is witnessed by its bytes"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-19
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/705"
milestone: "Flow gaps 1: laws"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A skill load is witnessed by its bytes

From a review of field experience running agent flows under Claude Code
hooks ([#704](https://github.com/writfold-dev/writfold/issues/704)). The
failure seen most often there: a workflow that should have pulled in a
guideline did not, and nothing noticed.

## Summary

`saw:skill:<id>` of a declared skill is met only by a load of the bytes the
skill declares now, by the actor, since the last cut. A load is either a
skill load the host reported, whose ledger line carries the digest of those
bytes, or a whole read of the skill's instruction file. A load of text that
has since changed does not count, a line with a name and no digest does not
count, and an actor with no skill tool can meet the requirement by reading
the file. No new requirement word, no new key, no new schema name.

## Motivation

In the field flow a guideline was owed before a kind of edit, and a hook
checked for it. The check failed in four ways, each of them seen:

1. It counted calls to the skill tool by name. A call that errored counted,
   and a call from before a context cut counted.
2. It was keyed on which workflow the session had loaded. A session that
   loaded no workflow, or another one, owed nothing.
3. It did not run for delegated work. Most edits were made by subagents.
4. Where it did run for a subagent, the subagent's host gave it no skill
   tool, so the only way to satisfy the guard was not to have one.

Writfold already closes the second and most of the first. A rule is scoped
by the effect (`kinds`, `paths`, `commands`), not by what was loaded. The
session ledger is written after a call (`PostToolUse` fires only for a call
that succeeded), a fact is asked of the actor (`saw_by = "actor"`) since
the cut (`saw_since = "cut"`), and a ledger that could not be read whole is
unknown and never a pass (`guard.require.saw_fact`).

What is left:

- A skill's ledger line holds its name only. `ledger::line`
  (`crates/writfold-kb/src/guard/ledger.rs`) fills `digest` for a file read
  and for nothing else. A read is witnessed by bytes and extent; a skill is
  witnessed by a word.
- A requirement an actor cannot meet is a dead end, and the usual way out of
  a dead end is to loosen the rule (`agents`, an exemption for subagents).
  That is how the field flow ended up with guards that skip delegated work.
- In the native harness, a skill call that returned without success may
  still leave a skill line
  ([#723](https://github.com/writfold-dev/writfold/issues/723), read from
  the code and not yet reproduced).

## Behaviour

For a rule that requires `saw:skill:rust`, where `.writfold/skills/rust.toml`
declares `instructions_file = "docs/rust.md"`:

| The actor, since the last cut | Today | With this RFC |
|---|---|---|
| loaded `rust`, and `docs/rust.md` has not changed | met | met |
| loaded `rust`, then `docs/rust.md` was edited | met | unmet |
| read `docs/rust.md` whole at its current bytes | unmet | met |
| read the first 40 lines of `docs/rust.md` | unmet | unmet |
| its parent loaded `rust` | unmet | unmet |
| a ledger line names `rust` and has no digest | met | unmet |
| the declared file cannot be read | met or unmet by name | unknown, never a pass |

A skill that no file declares is judged as today, by name, and `kb lint`
says so (`rule.skill-undeclared`, a warning: "witnessed by name only; an
actor without the host's skill tool cannot meet it").

The refusal names both ways, the read first:

```text
writfold guard: refused: edit src/config.rs
rule guideline-first (.writfold/guards/guideline-first.toml)
owed: skill rust at sha256:6f1c…, by this agent since the last cut
next: read docs/rust.md whole
```

In the native harness the host still does it itself
(`native::policy::prerequisite`): it loads the skill, records the line with
its digest, injects the text and refuses once.

`kb lint` gains `skill.two-texts` (an error): the repository holds a host
skill file of the same id (`.claude/skills/<id>/SKILL.md`) whose bytes
differ from the declared instruction bytes. One skill has one text.

## Proof obligations

**Kernel.** `guard::require::load_fact` in `crates/writfold-core`, beside
`saw_fact`. Inputs: whether the skill is declared; the digest of its
declared bytes, or that they could not be read; whether the ledger was read
whole; and for each line of the actor since the cut, its kind, its name or
path, its digest, and for a read whether it was whole. Output: a `Fact`.

**Theorems** (Lean, a new `proofs/Calculus/Load.lean`):

- `stale_load_never_meets`: a line whose digest is not the declared one
  does not make the fact met.
- `load_needs_bytes`: for a declared skill, a line with no digest does not
  make the fact met.
- `whole_read_meets`: a whole read of the declared file at the declared
  digest makes it met.
- `partial_read_never_meets`: a read that was not whole does not.
- `undeclared_unchanged`: for an undeclared name the answer is `saw_fact`'s.
- `unreadable_declaration_unknown`: when the declared bytes could not be
  read the answer is unknown; with `Calculus.Tri.unknown_never_admits`, it
  never passes.

The absence of a load is `account::search` over the ledger, as in
`saw_fact`: unmet only when every line was read.

**Mutants.** `stale-load-meets`, `nameonly-load-meets-declared`,
`partial-read-meets`.

**Tested and unproved.** Which lines belong to the actor and come after the
cut (the ledger reader, as today); computing a digest; the lint rules; the
refusal's words.

**Referent** (law R). "Loaded" means: the host reported a completed load of
that name by that actor while the declaration held these bytes, or that
actor read these bytes whole. It does not mean the model read or followed
them; `docs/guide/assurance.md` already lists that under Limits. Under
Claude Code the digest is of the declared bytes when the line is written,
not of what the host put in the context; `skill.two-texts` is what ties the
two. In the harness it is the digest of the bytes the host returned.

**Universe** (law U). The ledger lines of one actor since the last cut. A
ledger that was not read whole leaves a remainder, and the answer is
unknown.

**Site.** `pre-tool-use` and `stop`, unchanged. A new decision site row for
`load_fact`.

## Design

`ledger::line` fills the existing `digest` key for a skill line when the
name is a declared skill. `require/saw.rs` asks `load_fact` for a skill
requirement and `saw_fact` for the rest. The definition table already
resolves a skill's instruction bytes (`agents::inspect::instruction_bytes`).

Two loads are not reported calls and are not witnessed under Claude Code:
a skill the operator types as a command (the host expands it into the
prompt without a skill tool call) and a skill a host preloads into a child
from the child's definition. Both are met by the whole read, and the
refusal says how. Registering the host's expansion event to witness the
first was considered and is not proposed: that event fires before the
expansion, so it would witness an intent and not a result.

## Compatibility and reversibility

A ledger written before this change has skill lines without a digest; for a
declared skill they stop counting, and the skill is loaded or read again.
No file format changes. Reverting restores the name-only answer.

## Alternatives

- **A `requires` key on a skill, so a workflow skill pulls in its
  guideline.** Not proposed. The obligation belongs to the effect that needs
  the guideline, not to the workflow that happens to precede it: a rule
  scoped by `kinds` and `paths` holds whatever workflow, or none, the
  session is following. A dependency between skills would bring back the
  field flow's second failure, a rule keyed on what was loaded. Reopens with
  a skill that is unusable without another and no effect that tells them
  apart.
- **A rule conditional on a loaded skill** ("if the workflow skill is
  loaded, then owe…"). Declined for the same reason.
- **Count the host's own skill line and nothing else.** Leaves every actor
  without a skill tool unable to comply, which ends in exemptions.
- **Put the skill's text in the refusal under Claude Code**, so the hook
  loads it. A host may cut long hook output to a preview, and a text that
  was cut is not a load. A whole read has an extent the ledger records.

## Evidence and tests

Kernel property tests against the model. Hook tests for each row of the
table above. A harness test for a skill edited after its load. The same
rows in the two-host fixture
([#477](https://github.com/writfold-dev/writfold/issues/477)). Proofs,
unit and quality gates.

## Rollout

1. Laws: [#705](https://github.com/writfold-dev/writfold/issues/705).
2. Core under Claude Code:
   [#712](https://github.com/writfold-dev/writfold/issues/712).
3. The harness: [#723](https://github.com/writfold-dev/writfold/issues/723)
   first, then [#724](https://github.com/writfold-dev/writfold/issues/724).

## Unresolved questions

None for the owner.

## Decision log

- 2026-12-19: Drafted from the review in
  [#704](https://github.com/writfold-dev/writfold/issues/704) after reading
  `guard/ledger.rs`, `guard/require/saw.rs` and the harness's skill sites on
  `main`. Accepted under the owner's standing policy. Nothing is
  implemented.
- 2026-12-19: Owner decision: accepted as written. The owner chose to
  strike the direction RFC's host-satisfied whole read instead of building
  it ([#726](https://github.com/writfold-dev/writfold/issues/726)), so a
  guideline owed before an effect is a declared skill, and the host's load
  and a whole read of its file are the one fact this RFC defines.
