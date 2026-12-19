---
rfc: "2026-12-19-opaque-members-and-valued-words"
title: "Members nobody read, and words with a value"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-19
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/707"
milestone: "Flow gaps 1: laws"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Members nobody read, and words with a value

From a review of field experience running agent flows under Claude Code
hooks ([#704](https://github.com/writfold-dev/writfold/issues/704)).

## Summary

Three changes to how a command is read and what a doubt about it gets:

1. The reader follows what it can read: a shell's literal `-c` argument,
   `eval` of literal words, a command substitution with literal text, and
   the inner command of `xargs`, `find -exec`, `watch`, `timeout`, `nice`
   and `time`.
2. A flag written with a value (`--draft=false`) is a doubt about the listed
   word, not the listed word. A doubt keeps the rule.
3. Under posture `ask` or `deny`, a member that still nobody read makes the
   call undecided where some rule names commands. Under `open` it stays a
   stated miss.

This answers, with field evidence, the open owner question of the
[rule-scope RFC](2026-12-04-rule-scope-words-and-patterns.md) (row M7).

## Motivation

Guards in the field flow matched command text. Every one of these went past
them, and each was seen there: the guarded command inside `bash -c` or
`sh -c`; behind `xargs`; behind an alias; a flag given as `--draft=false`
where the guard looked for the flag's name; a file written by a shell
command where the guard watched the edit tools.

Writfold reads a command instead of matching text, and it names what it did
not read on a refusal (`Calculus.call_whole_iff`,
`guard/refusal.rs::RUNS_ARGUMENTS`). Three of the same holes are still
open:

- `docs/guide/hooks.md` lists `bash -c`, `sh -c`, `eval`, `xargs`,
  `find -exec`, `watch` and backquotes as not followed: "a miss, never a
  refusal". `guard/outbound.rs::opaque` also counts any `$(`.
- `rulescope::word_names` (`crates/writfold-core/src/rulescope.rs:44-52`)
  says a listed word followed by `=` and a value is the listed word. Under
  `command_lacks = ["--draft"]`, `gh pr create --draft=false` is left out
  of the rule.
- The earlier RFC asked whether a program that runs its arguments should be
  a doubt for a `commands` rule, and defaulted to no, because a commit
  message written as `"$(cat <<EOF … EOF)"` is opaque by the delivery
  guard's reading and every such commit would be stopped.

The third is what the first change removes: once a literal substitution is
read, that commit message is a `cat` with a here-document, and nothing is
left over.

## Behaviour

| Command | Today | With this RFC |
|---|---|---|
| `bash -c 'git push origin main'` | not judged | `git push origin main` is a member |
| `sh -c "cd api && git commit -m x"` | not judged | two members, the second in `api` |
| `git commit -m "$(cat <<'EOF' … EOF)"` | judged; the substitution is opaque to the delivery guard | judged; the substitution is `cat`, read |
| `git ls-files \| xargs git add` | `xargs` not judged | `git add`, words not all read |
| `find . -name '*.md' -exec gh gist create {} \;` | not judged | `gh gist create`, words not all read |
| `bash -c "$CMD"`, `eval "$X"`, `ssh host make` | not judged | left; under `ask` or `deny` the call is undecided |
| `gh pr create --draft=false`, rule with `command_lacks = ["--draft"]` | rule left out | rule kept |
| `gh pr create --draft`, same rule | rule left out | rule left out |

A member read through a shell is judged like a member written with `&&`.
Reading stops at depth 4; deeper is left. An inner command whose arguments
come from elsewhere (`xargs`, `find -exec`) has its first words read and
the rest marked not all read: a rule that names it applies, a
`command_has` witness is enough, and "none of these words" is unknown
(`Calculus.hasWord`), so the rule is kept.

A list entry may carry its value: `command_lacks = ["--draft=true"]` names
exactly that word.

Under a closed posture the refusal for a left member reads:

```text
writfold guard: not decided: bash -c "$CMD" runs its arguments, and rules here name commands
next: write the command out, or ask the operator
```

## Proof obligations

**Kernels.**

- `rulescope::word_names` answers a `Fact`: met for the listed word itself
  (or the entry with its value, exactly); unknown for the listed word
  followed by `=` and another value; unmet otherwise. `word_fact` joins the
  answers over the words (a witness is enough; an unknown with no witness
  is unknown).
- A site-basis kernel in `crates/writfold-core/src/guard/call.rs`:
  `with_left(judged, left, names_commands) -> Basis`. A refusal is kept;
  otherwise a left member where some rule in view names commands gives
  `Undecided`; otherwise `judged`.

**Theorems.**

- `valued_word_is_doubt`, `exact_word_unchanged`. With the proved
  `word_doubt_keeps_rule`, a valued word keeps the rule under both keys.
- `left_never_passes_closed`: under a posture other than open, a call with
  a left member where rules name commands does not pass (by
  `closed_pass_iff`).
- `left_open_unchanged`: under open, the decision is today's.
- `refusal_survives_left`: a rule's refusal is the decision whatever was
  left.
- `no_left_unchanged`: with nothing left, the basis is `judged`.
- `read_through_only_narrows`: adding members to a call never turns a
  non-pass into a pass, over the join a call's members already use.

**Mutants.** `valued-word-is-met`, `left-passes-closed`,
`left-drops-refusal`.

**Tested and unproved.** The reader itself (splitting, quoting, which
programs run their arguments, the depth bound), with corpus rows in
`crates/writfold-core/src/command/corpus.rs` for each form in the table.

**Referent.** "Read" means the reader produced the member's words from
literal text. A word with an expansion in a position that is run as a
program is not read.

**Universe** (law U). The members of a call. Reading through moves members
from the remainder into the judged part; `call_whole_iff` is unchanged, and
a call with a left member is still not whole.

**Site.** `pre-tool-use` on both hosts. The delivery guard's `unclassified`
policy is unchanged; it sees fewer opaque members.

## Design

The reader gains a recursive step with a depth counter and a table of
programs whose trailing words are a command. `opaque` shrinks to what is
still left. The harness's `run` is contained whatever the command says; the
same reader names what is judged there.

## Compatibility and reversibility

Commands that passed unjudged are now judged, and some will be refused by
rules that always named them. Under `open` nothing else changes. Under
`ask` or `deny`, a command built from a variable is asked or refused; the
guide says so. No format changes.

## Alternatives

- **A falsy-value table** (`=false`, `=0`, `=no`). Declined: programs
  disagree about values, and a doubt costs one kept rule.
- **A site key for what a left member gets**, apart from the posture.
  Declined: the posture is already the answer for what was not decided, and
  one more key is one more thing to leave at its default.
- **Follow scripts, aliases and Makefile targets.** Out of reach: deciding
  what a program does is running it. The place for these is where the
  effect happens, not where it is typed: the harness's contained `run` and
  publish site, and under Claude Code Git's own hooks
  ([#722](https://github.com/writfold-dev/writfold/issues/722)).
- **A `kinds = ["write"]` rule that also judges files written by a shell
  command.** Not proposed: a redirection can be read, a program's writes
  cannot. The harness detects them after the fact; under Claude Code the
  commit is where they are held.

## Evidence and tests

Kernel property tests against the model. Reader corpus rows. Hook tests
for each row of the table under each posture. Timing inside the hook
budgets with the depth bound reached.

## Rollout

1. Laws: [#707](https://github.com/writfold-dev/writfold/issues/707).
2. The reader: [#714](https://github.com/writfold-dev/writfold/issues/714).
   The two doubts at the site:
   [#715](https://github.com/writfold-dev/writfold/issues/715).
3. The harness and the fixture:
   [#725](https://github.com/writfold-dev/writfold/issues/725).

## Unresolved questions

None. The earlier owner question is answered here with its default
reversed, for the closed postures only.

## Decision log

- 2026-12-19: Drafted from the review in
  [#704](https://github.com/writfold-dev/writfold/issues/704) after reading
  `rulescope.rs`, `guard/outbound.rs` and the command reader on `main`.
  Accepted under the owner's standing policy. Nothing is implemented.
- 2026-12-19: Owner decision: accepted as written. The owner also asked
  that every gap of the review be closed and not only stated. A file
  written by a shell command still cannot be judged before the call
  (Alternatives, last item). What is added is a report after it, under
  Claude Code as in the harness:
  [#748](https://github.com/writfold-dev/writfold/issues/748), with its
  own RFC and its cost first.
- 2026-12-19: The report after the call is designed in
  [a file a shell call wrote](2026-12-19-shell-written-files.md).
