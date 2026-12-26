---
rfc: "2026-12-26-one-owner-per-concept"
title: "One owner per concept: a table of owners that the quality gate holds, and what a second implementation must show"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: https://github.com/writfold-dev/writfold/issues/1672
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One owner per concept

## Summary

Writfold does several things in two or more ways that have drifted apart:
the `/` and `@` lists of the prompt, two normalisers of a repository's URL,
eight readers of Git's configuration, three rules for where the KB is, two
supervisors of a child process, seventeen ways to replace a file. Each
second implementation was written by someone who did not know of the
first, and nothing told them.

This RFC adds one file, `owners.toml`, and one step of `xtask quality` that
holds it. A row names a concept, the module that owns it, and the marks by
which a second implementation is recognised in source: a path, a literal, or
the shape of an item. A mark outside the owner fails the gate. For a job
made of parts, a row lists its callers and what each does itself, and two
callers that do the same part themselves fail. A second
implementation that must exist is listed in the row with the test that holds
it equal to the first and one line that says why. The list of present
breaches is recorded when a row is added and can only shrink, as `against`
does in `boundaries.toml`.

It generalises two rules that already work: `plain-read`
([#1568](https://github.com/writfold-dev/writfold/issues/1568)) and the
check in `apps/writfold-agent/tests/isolation.rs`
([#1032](https://github.com/writfold-dev/writfold/issues/1032)). It moves
no code and decides nothing about any product behaviour.

## Motivation

The read of 26 December 2026
([#1672](https://github.com/writfold-dev/writfold/issues/1672)) found, on
`main` at `dd64ac4e8`:

| Concept | Implementations | Differ today |
|---|---:|---|
| The key of a repository's URL | 2 | yes, run ([#1673](https://github.com/writfold-dev/writfold/issues/1673)) |
| Reading Git's configuration | 8 | yes, run beside Git ([#1674](https://github.com/writfold-dev/writfold/issues/1674)) |
| Which KB | 3 | yes, run ([#1676](https://github.com/writfold-dev/writfold/issues/1676)) |
| The harness file: reader, folder, load | 2 readers, 4 folder rules | yes, run ([#1677](https://github.com/writfold-dev/writfold/issues/1677)) |
| Supervising a child process | 2 and 5 small | yes, by reading ([#1678](https://github.com/writfold-dev/writfold/issues/1678)) |
| Replacing a file | 17 sites, 4 levels | yes, by reading ([#1679](https://github.com/writfold-dev/writfold/issues/1679)) |
| A terminal test's driver and fake provider | 46 each | 24 waits, 33 providers ([#1680](https://github.com/writfold-dev/writfold/issues/1680)) |

In every row the first implementation was in the tree when the second was
written. The existing checks could not see it. `boundaries.toml` orders
modules and says nothing of what a module is for. The laws register ties a
kernel to its theorem and is silent about a second function that decides
the same thing outside the kernel. Review did not catch it either: a
reviewer of a diff sees the new function, not the old one in another crate.

Two places already have the rule in a small form, and in both the
divergence stopped:

- `plain-read`: in `writfold-kb` a file is read through `files.rs`; the
  standard library's readers are refused in every other module
  (`tools/writfold-xtask/src/rust_safety.rs:64`). Since then there is one
  reader.
- `isolation.rs`: a test that starts a program past the two helpers fails.
  Since then no test writes into the operator's home.

Both are a mark (a path as written) and an owner (one file). This RFC makes
that a table.

## Behaviour

### What a contributor sees

A change that writes `std::fs::rename` in `apps/writfold-agent/src/efforts.rs`:

```text
$ cargo run -q -p writfold-xtask -- owners
apps/writfold-agent/src/efforts.rs:70: `fs::rename` is `replace-a-file`, owned by crates/writfold-runtime/src/fs/replace.rs
  use writfold_runtime::fs::replace, or list this module in owners.toml with the test that holds it equal and the reason
OWNERS failed: 1 mark outside its owner (0 listed, 0 against)
```

The same step runs inside `xtask quality`. It reads source and
`owners.toml` only, needs no build, and takes under a second (it walks the
files the syntax audit already parses).

### The file

```toml
# One owner per concept (RFC 2026-12-26). A mark outside the owner fails
# `xtask quality`. `against` is what broke the rule when the row was added;
# it only shrinks: cargo run -q -p writfold-xtask -- owners --lower

[[concept]]
name = "replace-a-file"
what = "write a file whole, so that a reader sees the old one or the new one"
owner = "crates/writfold-runtime/src/fs/replace.rs"
marks = [
  { path = "fs::rename" },
  { path = "fs::hard_link" },
]
evidence = "kill test at each step; two writers"   # what the owner carries
second = [
  { module = "crates/writfold-kb/src/write/atomic.rs", held_by = "spec/KbWrite.tla", why = "several files and a staged directory under one lock" },
  { module = "apps/writfold-agent/src/tools/edit.rs", held_by = "spec/HarnessEdit.tla", why = "the recheck of the digest is part of the protocol" },
]
against = [
  { module = "apps/writfold-agent/src/efforts.rs", sites = 1 },
  # ...
]
```

A mark is one of three kinds, each already within reach of the syntax
audit in `tools/writfold-xtask`:

| Kind | Example | Matches |
|---|---|---|
| `path` | `fs::rename`, `Command::spawn`, `SystemTime::now` | a path as written or imported, as `plain-read` does |
| `literal` | `"harness.toml"`, `"XDG_CONFIG_HOME"`, `"WRITFOLD_KB"`, `"[remote \""` | a string literal that contains it, outside tests |
| `item` | `enum` with variants `Up` and `Down`; `fn wait_for` in `tests/*.py` | the shape of a definition |

`owner` is a file, or a directory for a concept that is a module tree. A
row may say `in = "crates/writfold-harness-view"` to hold only inside one
crate.

### What a second implementation must show

A second implementation is allowed in exactly one way: a `second` entry
with `held_by` and `why`. `held_by` names a test, a model or a script that
fails when the two disagree: a differential test over a corpus, a model
tied through `bounded.toml`, or a property test. The step checks that the
named file exists; it does not judge the reason. Two pairs in the tree
already meet this and would be the first entries:

- the origin of a URL in `crates/writfold-harness/src/web.rs` and in
  `writfold-fetch`: the harness may not depend on the fetch crate, and the
  agent tests that the two agree on a corpus;
- the TOML subset of `writfold_sources::defs` and `tomllib`:
  `scripts/toml_subset.py`.

### Callers that do part of the job themselves

A mark finds a second implementation that touches the same primitive, names
the same file or has the same shape. Some concepts have none of these: they
are a job made of parts. For those a row lists its callers, and each caller
says which parts of the job it does itself:

```toml
[[concept]]
name = "rows-under-the-prompt"
what = "a word in the prompt opens a list: where the word may begin, what matches it, how the rows are ranked, drawn and moved in, what a pick puts in the prompt"
owner = "crates/writfold-harness-view/src/list.rs"
callers = [
  { module = "slash", own = ["where the word may begin", "what matches", "the ranking"] },
  { module = "paths", own = ["where the word may begin", "what matches", "the ranking", "the drawing"], held_by = "" },
]
```

The step takes the references between modules from the graph that
`xtask boundaries` already builds. A module that names the owner and is not
in `callers` fails. A part that two callers both list as `own` fails unless
a `held_by` names what holds the two equal.

### Would it have caught `/` and `@`

No mark would have: the two lists share the focus and the keys
(`slash::Key` wraps `list::Key`, and both hold a `list::List`), and differ
in parts that have no primitive. `/` opens when the whole prompt begins
with it (`slash.rs:341`, `shows`); `@` opens for a word at the cursor,
anywhere (`paths.rs:35`, `word`). Each matches and ranks by itself, and
`@` draws its own rows (`paths/files.rs:131`).

The `callers` part would have asked the question on the day. `list.rs` was
cut out of `/` on 22 December; `@` became a caller on 23 December. With the
row above, that change fails until `paths` is listed, and its entry has to
say that it does "where the word may begin", "what matches" and "the
ranking" itself, which `slash` already does itself. Two callers with the
same part and nothing that holds them equal is the refusal, and its fix is
the trigger machinery (branch `rfc/one-trigger-machinery`) one day after
the list existed and not after a release.

It asks; it does not detect. A caller that lists its parts untruthfully
passes. What makes the answer cheap to give truthfully is that the parts
are named in the row's `what`, in words, and that the entry is in the diff
a reviewer reads.

For the concepts that no row names yet the table helps as a list of laws
does: `docs/writfold/owners.md`, generated from it as `laws.md` is from the
register, is one page to read before writing a module.

## Proof obligations

None: no decision logic changes. The step is tooling and is tested, not
proved: for each kind of mark and for `callers` a test with a planted
breach that must fail and a listed second that must pass, and a test that `--lower` never raises
a count (the tests of `boundaries` are the pattern).

## Design

- `owners.toml` at the root, beside `boundaries.toml` and `bounded.toml`.
- `tools/writfold-xtask/src/owners/`: the reader, the three matchers over
  the parsed files the syntax audit already has (`rust_safety::inspect` for
  paths; literals and items from the same `syn` walk), a line matcher for
  the Python and shell files a row names, the callers from the reference
  graph of `tools/writfold-xtask/src/boundaries`, and the judge that
  subtracts `owner`, `second` and `against`.
- `xtask owners` runs alone; `xtask quality` calls it. `xtask owners
  --lower` rewrites `against` to the present counts and refuses to raise
  one. `xtask owners --page` writes `docs/writfold/owners.md`; the quality
  gate refuses a stale page.
- `plain-read` becomes the first row and its code in `rust_safety.rs` goes.
  `isolation.rs` stays a test (it checks more than a mark) and is named as
  the `held_by` of its row.
- `AGENTS.md` gains one bullet under "Engineering and builds": a new
  concept adds its row; a second implementation adds a `second` entry with
  what holds it; never add or raise an `against` row.

The first rows, with the breaches found on `dd64ac4e8`:

| Concept | Owner (after its issue) | Marks | Against today |
|---|---|---|---:|
| `read-a-file` (kb) | `crates/writfold-kb/src/files.rs` | `fs::read`, `fs::read_to_string`, `File::open` | 0 |
| `replace-a-file` | `writfold-runtime::fs` | `fs::rename`, `fs::hard_link` | 13 modules |
| `start-a-process` | `writfold-runtime::process` | `Command::new` | about 20 modules |
| `git-configuration` | `writfold-runtime::git` | the literals `"[remote"`, `"gitdir:"`, `"commondir"` | 8 functions |
| `repository-url-key` | one function in `writfold-sources` | `item`: `fn normalise`, `fn normalize` taking a URL | 1 |
| `which-kb` | `writfold-kb::workspace` | `"WRITFOLD_KB"`, `"kb.toml"`, `"inventory"` beside `"assets"` | 1 module |
| `operators-folder` | `writfold-runtime::contain::own` | `"XDG_CONFIG_HOME"`, `".config/writfold"` | 12 files |
| `harness-file` | one module of the agent | `"harness.toml"` | about 20 files |
| `the-clock` | `time.rs` of each crate | `SystemTime::now` | 15 modules |
| `rows-under-the-prompt` | `list.rs` of the view, then the trigger machinery | `callers` with their parts | `/` and `@`: 3 parts each |
| `keys-that-move` | `list.rs` of the view ([#556](https://github.com/writfold-dev/writfold/issues/556)) | `enum` with `Up` and `Down` | 6 modules |
| `terminal-test-driver` | `tests/term.py`, `tests/fake_provider.py` | `def tmux`, `def wait_for`, a request handler class | 46 scripts |

A row is added with its `against` list in the same change that names the
owner; the issue that unifies the concept lowers it to nothing. A row with
no owner yet is not added: the table says what is, not what is hoped.

## Compatibility and reversibility

No file of a KB, no verb and no output of the product changes. Removing the
step and the file reverts it.

## Alternatives

- **Do nothing; rely on review and on reads like this one.** It is what
  produced the table above, and a read of the whole tree costs a day each
  time.
- **A check for copied code** (function bodies equal after names are
  folded). It finds what was pasted: the twelve one-line `cells` of the
  view, the 46 `tmux` of the tests. It does not find `/` and `@`, the two
  URL normalisers or the three rules for the KB, which share a job and no
  text, and it needs a list of exceptions as long as the owners table with
  none of its meaning. Worth adding later as a second, cheaper net; not
  instead.
- **A word per module in `boundaries.toml`** (`does = "list"`), refused
  when two modules of a crate say the same word. It asks every module, and
  most have nothing to say. `callers` asks only the modules that name an
  owner, at the moment they first do.
- **A trait per concept, so that a second implementation does not
  compile.** Right where the concept is a decision (the one-authority RFC
  does this for effects). Wrong as a general rule: a trait for "replace a
  file" or "the operator's folder" is an abstraction with one
  implementation.

## Evidence and tests

The step's own tests as above. The quality gate passes with the table and
its `against` lists on the commit that adds them. Each unification issue
closes with its row's `against` empty.

## Rollout

1. The step, the page, the `plain-read` row and the two `second` pairs
   that exist. Moves no product code.
2. A row with its `against` list for each concept of the table, in the
   change that settles its owner
   ([#1673](https://github.com/writfold-dev/writfold/issues/1673),
   [#1674](https://github.com/writfold-dev/writfold/issues/1674),
   [#1676](https://github.com/writfold-dev/writfold/issues/1676) to
   [#1681](https://github.com/writfold-dev/writfold/issues/1681)).
3. After that a new concept adds its row when its second user appears, not
   before: one caller needs no owner.

## Unresolved questions

- **Owner:** whether step 1 goes before v0.6.0-dev.92 so that the cut of
  `writfold-kb` into crates lands under it. Default: yes; it is a day of
  tooling and the cut moves exactly the modules the first rows name.
- **Owner:** whether a `second` entry needs the owner's word. Default: no;
  the entry is visible in the diff, and the gate checks that what holds the
  pair exists.

## Decision log

- 2026-12-26: drafted from the read for divergent implementations
  ([#1672](https://github.com/writfold-dev/writfold/issues/1672)).
