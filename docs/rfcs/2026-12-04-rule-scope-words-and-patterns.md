---
rfc: "2026-12-04-rule-scope-words-and-patterns"
title: "A rule's scope, told or doubted: `command_has`, `command_lacks`, and tool-name patterns"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-04
updated: 2026-12-19
issue: "https://github.com/writfold-dev/writfold/issues/397"
milestone: "v0.6.0-dev.72"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A rule's scope, told or doubted

Ask 2.5 and the first item of ask 2.7 of the second feedback of 4 December
2026 ([#391](https://github.com/writfold-dev/writfold/issues/391)), a user
report from a gated agent setup on v0.6.0-dev.66. It extends
[guard rules](../guide/hooks.md#guard-rules) and the delivery guard's
routes under law S of
[referents, remainders and sites](2026-11-27-referents-remainders-sites.md).
The law comes first, then the kernels, then the wiring.

## Summary

Two additions to what a rule names, both under the law the scope keys
`repos` and `agents` already obey: a rule is left out of a call only on a
told answer, and a doubt keeps the rule.

A `commands` rule may add `command_has` and `command_lacks`: words that
the matched simple command must hold, or must not hold, for the rule to
judge it. A word the reader could not read, because it holds an
expansion, is a doubt.

A `tools` list of a guard rule, and a tool route or `tools` entry of the
delivery guard, may end a name in `*`: `mcp__forge__*` names every tool
whose name begins `mcp__forge__`. A pass list (`local_tools`) takes exact
names only.

A rule without the new keys, and a name without `*`, decide as they do
today.

## Why the proofs missed it

The field cases. A shell convention ("no `2>/dev/null` on a read", "no
`--force`") was written in prose and broken 22 times in a week. An
outbound guard named one tool; a sibling tool of the same server posted 21
replies that nothing judged.

1. **No verdict was wrong.** Neither convention was a rule Writfold could
   be given. A call no rule names passes by law (`Calculus.Site.decide`,
   the `noMatch` row), stated and proved. The guide says of the first case
   "a rule reads words, not flags" (`docs/guide/hooks.md:304`) and of the
   second "exact tool names" (`:193`).
2. **What makes a call `noMatch` is under no law.** `command.named` is
   declared out as "a parser, not a judgment" (`laws/laws.toml`, the
   `[[out]]` row), and a tool name is compared with `==`
   (`crates/writfold-kb/src/guard/matched.rs:170`;
   `guard/delivery_body.rs:71`; `guard/outbound.rs:159`). Each returns a
   boolean, and its `false` is a pass.
3. **The other scope keys have the law these lack.** `repos` and `agents`
   go through `guard.applies`, linked to `Calculus.Site.applies` over two
   `Tri` answers, with `skip_needs_told` and `doubt_keeps_rule`: a
   repository or an actor that cannot be told keeps the rule. For
   `commands` there is no doubt value at all, so there is nothing a doubt
   could keep.
4. **So a new matcher written the old way would open a hole.** A boolean
   `command_lacks = ["--dry-run"]` leaves the rule out when the command
   holds `$FLAGS`, which may be `--dry-run` or may not. The specification
   that avoids it is the one the calculus already has.

Root cause: decided at a parse boundary, with no law above it and no way
to say "cannot tell". The meaning of the existing first-words match is not
widened here (see Unresolved questions); the new keys are born under the
law.

## The law (calculus first)

No new law. Two instances of laws that stand, and one statement that the
new keys change nothing when absent.

```lean
/-- What a list of words says of a command's words. A word the reader
could not read (it holds an expansion) is `none`. Some listed word is
among them: `yes`. None is, and every word read: `no`. None is, and some
word did not read: `unknown`. -/
def hasWord {W : Type} [DecidableEq W] (listed : List W) (words : List (Option W)) : Tri :=
  search (none ∉ words) (words.any fun w => w.any (· ∈ listed))

/-- A listed word that is present is a witness, whatever else did not read. -/
theorem has_word_yes_iff {W : Type} [DecidableEq W] (l : List W) (ws : List (Option W)) :
    hasWord l ws = .yes ↔ ∃ w ∈ l, some w ∈ ws

/-- Law U at a command's words: "it holds none of these" needs every word
read. An instance of `absence_needs_whole`. -/
theorem unread_word_never_no {W : Type} [DecidableEq W] (l : List W) (ws : List (Option W))
    (h : none ∈ ws) : hasWord l ws ≠ .no

/-- A rule with word keys judges a command through `Site.applies`:
`command_has` is what must be included, `command_lacks` what excludes. An
absent `command_has` is `.yes`; an absent `command_lacks` is `.no`. -/
def Site.appliesWords (has lacks : Tri) : Bool := Site.applies has lacks

/-- A command whose words could not all be read keeps the rule, unless a
listed `command_lacks` word is plainly there. From `doubt_keeps_rule`. -/
theorem word_doubt_keeps_rule (has lacks : Tri) (hh : has ≠ .no) (hl : lacks ≠ .yes) :
    Site.appliesWords has lacks = true

/-- A rule without word keys judges what it judged. From `unscoped_applies`. -/
theorem no_word_keys_unchanged : Site.appliesWords .yes .no = true
```

A tool's name is always told (the event carries it), so a pattern is the
told case of `Site.applies` (`applies_told`), and needs only its own
table.

## Proof obligations

- **Kernels**, in `crates/writfold-core/src/command/mod.rs`:
  - `among(listed: &[Vec<u8>], words: &[Vec<u8>]) -> bool`: some word of
    `words` is a listed word, or is a listed word followed by `=` and a
    value (`--force=now` is `--force`, as rule 5 of the reader already
    treats `--name=value`).
  - `has(found: bool, all_read: bool) -> Fact` is `account::search`,
    called with `all_read` = no word of the command holds an expansion.
    No new function.
  - `takes(pattern: &[u8], name: &[u8]) -> bool`: `pattern` is `name`; or
    `pattern` ends in `*` and `name` begins with the rest. A `*` anywhere
    else is refused when the file is loaded.
- **Theorems**, in `proofs/Writfold/Command.lean` and
  `proofs/Writfold/Guard.lean`:
  - `among_spec`: `true` exactly when some word is a listed word or a
    listed word with `=value`.
  - `takes_spec`: the table. `takes_exact`: with no `*` in `pattern`,
    `takes pattern name` is `bytes::same pattern name`, so every list
    written today decides as it does today.
  - `takes_only_adds`: a name an exact entry takes, the entry with a `*`
    appended takes.
  - `has_implements`: the composition with `account::search` implements
    `Calculus.hasWord`.
  - `words_applies`: the rule judges the command exactly as
    `Site.appliesWords` says, through the linked `guard.applies`.
- **Links**, in `laws/laws.toml`:
  - `command.among` implements `Calculus.hasWord`'s witness
    (`has_implements`), under `has_word_yes_iff` and
    `unread_word_never_no`.
  - `guard.applies` keeps its link to `Calculus.Site.applies` and gains
    `word_doubt_keeps_rule` and `no_word_keys_unchanged`.
  - `command.takes` is declared out with `command.named`'s reason (a
    parser; `takes_spec`). The decision above it is `guard.applies` in
    its told case.
- **Mutants:** `has-unread-is-no` (an unread word reads as absent; breaks
  `unread_word_never_no`); `lacks-doubt-drops-rule` (breaks
  `word_doubt_keeps_rule`); `among-first-word-only` (breaks `among_spec`);
  `takes-everything` and `takes-ignores-prefix` (break `takes_spec`);
  `takes-star-changes-exact` (breaks `takes_exact`).
- **Tested and unproved, and said so:** the reader's split of a line into
  words, and which words hold an expansion (its corpus, extended with
  redirections and flags); joining a redirection written apart from its
  target; the keys' parsing and `kb lint`. In
  `crates/writfold-kb/tests/guard_rules.rs`, one test per row of the
  table under Behaviour, and each existing golden byte-identical.
- **Referent:** a word is a word of the simple command the rule's first
  words matched, as the reader split it, after those first words. A tool
  is the event's tool name. Neither is resolved by convention.
- **Universe:** the words of that one simple command. The remainder is a
  word that holds an expansion; the refusal names it (`cannot tell
  whether git push holds --force: "$FLAGS" is not read`).
- **Site:** the guard site. A rule kept on a doubt is judged like any
  matched rule; nothing new is undecided.
- **Model:** none.

## Behaviour

```toml
# .writfold/guards/no-force-push.toml
schema = "writfold-guard-rule/1"
id = "no-force-push"
event = "pre-tool-use"
commands = ["git push"]
command_has = ["--force", "-f"]
require = ["never"]
action = "deny"
mode = "audit"
description = "a forced push is a person's call"
```

| The call | `command_has = ["--force", "-f"]` | `command_lacks = ["--dry-run"]` |
|---|---|---|
| `git push origin main` | not judged: told absent | judged |
| `git push --force origin main`, `git push origin main -f` | judged | judged |
| `git push --force=now` | judged | judged |
| `git push --force-with-lease` | not judged: another word | judged |
| `git push -fu origin main` | not judged: a cluster is another word; list it | judged |
| `git push --dry-run` | not judged | not judged: told present |
| `git push $FLAGS origin main` | judged: a doubt keeps the rule | judged: a doubt keeps the rule |
| `git push --dry-run $FLAGS` | judged: a doubt keeps the rule | not judged: `--dry-run` is plainly there |
| `git commit -m "--force"` (a rule on `git commit`) | judged: the value is a word | — |

A redirection is a word of its command: `command_has = ["2>/dev/null"]`
on `commands = ["cat", "grep", "rg"]` judges `grep x f 2>/dev/null`, and
`2> /dev/null` written apart is compared joined. With `require =
["never"]` the rule refuses; with `mode = "audit"` it soaks first, and
`guard log` counts what it would have refused.

`command_has` and `command_lacks` are refused without `commands`, and on a
`stop` rule. Each word is one shell word, with no blank.

**Tool-name patterns.**

```toml
# a guard rule
tools = ["mcp__forge__*"]

# .writfold/deliveries/guard.toml
routes = ["mcp__forge__*: mode=pr-comment field=body"]
tools = ["mcp__chat__*"]
```

A tool the pattern takes whose input has no string at the route's field is
unread, and under a route an unread body is denied, naming the field: one
route over a family refuses the member that does not fit it. `local_tools`
takes exact names; a pattern there is refused (`value.form`), because a
pass list would then pass a tool nobody has looked at
(`local_never_refuses`).

`kb lint` and the refusals list the new keys. `kb policy` shows them on
the rule's row.

**What an existing setup can notice:** nothing, unless a rule or a route
uses the new keys or a `*`. An older binary refuses such a file at its
line.

## Design

1. The reader gives, for a matched simple command, its words after the
   rule's first words, each with its `expands` flag (`Word.expands`
   exists today).
2. `Rule` gains `command_has` and `command_lacks`. `matched::groups`
   computes the two facts for a matched invocation and asks
   `guard.applies` before the rule joins a group, where `repos` is asked
   today.
3. `takes` replaces `==` at the three tool comparisons, and
   `shell::matches` is untouched.
4. `rule_check` and `config_check` parse and check the keys.

## What this does not give

- **Not what a flag means.** `-f` is forced for `git push` and "file" for
  `tar`. A rule names words under the commands it lists; it does not know
  options. A cluster (`-fu`), an abbreviation (`--forc`) and an alias are
  other words: each is a miss, and the guide says so.
- **Not the inside of a program that runs its arguments.** `bash -c`,
  `eval`, `xargs` and a script are not followed, as today.
- **A value that equals a listed word counts.** For `command_has` that
  judges more. For `command_lacks` it leaves a rule out: `-m "--dry-run"`
  reads as holding `--dry-run`. Prefer `command_has` for a rule that must
  not be escaped.
- **Not a schema for a tool's input.** That is
  [#146](https://github.com/writfold-dev/writfold/issues/146).

## Compatibility and reversibility

New optional keys in files a team writes, and a new meaning for a trailing
`*` in a tool name, which no tool name holds today. Reverting removes
them; no record holds either.

## Alternatives

- **A regular expression over the command line.** Declined: it reads
  text, not words, so quoted text and here-document bodies match; the
  reader exists so that they do not.
- **Boolean matchers, as the report sketched.** Declined for the hole
  under point 4 above.
- **Globs anywhere in a name (`mcp__*__post`).** Not in this slice: the
  prefix form covers a server's family, which is the field case, with a
  two-line kernel.
- **Patterns in `local_tools`.** Declined; see Unresolved questions.
- **A team's own hook that greps the line.** It works today and gets no
  audit mode, no guard log and no `kb policy` row, which are what the
  report wants a convention to soak under.
- **Do nothing.** The prose rule keeps drifting, and the mission asks for
  "enforcement of the prose rules agents are given"
  ([mission](../writfold/mission.md#skill-and-agent-manifests-owner-25-november-2026)).

## Evidence and tests

- Read on `main` at `d02f3239`. Nothing was run. The matcher family, for
  the [decision-site inventory](../writfold/decision-sites.md), added
  there in step 1:

| # | Site | Decides | Lean | Class |
|---|---|---|---|---|
| M1 | `guard/rules.rs:205-207` `Rule::names` | a rule's first words name a command | `named_spec`; declared out | B: `false` is a pass, no doubt value |
| M2 | `guard/matched.rs:170` | a `tools` rule names a tool | – | C: `==` |
| M3 | `guard/delivery_body.rs:71`, `guard/outbound.rs:159` | a listed or local tool | – | C: `==` |
| M4 | `guard/delivery_body.rs:137`, `guard/outbound.rs:140` | a route, a listed command, a `local` entry names a command | `named_spec` | B |
| M5 | `guard/paths.rs` `admits` | a `paths` glob takes the edited file | – | C |
| M6 | `guard/matched.rs:172` `spawned` | a `spawns` pattern takes a spawn | a spawn that does not tell its type keeps the rule | C |
| M7 | `guard/outbound.rs:26-37` `opaque` | a member runs its arguments | – | C: the delivery guard gives it the policy; a guard rule reads it as not named |
| M8 | `guard/witness.rs:38-53` `names` | what a `saw:` pattern names | – | C: row L3 of the second family |

- Gates: proofs (drift, `lake build`, axiom audit, mutants), then quality
  and unit.

## Rollout

1. **The law and the inventory rows.** `hasWord`, `Site.appliesWords` and
   their theorems; `laws.md` regenerated; rows M1 to M8. (v0.6.0-dev.74)
2. **Kernels, theorems, links and mutants**, recorded by the claims run.
   (v0.6.0-dev.74)
3. **Wiring:** tool-name patterns first (three comparisons), then the two
   word keys, with the guide, `kb lint` and `changes.md`.
   (v0.6.0-dev.74)

## Unresolved questions

1. **Owner:** should a program that runs its arguments be a doubt for a
   `commands` rule too (row M7), so that under `posture = "ask"` or
   `"deny"` such a call is asked or refused when some rule names
   commands? *Default: no. A commit message written with `$(cat <<EOF …)`
   is opaque by the delivery guard's reading, so every such commit would
   be stopped. It stays a stated miss for guard rules; the delivery
   guard's `unclassified` policy is where a team counts them.*
2. **Owner:** patterns in `local_tools`? *Default: no; a team that finds
   the exact list too long says so with its count, and the question is
   reopened with that number.*
3. **Owner:** should `saw:shell:` take the word keys? *Default: no; no
   field case.*

## Decision log

- 2026-12-04: drafted from ask 2.5 and the first item of ask 2.7 of #391
  after reading the matchers on `main`. The matchers go under
  `Site.applies` so that a word that did not read keeps the rule. Patterns
  are refused in a pass list. Accepted under the owner's standing
  acceptance; not yet reviewed by the owner. Nothing is implemented.
- 2026-12-05: implemented for v0.6.0-dev.72 (milestone v0.6.0-dev.74).
  Amended in the doing: the kernels are a new top-level module,
  `writfold_core::rulescope`, not `command/mod.rs`, so that no existing
  translation file or mutant cone moves (#402), and are named so that no
  last name part is a field the proofs write (`among` is `any_listed`,
  with `word_names` and `listed_names` under it; `takes` is
  `pattern_takes`, whose parameter is `tool`, since Lean reserves
  `name`). `hasWord` takes the relation by which a listed word names a
  word as a parameter (the kernel's: the word, or the word with
  `=value`), and the composition with `account::search` is a kernel,
  `word_fact`, linked to it; `in_word_scope` asks `guard::applies` with an
  absent key as `Met`/`Unmet` and is linked to `Site.appliesWords`, which
  carries `word_doubt_keeps_rule` and `no_word_keys_unchanged` (the
  `guard.applies` link is unchanged). `has-unread-is-no` and
  `lacks-doubt-drops-rule` are core mutants over the law, beside
  `has-word-misses-witness` and `words-absent-has-excludes`; the kernel
  mutants are `among-first-word-only`, `takes-everything`,
  `takes-ignores-prefix`, `takes-star-changes-exact` (which breaks
  `pattern_takes_spec`; `takes_exact` is derived from it),
  `begins-skips-first`, `word-names-ignores-value`,
  `listed-names-skips-last`, `word-fact-unread-unmet`,
  `scope-absent-has-excludes` and `scope-ignores-lacks`. A tool route over
  a family names the member, not the pattern, in its denials. The RFC's
  `among_spec` is `listed_word_spec`: `find` has an `among_spec`, and a
  second file declaring the name would bind it to that claim. Rows M1 to
  M8 are in the decision-site inventory with where each stands.
- 2026-12-19: unresolved question 1 (a program that runs its arguments, as
  a doubt for a `commands` rule) is taken up by
  [2026-12-19-opaque-members-and-valued-words](2026-12-19-opaque-members-and-valued-words.md),
  which proposes yes under `ask` and `deny` once literal substitutions are
  read, and changes `word_names` for a word with a value. Nothing here
  changes until that RFC is built.
