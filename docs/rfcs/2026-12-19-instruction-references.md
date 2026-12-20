---
rfc: "2026-12-19-instruction-references"
title: "References in instruction text"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-19
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/749"
milestone: "Flow gaps 5: closure"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: References in instruction text

From a review of field experience running agent flows under Claude Code
hooks ([#704](https://github.com/writfold-dev/writfold/issues/704)).

## Summary

`kb lint` reads the text a skill, an agent profile and a gate hand to an
agent, and checks the references in it that are written in one of seven
closed forms: five for a definition's id and two for a path. A reference
that names nothing defined is `text.ref-undefined`; a path that does not
exist is `text.path-missing`. Both are warnings. Free prose is not
guessed at: a project that wants a reference checked writes it in one of
the forms.

The same reading feeds the table of
[wired and used](2026-12-19-wired-and-used.md), so "which definition's
text names which" is generated and a hand-kept table of consumers is not
needed.

No decision at any site changes.

## Motivation

Seen in the field flow's instruction text: a pointer at a skill removed
months before; a configuration a neighbouring document required and the
skill did not list; a script that had moved; two documents that each
named the other as the source of truth; and a table of which skill uses
which check, kept by hand and wrong in one row.

Writfold's state, read from `main`: `kb lint` checks the references
between definition files (`ref.undefined`). It checks that an
`instructions_file` exists and stays inside its root. It does not open
the text. The text is where most references to other skills and to
scripts live, because it is where an agent is told what to do next.

## Behaviour

**What is read.** For every declared skill and agent profile, its
`instructions` string or its `instructions_file`; for every gate that
names an `instructions` file, that file. Markdown code spans and links
are read. Fenced and indented code blocks are not: they hold examples.

**The forms.** A code span whose whole content is one of these:

| Written | Names |
|---|---|
| `` `skill:<id>` `` | a skill |
| `` `agent:<id>` `` | an agent profile |
| `` `gate:<id>` `` | a gate |
| `` `deliver:<id>` `` | a delivery mode |
| `` `flow:<flow>` ``, `` `flow:<flow>.<row>` `` | a flow, or one of its rows |
| `` `path:<path>` `` | a file or directory, from the root that holds the definition |

and a Markdown link, inline or by reference definition, whose target is
relative: a file or directory, from the directory of the instruction
file. A target with a scheme, a target that starts with `/` or `#`, and
an autolink are left alone. A `#fragment` and a `?query` are dropped
before the path is looked up.

The id forms are the ones Writfold already writes: `gate:<id>` and
`saw:skill:<id>` in a rule, `deliver:<id>` in a plan step, `flow:<id>` in
the site file. `agent:` follows the directory, `.writfold/agents/`.

**The warnings.**

```text
warning[text.ref-undefined]: no skill diagram is defined
  --> docs/skills/review.md:14:22
  = named as `skill:diagram` in the instructions of skill review (.writfold/skills/review.toml)
  = help: did you mean `skill:diagrams`?

warning[text.path-missing]: scripts/check-links.sh does not exist
  --> docs/skills/review.md:31:9
  = named as `path:scripts/check-links.sh` in the instructions of skill review
```

- An id is resolved as `ref.undefined` resolves it: in the root that
  holds the definition and in the KB root. A KB-root text that names
  something only a repository defines is not reported when no repository
  is in view. A name whose definition file exists and has errors is not
  reported again.
- A path must exist in the work tree and stay inside its root. A path
  that leaves the root is `text.path-missing` with the reason `leaves the
  root`.
- An instruction file that cannot be read is an error, as today; it is
  never skipped. A file that is not UTF-8 is that error.
- No network and no clock. Nothing is run: whether a named program or its
  subcommand exists is for a gate.

**The generated table.** `writfold kb policy --use` shows text references
in both directions, marked, and `agent inspect` prints the references of
a profile's closure:

```text
skill review    named-by=agent reviewer   names=skill:diagrams (text), path:scripts/check-links.sh (text)   record=…
skill diagrams  named-by=skill review (text) !text-only   record=…
```

`!text-only` says the definition is named by instruction text and by
nothing a site reads. It is not a warning.

**What an existing setup can notice.** New warnings from `kb lint`, which
`--deny-warnings` turns into a failure, in a KB whose instruction text
already uses a form (most likely `gate:<id>` and relative links).

## Proof obligations

None: no decision logic changes. Two notes on the claims the warnings
make:

- "Is not defined" is a claim of absence over the definitions of a kind.
  It is made through `account::search(whole, found)`, as `ref.undefined`
  makes it: when a definition file of that kind did not parse, the
  reference is not reported.
- "Does not exist" is one lookup in the file system and claims nothing
  beyond it.

**Tested and unproved.** The reader of code spans and links, with a
corpus: nested backticks, a span inside a link, a link inside a list, a
reference definition, a fenced block with a form inside it (not read), a
span with a form and more text (not a reference). The resolution in both
roots. Each code, and a reference defined in the KB root and not in the
repository in view (no warning).

**Referent** (law R). A reference is a span or a link in one of the
forms, in text a definition hands to an agent. A warning says the form
names nothing in the roots in view. It says nothing of prose that names
a thing some other way.

**Universe** (law U). The instruction text of the definitions in view.
The lint prints how many texts it read and how many references it
checked; text outside a definition (a project's own instructions file, a
page nobody declares) is not in it.

**Site.** None.

## Design

The reader is small and Writfold's own: backtick runs for spans, and
`[text](target)` and `[label]: target` for links, with fenced blocks
skipped. No Markdown library is added; the forms are closed so that this
is enough. It returns references with their line and column, and the
definition graph
([#766](https://github.com/writfold-dev/writfold/issues/766)) takes them
as edges of kind `text`.

The host's own skill file (`.claude/skills/<id>/SKILL.md`) is read when a
skill binds it with `instructions_file`, which is how one skill has one
text ([skill witness](2026-12-19-skill-load-witness.md),
`skill.two-texts`).

## Compatibility and reversibility

Nothing is kept for compatibility. No file format changes. Removing the
two codes removes the feature.

## Alternatives

- **Guess references from prose** (a word that equals a skill's id, a
  code span that looks like a path). Declined. A guess is right until a
  skill is named `review`, and a check that is sometimes wrong is turned
  off. The field's guards were lists of spellings; this would be one.
- **Any code span that holds a `/` is a path.** Declined for the same
  reason: command lines, globs and examples hold slashes.
- **Forms for tools and guard rules.** Not yet. The issue names five
  kinds; a sixth is one table row when someone needs it.
- **Warn when a skill's text names a tool its `tools` does not list.**
  Not proposed here. It is exact, and it is a second kind of finding
  (granted, not defined); reopens with a case.
- **Detect two documents that each call the other the source of truth.**
  Out of reach without reading prose. The lint can show the cycle of
  references in the table; which of two texts governs is a sentence.
- **Errors instead of warnings.** No: text is advice, and a dangling
  pointer in advice does not make a definition invalid.
  `--deny-warnings` is there for a project that wants it to block.
- **Check that a named program exists.** Not in scope, as in the issue:
  that is running it, and belongs in a gate.

## Evidence and tests

The reader's corpus. Lint tests for each code in a skill's inline
instructions, a skill's file, a profile's file and a gate's file; for
each id form and both path forms; for the two-root cases; for an
unreadable file. A golden file for the table rows. `docs/guide/agents.md`
gains the forms and one example.

## Rollout

1. The definition graph:
   [#766](https://github.com/writfold-dev/writfold/issues/766).
2. The reader, the two codes and the table's text edges:
   [#749](https://github.com/writfold-dev/writfold/issues/749).
3. `def.unreferenced` then reads those edges
   ([#747](https://github.com/writfold-dev/writfold/issues/747)).

## Unresolved questions

None for the owner.

## Decision log

- 2026-12-19: Drafted from
  [#749](https://github.com/writfold-dev/writfold/issues/749) after
  reading `agents/manifest.rs`, `defs/lint_refs.rs` and the gate
  definition's `instructions` key on `main`. Decided here: seven closed
  forms, five of them ids; code blocks are not read; no Markdown
  dependency; both codes are warnings. Accepted under the owner's
  standing policy (blanket approval of the closure programme, 19 December
  2026). Nothing is implemented.
